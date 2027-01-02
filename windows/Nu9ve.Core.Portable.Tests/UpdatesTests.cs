using System.Net;
using System.Text;
using System.Text.Json.Nodes;
using Nu9ve.Updates;
using Xunit;
using Xunit.Abstractions;

namespace Nu9ve.Core.Tests;

/// <summary>nu9ve-updates-v1 against <c>data/updates-examples-v1.json</c>, and what the checker does around it, with the cases of Nu9veUpdatesTests (Swift).</summary>
public sealed class UpdatesTests(ITestOutputHelper output) : IDisposable
{
    static readonly JsonNode examples = Examples.Load("updates-examples-v1.json");
    static readonly AvailableRelease next = new("1.2.0", "2027-01-10");

    readonly string folder = Path.Combine(Path.GetTempPath(), $"nu9ve-updates-{Guid.NewGuid():N}");
    readonly Queue<UpdateAnswer?> answers = [];
    double clock = 1_800_000_000;
    int asked;

    public void Dispose() { if (Directory.Exists(folder)) Directory.Delete(folder, recursive: true); }

    UpdateChecker Checker(string installed = "1.0.0", bool automatic = true) => new(installed, Path.Combine(folder, "updates.json"), () =>
    {
        asked++;
        return Task.FromResult(answers.Count == 0 ? null : answers.Dequeue());
    }, automatic, () => clock);

    static string? Text(JsonNode? node) => node?.GetValue<string>();

    [Fact]
    public void VersionsCompareAsTheExamplesSay()
    {
        foreach (var c in examples["versions"]!.AsArray())
        {
            int? order = ReleaseVersion.Parse(Text(c!["a"])) is { } a && ReleaseVersion.Parse(Text(c["b"])) is { } b ? Math.Sign(a.CompareTo(b)) : null;
            Assert.True(order == c["order"]?.GetValue<int>(), c.ToJsonString());
        }
    }

    [Fact]
    public void TheListGivesTheReleaseTheExamplesSay()
    {
        foreach (var c in examples["lists"]!.AsArray())
        {
            var answer = UpdateList.Read(Encoding.UTF8.GetBytes(c!["reply"]!.ToJsonString()), "demo", Machine(c));
            Assert.True(answer is not null == c["readable"]!.GetValue<bool>(), Text(c["name"]));
            Assert.True(answer?.Newest?.Version == Text(c["newest"]), Text(c["name"]));
        }
        Assert.Null(UpdateList.Read(new byte[UpdateList.MaxBytes + 1], "demo", UpdateMachine.Current));
        Assert.Null(UpdateList.Read("no"u8.ToArray(), "demo", UpdateMachine.Current));
    }

    static UpdateMachine Machine(JsonNode of)
    {
        var m = of["machine"]!;
        return new(Text(m["platform"])!, Text(m["arch"])!, Text(m["system"])!);
    }

    [Fact]
    public async Task GitHubGivesTheReleaseTheExamplesSay()
    {
        foreach (var c in examples["github"]!.AsArray())
        {
            var feed = new GitHubFeed("owner", "app", "demo", Machine(c!));
            List<string> paths = [];
            var answer = await feed.NewestAsync(Encoding.UTF8.GetBytes(c!["reply"]!.ToJsonString()), path =>
            {
                paths.Add(path);
                return Task.FromResult(Text(c["manifests"]![path]) is { } text ? Encoding.UTF8.GetBytes(text) : null);
            });
            Assert.True(answer is not null == c["readable"]!.GetValue<bool>(), Text(c["name"]));
            Assert.True(answer?.Newest == (Text(c["newest"]) is { } version ? new AvailableRelease(version, Text(c["build_date"])!) : null), Text(c["name"]));
            Assert.Equal(c["asked"]!.AsArray().Select(Text), paths);
        }
        Assert.Null(new GitHubFeed("owner", "app", "demo", UpdateMachine.Current).Candidates(new byte[GitHubFeed.MaxListBytes + 1]));
    }

    /// <summary>Answers by address, and keeps what was asked.</summary>
    sealed class FakeGitHub(Dictionary<string, (HttpStatusCode Code, string? Location, string Body)> replies, List<HttpRequestMessage> requests) : HttpMessageHandler
    {
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancel)
        {
            requests.Add(request);
            var (code, location, body) = replies.GetValueOrDefault(request.RequestUri!.AbsoluteUri, (HttpStatusCode.NotFound, null, ""));
            var response = new HttpResponseMessage(code) { Content = new StringContent(body) };
            if (location is not null) response.Headers.Location = new(location, UriKind.RelativeOrAbsolute);
            return Task.FromResult(response);
        }
    }

    [Fact]
    public async Task GitHubIsAskedForTheListAndOneRedirectionIsFollowed()
    {
        var c = examples["github"]![1]!;
        var feed = new GitHubFeed("owner", "app", "demo", Machine(c));
        string path = Text(c["asked"]![0])!, list = "https://api.github.com/repos/owner/app/releases?per_page=100",
            manifest = $"https://github.com/owner/app/releases/download/{path}", storage = "https://release-assets.githubusercontent.com/x?sig=1";
        List<HttpRequestMessage> requests = [];
        Task<UpdateAnswer?> Answer(string? address = null, HttpStatusCode code = HttpStatusCode.Redirect, string? location = null)
        {
            var replies = new Dictionary<string, (HttpStatusCode, string?, string)>
            {
                [list] = (HttpStatusCode.OK, null, c["reply"]!.ToJsonString()),
                [manifest] = (HttpStatusCode.Redirect, storage, ""),
                [storage] = (HttpStatusCode.OK, null, Text(c["manifests"]![path])!),
            };
            if (address is not null) replies[address] = (code, location, "");
            requests.Clear();
            return feed.FetchAsync(new FakeGitHub(replies, requests));
        }
        Assert.Equal(new(Text(c["newest"])!, Text(c["build_date"])!), (await Answer())?.Newest);
        Assert.Equal([list, manifest, storage], requests.Select(r => r.RequestUri!.AbsoluteUri));
        foreach (var request in requests)
            Assert.Equal(["Accept-Encoding: identity", "Accept-Language: *", "Accept: application/json", "User-Agent: nu9ve"],
                request.Headers.NonValidated.Select(h => $"{h.Key}: {h.Value}").Order(StringComparer.Ordinal));
        foreach (var location in new[] { "https://example.test/x", "http://release-assets.githubusercontent.com/x", "https://githubusercontent.com.example.test/x",
            "https://user@release-assets.githubusercontent.com/x", "/x" })
        {
            Assert.Null(await Answer(manifest, location: location));
            Assert.Equal(2, requests.Count);
        }
        Assert.Null(await Answer(storage, location: storage));
        Assert.Null(await Answer(list, HttpStatusCode.MovedPermanently, storage));
        Assert.Null(await Answer(list, HttpStatusCode.Forbidden));
        Assert.Null(await (feed with { Owner = "a/b" }).FetchAsync(new FakeGitHub([], requests)));
    }

    /// <summary>Against a real repo, only when asked: <c>NU9VE_UPDATES_LIVE="owner/repo product" dotnet test … --filter TheRealReleases</c>.</summary>
    [Fact]
    public async Task TheRealReleases()
    {
        if (Environment.GetEnvironmentVariable("NU9VE_UPDATES_LIVE")?.Split('/', ' ') is not [var owner, var repo, var product]) return;
        foreach (var machine in new UpdateMachine[] { new("windows", "x64", "10.0.26100"), new("macos", "arm64", "26.0") })
        {
            var answer = await new GitHubFeed(owner, repo, product, machine).FetchAsync();
            output.WriteLine($"{owner}/{repo} {machine.Platform}: {answer}");
            Assert.NotNull(answer);
        }
    }

    [Fact]
    public void TheNoticeAppearsWhenTheExamplesSay()
    {
        foreach (var c in examples["notices"]!.AsArray())
        {
            var s = c!["state"]!;
            var state = new UpdateState
            {
                Found = Text(s["found"]) is { } found ? new(found, "2027-01-10") : null, Skipped = Text(s["skipped"]), LaterUntil = s["later_until"]?.GetValue<double>(),
            };
            Assert.True(state.Notice(Text(c["installed"])!, c["now"]!.GetValue<double>())?.Version == Text(c["notice"]), Text(c["name"]));
        }
    }

    sealed class Reply(HttpStatusCode code, byte[] body) : HttpMessageHandler
    {
        public HttpRequestMessage? Asked;
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancel)
        {
            Asked = request;
            return Task.FromResult(new HttpResponseMessage(code) { Content = new ByteArrayContent(body) });
        }
    }

    [Fact]
    public async Task TheRequestTellsNothingOfAnyone()
    {
        var feed = new UpdateFeed(new("https://example.test/list?platform=windows"), "demo", new("windows", "x64", "10.0.26100"));
        var list = """{"ok":true,"data":{"product":"demo","releases":[{"version":"1.2.0","platform":"windows","build_date":"2027-01-10"}]}}"""u8.ToArray();
        var reply = new Reply(HttpStatusCode.OK, list);
        Assert.Equal(next, (await feed.FetchAsync(reply))?.Newest);
        Assert.Equal(["Accept-Encoding: identity", "Accept-Language: *", "Accept: application/json", "User-Agent: nu9ve"],
            reply.Asked!.Headers.NonValidated.Select(h => $"{h.Key}: {h.Value}").Order(StringComparer.Ordinal));
        Assert.Null(await feed.FetchAsync(new Reply(HttpStatusCode.Redirect, list)));
        Assert.Null(await feed.FetchAsync(new Reply(HttpStatusCode.OK, new byte[UpdateList.MaxBytes + 1])));
        Assert.Null(await (feed with { Address = new("http://example.test/list") }).FetchAsync(new Reply(HttpStatusCode.OK, list)));
        using var handler = UpdateFeed.Handler();
        Assert.False(handler.UseCookies || handler.AllowAutoRedirect);
    }

    [Fact]
    public async Task ItAsksOnceADayAndRemembers()
    {
        answers.Enqueue(new(next));
        answers.Enqueue(new(null));
        var first = Checker();
        Assert.Null(first.Notice);
        await first.CheckIfDueAsync();
        await first.CheckIfDueAsync();
        Assert.Equal((1, next, UpdatePhase.Idle), (asked, first.Notice, first.Phase));
        // Another launch the same day says it without asking again.
        var second = Checker();
        Assert.Equal(next, second.Notice);
        await second.CheckIfDueAsync();
        Assert.Equal(1, asked);
        clock += UpdateChecker.CheckInterval;
        await second.CheckIfDueAsync();
        Assert.Equal(2, asked);
        // A release withdrawn is no longer announced.
        Assert.Null(second.Notice);
        Assert.Null(Checker("1.2.0").Notice);
    }

    [Fact]
    public async Task AFailureSaysNothingAndWaitsAnHour()
    {
        answers.Enqueue(null);
        answers.Enqueue(new(next));
        var updates = Checker();
        await updates.CheckIfDueAsync();
        await updates.CheckIfDueAsync();
        Assert.Equal(1, asked);
        Assert.Equal((null, UpdatePhase.Idle, null), (updates.Notice, updates.Phase, updates.State.LastCheck));
        clock += UpdateChecker.RetryInterval;
        await updates.CheckIfDueAsync();
        Assert.Equal(next, updates.Notice);
    }

    [Fact]
    public async Task LaterAndSkipQuietTheNotice()
    {
        var newer = new AvailableRelease("1.3.0", "2027-02-10");
        foreach (var one in new[] { next, next, newer }) answers.Enqueue(new(one));
        var updates = Checker();
        var changes = 0;
        updates.Changed += () => changes++;
        await updates.CheckIfDueAsync();
        updates.Later();
        Assert.Equal((null, next), (updates.Notice, updates.Available));
        Assert.Equal(2, changes);
        clock += UpdateChecker.LaterInterval;
        await updates.CheckIfDueAsync();
        Assert.Equal(next, updates.Notice);
        updates.Skip();
        Assert.Null(updates.Notice);
        Assert.Null(Checker().Notice);
        clock += UpdateChecker.CheckInterval;
        await updates.CheckIfDueAsync();
        Assert.Equal(newer, updates.Notice);
    }

    [Fact]
    public async Task ThePersonAlwaysGetsAnAnswer()
    {
        foreach (var one in new UpdateAnswer?[] { new(null), null, new(next) }) answers.Enqueue(one);
        var updates = Checker(automatic: false);
        await updates.CheckIfDueAsync();
        Assert.Equal(0, asked);
        await updates.CheckAsync();
        Assert.Equal(UpdatePhase.UpToDate, updates.Phase);
        await updates.CheckAsync();
        Assert.Equal(UpdatePhase.Failed, updates.Phase);
        await updates.CheckAsync();
        Assert.Equal((UpdatePhase.Available, next), (updates.Phase, updates.Available));
    }

    [Fact]
    public async Task TheSettingStopsAskingAlone()
    {
        answers.Enqueue(new(next));
        Checker().Automatic = false;
        var updates = Checker();
        Assert.False(updates.Automatic);
        await updates.CheckIfDueAsync();
        Assert.Equal(0, asked);
        await updates.CheckAsync();
        Assert.Equal(UpdatePhase.Available, updates.Phase);
    }

    [Theory]
    [InlineData("{")]
    [InlineData("[]")]
    [InlineData("""{"automatic":"no"}""")]
    [InlineData("""{"found":{"version":"1.2.0"}}""")]
    public void ABrokenFileStartsOver(string text)
    {
        Directory.CreateDirectory(folder);
        File.WriteAllText(Path.Combine(folder, "updates.json"), text);
        Assert.Equal(new UpdateState(), Checker().State);
    }
}
