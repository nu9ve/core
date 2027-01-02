using System.Net;
using System.Security.Cryptography;
using System.Text.Json;

namespace Nu9ve.Updates;

/// <summary>
/// The releases of an app's public repo on GitHub, as its list (nu9ve-updates-v1 §1.1), the pair of Swift's
/// <c>GitHubFeed</c>. Each system may have its own releases, with its own versions. The app gives <see cref="FetchAsync()"/>
/// to its <see cref="UpdateChecker"/>; what is asked is the same for everyone, and the installed version never changes it.
/// </summary>
public sealed record GitHubFeed(string Owner, string Repo, string Product, UpdateMachine Machine)
{
    public const int MaxListBytes = 4 << 20, MaxManifestBytes = 64 << 10, MaxManifests = 5;

    /// <summary>The manifest of a release for this system.</summary>
    /// <param name="Path"><c>tag/name</c>.</param>
    /// <param name="Files">What the release carries.</param>
    internal sealed record Candidate(ReleaseVersion Version, string Text, string Path, string Digest, IReadOnlySet<string> Files);

    /// <summary>Null: it could not be asked or read.</summary>
    public Task<UpdateAnswer?> FetchAsync() => FetchAsync(UpdateFeed.Handler());

    /// <summary><paramref name="handler"/> is disposed at the end; it must not follow redirections.</summary>
    public async Task<UpdateAnswer?> FetchAsync(HttpMessageHandler handler)
    {
        using var client = new HttpClient(handler) { Timeout = UpdateFeed.Patience };
        if (!IsPlain(Owner) || !IsPlain(Repo)) return null;
        var list = await UpdateRequest.GetAsync(client, new($"https://api.github.com/repos/{Owner}/{Repo}/releases?per_page=100"), MaxListBytes).ConfigureAwait(false);
        if (list is not { Status: HttpStatusCode.OK }) return null;
        return await NewestAsync(list.Body, async path =>
        {
            var first = await UpdateRequest.GetAsync(client, new($"https://github.com/{Owner}/{Repo}/releases/download/{path}"), MaxManifestBytes).ConfigureAwait(false);
            if (first is { Status: HttpStatusCode.OK }) return first.Body;
            // The only redirection that is followed, and once: what comes is checked against the list's digest.
            if (first is null || (int)first.Status is < 300 or >= 400 || !IsStorage(first.Location)) return null;
            var second = await UpdateRequest.GetAsync(client, first.Location!, MaxManifestBytes).ConfigureAwait(false);
            return second is { Status: HttpStatusCode.OK } ? second.Body : null;
        }).ConfigureAwait(false);
    }

    /// <summary>The newest release this machine can use. <paramref name="download"/> gives a manifest by <c>tag/name</c>, or null if it could not.</summary>
    internal async Task<UpdateAnswer?> NewestAsync(ReadOnlyMemory<byte> list, Func<string, Task<byte[]?>> download)
    {
        if (Candidates(list) is not { } candidates) return null;
        foreach (var candidate in candidates.Take(MaxManifests))
        {
            if (await download(candidate.Path).ConfigureAwait(false) is not { } manifest) return null;
            if (Read(manifest, candidate) is { } release) return new(release);
        }
        return new(null);
    }

    /// <summary>The manifests of this system, the greatest version first. Null: this is not a list of releases.</summary>
    internal IReadOnlyList<Candidate>? Candidates(ReadOnlyMemory<byte> list)
    {
        if (list.Length > MaxListBytes) return null;
        try
        {
            using var document = JsonDocument.Parse(list);
            if (document.RootElement.ValueKind != JsonValueKind.Array) return null;
            // OrderByDescending keeps the order of the list between equals.
            return [.. document.RootElement.EnumerateArray().SelectMany(Manifests).OrderByDescending(one => one.Version)];
        }
        catch (JsonException) { return null; }
    }

    List<Candidate> Manifests(JsonElement release)
    {
        List<Candidate> found = [];
        try
        {
            if (UpdateList.Of(release, "draft") is not { ValueKind: JsonValueKind.False } || UpdateList.Of(release, "prerelease") is not { ValueKind: JsonValueKind.False }
                || UpdateList.Text(release, "tag_name") is not { } tag || !IsPlain(tag) || UpdateList.Of(release, "assets") is not { ValueKind: JsonValueKind.Array } assets) return found;
            var ready = assets.EnumerateArray().Where(a => UpdateList.Text(a, "state") == "uploaded" && UpdateList.Text(a, "name") is not null).ToList();
            var files = ready.Select(a => UpdateList.Text(a, "name")!).ToHashSet();
            string start = Product + "-", end = $"-{Machine.Platform}.json";
            foreach (var asset in ready)
            {
                var name = UpdateList.Text(asset, "name")!;
                if (!name.StartsWith(start, StringComparison.Ordinal) || !name.EndsWith(end, StringComparison.Ordinal) || name.Length <= start.Length + end.Length
                    || UpdateList.Text(asset, "digest") is not { } digest || !digest.StartsWith("sha256:", StringComparison.Ordinal)) continue;
                var text = name[start.Length..^end.Length];
                if (ReleaseVersion.Parse(text) is { } version) found.Add(new(version, text, $"{tag}/{name}", digest, files));
            }
            return found;
        }
        // A string that is not valid UTF-16: the whole release is skipped.
        catch (InvalidOperationException) { return []; }
    }

    /// <summary>Null: it is not the manifest the list names, or not one for this machine.</summary>
    internal AvailableRelease? Read(byte[] manifest, Candidate candidate)
    {
        if ("sha256:" + Convert.ToHexStringLower(SHA256.HashData(manifest)) != candidate.Digest) return null;
        try
        {
            using var document = JsonDocument.Parse(manifest);
            var shown = document.RootElement;
            return UpdateList.Text(shown, "product") == Product
                && (UpdateList.Text(shown, "version") == candidate.Text || UpdateList.Text(shown, "build") == candidate.Text)
                && UpdateList.Text(shown, "file") is { } file && candidate.Files.Contains(file)
                ? UpdateList.Row(shown, Machine, candidate.Text)?.Release : null;
        }
        catch (Exception error) when (error is JsonException or InvalidOperationException) { return null; }
    }

    /// <summary>Where GitHub keeps the files of a release.</summary>
    static bool IsStorage(Uri? address) => address is { IsAbsoluteUri: true, IsDefaultPort: true, UserInfo: "" } && address.Scheme == Uri.UriSchemeHttps
        && address.Host.EndsWith(".githubusercontent.com", StringComparison.Ordinal);

    /// <summary>Letters, numbers and <c>. _ + -</c>, starting with a letter or a number.</summary>
    static bool IsPlain(string text) => text.Length > 0 && char.IsAsciiLetterOrDigit(text[0]) && text.All(c => char.IsAsciiLetterOrDigit(c) || c is '.' or '_' or '+' or '-');
}
