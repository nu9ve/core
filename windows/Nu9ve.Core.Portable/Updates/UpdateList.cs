using System.Runtime.InteropServices;
using System.Text.Json;

namespace Nu9ve.Updates;

/// <summary>A version that can be compared (nu9ve-updates-v1 §2): one to four numbers; what is missing is zero.</summary>
public readonly record struct ReleaseVersion(int A, int B, int C, int D) : IComparable<ReleaseVersion>
{
    /// <summary>Null for anything else, a preliminary version included: it is not announced.</summary>
    public static ReleaseVersion? Parse(string? text)
    {
        if (text is null) return null;
        var pieces = text.Split('.');
        if (pieces.Length > 4) return null;
        Span<int> parts = stackalloc int[4];
        for (var i = 0; i < pieces.Length; i++)
        {
            if (pieces[i].Length is < 1 or > 9 || !pieces[i].All(char.IsAsciiDigit)) return null;
            foreach (var digit in pieces[i]) parts[i] = parts[i] * 10 + (digit - '0');
        }
        return new(parts[0], parts[1], parts[2], parts[3]);
    }

    public int CompareTo(ReleaseVersion other) => (A, B, C, D).CompareTo((other.A, other.B, other.C, other.D));
    public static bool operator <(ReleaseVersion a, ReleaseVersion b) => a.CompareTo(b) < 0;
    public static bool operator >(ReleaseVersion a, ReleaseVersion b) => a.CompareTo(b) > 0;
    public static bool operator <=(ReleaseVersion a, ReleaseVersion b) => a.CompareTo(b) <= 0;
    public static bool operator >=(ReleaseVersion a, ReleaseVersion b) => a.CompareTo(b) >= 0;
}

/// <summary>A published version of the app, as the app needs it.</summary>
/// <param name="BuildDate"><c>YYYY-MM-DD</c>: what a license compares with its own date.</param>
public sealed record AvailableRelease(string Version, string BuildDate);

/// <summary>What a release has to match to run here.</summary>
public sealed record UpdateMachine(string Platform, string Arch, string System)
{
    /// <summary>This PC, by the processor of Windows and not by the one the app was built for.</summary>
    public static UpdateMachine Current { get; } = new("windows",
        RuntimeInformation.OSArchitecture == Architecture.Arm64 ? "arm64" : "x64", Environment.OSVersion.Version.ToString(3));
}

/// <summary>What a list said: <see cref="Newest"/> is null when none is published for this machine.</summary>
public sealed record UpdateAnswer(AvailableRelease? Newest);

/// <summary>The public list of releases (§1) and the one this machine can use (§2).</summary>
public static class UpdateList
{
    public const int MaxBytes = 1 << 20;

    /// <summary>Null when this is not the list of <paramref name="product"/>. A row that cannot be read is skipped.</summary>
    public static UpdateAnswer? Read(ReadOnlyMemory<byte> data, string product, UpdateMachine machine)
    {
        if (data.Length > MaxBytes) return null;
        try
        {
            using var document = JsonDocument.Parse(data);
            if (Of(document.RootElement, "ok") is not { ValueKind: JsonValueKind.True } || Of(document.RootElement, "data") is not { } list
                || Text(list, "product") != product || Of(list, "releases") is not { ValueKind: JsonValueKind.Array } rows) return null;
            (ReleaseVersion Version, AvailableRelease Release)? newest = null;
            foreach (var row in rows.EnumerateArray())
                if (Row(row, machine) is { } one && (newest is null || one.Version > newest.Value.Version)) newest = one;
            return new(newest?.Release);
        }
        // InvalidOperationException: a string that is not valid UTF-16.
        catch (Exception error) when (error is JsonException or InvalidOperationException) { return null; }
    }

    /// <param name="known">The version, when it is not the one the row says.</param>
    internal static (ReleaseVersion Version, AvailableRelease Release)? Row(JsonElement row, UpdateMachine machine, string? known = null)
    {
        try
        {
            if ((known ?? Text(row, "version")) is not { } text || ReleaseVersion.Parse(text) is not { } version
                || Text(row, "platform") != machine.Platform || Text(row, "build_date") is not { } date || !IsDay(date)) return null;
            if (Of(row, "arch") is not null && Text(row, "arch") is var arch && arch != machine.Arch && arch != "universal") return null;
            if (Of(row, "minimum_system") is not null && (ReleaseVersion.Parse(Text(row, "minimum_system")) is not { } minimum
                || ReleaseVersion.Parse(machine.System) is not { } system || minimum > system)) return null;
            return (version, new(text, date));
        }
        catch (InvalidOperationException) { return null; }
    }

    /// <summary>A key that is there and is not <c>null</c>.</summary>
    internal static JsonElement? Of(JsonElement of, string key) =>
        of.ValueKind == JsonValueKind.Object && of.TryGetProperty(key, out var value) && value.ValueKind != JsonValueKind.Null ? value : null;

    internal static string? Text(JsonElement of, string key) => Of(of, key) is { ValueKind: JsonValueKind.String } value ? value.GetString() : null;

    internal static bool IsDay(string text) =>
        text.Length == 10 && text.Select((c, i) => i is 4 or 7 ? c == '-' : char.IsAsciiDigit(c)).All(good => good);
}
