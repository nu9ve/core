using System.Net;
using System.Text;
using System.Text.Json.Nodes;
using Nu9ve.Updates;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>nu9ve-updates-v1 against <c>data/updates-examples-v1.json</c>, and what the checker does around it, with the cases of Nu9veUpdatesTests (Swift).</summary>
public sealed class UpdatesTests : IDisposable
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
            var m = c!["machine"]!;
            var answer = UpdateList.Read(Encoding.UTF8.GetBytes(c["reply"]!.ToJsonString()), "demo", new(Text(m["platform"])!, Text(m["arch"])!, Text(m["system"])!));
            Assert.True(answer is not null == c["readable"]!.GetValue<bool>(), Text(c["name"]));
            Assert.True(answer?.Newest?.Version == Text(c["newest"]), Text(c["name"]));
        }
        Assert.Null(UpdateList.Read(new byte[UpdateList.MaxBytes + 1], "demo", UpdateMachine.Current));
        Assert.Null(UpdateList.Read("no"u8.ToArray(), "demo", UpdateMachine.Current));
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
