using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Nu9ve.ActionProgress;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>
/// nu9ve-action-v1 against data/action-examples-v1.json, written by the Python reference: the same requests, records and
/// reads give the same answer here as in ActionExamplesTests of swift/Tests/Nu9veActionTests. Then the time left, the
/// run of several steps, the texts of the view and the monitor.
/// </summary>
public class ActionProgressTests
{
    const string ProgressId = "ingreso-2026-11-26-1";

    static JsonNode Data() => Examples.Load("action-examples-v1.json");
    static string Name(JsonNode? example) => example!["name"]!.GetValue<string>();
    static double At(string text) => ActionInstant.Parse(text) ?? throw new InvalidOperationException(text);

    [Fact]
    public void RequestsAreReadLikeTheReference()
    {
        var requests = Data()["requests"]!.AsArray();
        Assert.NotEmpty(requests);
        foreach (var example in requests)
        {
            using var request = JsonDocument.Parse(example!["request"]!.GetValue<string>());
            JsonElement? parameters = request.RootElement.TryGetProperty("params", out var p) ? p : null;
            var code = example["code"]?.GetValue<string>();
            var problem = ActionRecord.ParamsProblem(parameters);
            Assert.True(code == problem, $"{Name(example)}: {problem}");
            Assert.Equal(example["ok"]!.GetValue<bool>(), problem is null);
        }
    }

    [Fact]
    public void ValidRecordsAreValid()
    {
        foreach (var example in Data()["valid"]!.AsArray())
        {
            var record = ActionRecord.Read(example!["record"]!.GetValue<string>(), ProgressId, out var problem);
            Assert.True(record is not null, $"{Name(example)}: {problem}");
        }
    }

    [Fact]
    public void InvalidRecordsGiveTheReferenceProblem()
    {
        var invalid = Data()["invalid"]!.AsArray();
        Assert.NotEmpty(invalid);
        foreach (var example in invalid)
        {
            var record = ActionRecord.Read(example!["record"]!.GetValue<string>(), ProgressId, out var problem);
            Assert.True(record is null, $"{Name(example)}: accepted");
            Assert.True(example["problem"]!.GetValue<string>() == problem, $"{Name(example)}: {problem}");
        }
    }

    [Fact]
    public void ARecordOver256KiBIsTooLarge()
    {
        var record = Data()["valid"]![0]!["record"]!.GetValue<string>();
        var padded = record[..^1] + ",\"x_blob\":\"" + new string('x', 256 * 1024) + "\"}";
        Assert.Null(ActionRecord.Read(padded, ProgressId, out var problem));
        Assert.Equal(ActionRecordProblems.TooLarge, problem);
        Assert.Null(ActionRecord.Read("[1]", ProgressId, out problem));
        Assert.Equal(ActionRecordProblems.NotAnObject, problem);
        Assert.Null(ActionRecord.Read(new byte[] { 0xFF }, ProgressId, out problem));
        Assert.Equal(ActionRecordProblems.NotJson, problem);
    }

    [Fact]
    public void SequencesShowWhatTheReferenceShows()
    {
        var sequences = Data()["sequences"]!.AsArray();
        Assert.NotEmpty(sequences);
        foreach (var sequence in sequences)
        {
            var watch = new ActionWatch(ProgressId);
            var records = new List<ActionRecord?>();
            foreach (var read in sequence!["reads"]!.AsArray())
            {
                var at = read!["at"]!.GetValue<string>();
                var reply = read["reply"]!.GetValue<string>();
                var shows = read["shows"]!;
                var shown = watch.Read(reply, At(at));
                var where = $"{Name(sequence)} at {at}";
                Assert.True(shows["display"]!.GetValue<string>() == shown.Display.Code(), $"{where}: {shown.Display.Code()}");
                Assert.True(shows["percent"]?.GetValue<int>() == shown.Percent, $"{where}: percent {shown.Percent}");
                Assert.True(shows["eta"]!.GetValue<string>() == shown.Eta.Code(), $"{where}: eta {shown.Eta.Code()}");
                Assert.True(shows["resumable"]?.GetValue<bool>() == shown.Resumable, $"{where}: resumable {shown.Resumable}");
                Assert.True(shows["ignored"]?.GetValue<string>() == shown.Ignored, $"{where}: ignored {shown.Ignored}");
                records.Add(ActionRecord.Read(reply, ProgressId, out _));
            }
            var steps = records.Zip(records.Skip(1), (before, after) =>
                before is null || after is null ? null : ActionSteps.Problem(before, after)).ToArray();
            var expected = sequence["steps"]!.AsArray().Select(step => step?.GetValue<string>()).ToArray();
            Assert.True(expected.SequenceEqual(steps), $"{Name(sequence)}: {string.Join(",", steps.Select(s => s ?? "null"))}");
        }
    }

    static string Running(long done, string progressed, string updated) =>
        "{\"contract\":\"nu9ve-action/1\",\"progress_id\":\"x\",\"action\":\"copy\",\"state\":\"running\",\"stage\":\"copying\"," +
        $"\"overall_done\":{done},\"overall_total\":100,\"unit\":\"bytes\",\"cancellable\":true," +
        $"\"started_at\":\"2026-11-26T18:00:00Z\",\"progressed_at\":\"{progressed}\",\"updated_at\":\"{updated}\"}}";

    [Fact]
    public void TheTimeLeftComesWithProgressAndIsSmoothed()
    {
        // Half done in 10 s: about 10 s left. Without progress for 20 s, it is pending, not a number.
        var start = At("2026-11-26T18:00:00Z");
        var watch = new ActionWatch("x");
        var half = watch.Read(Running(50, "2026-11-26T18:00:10Z", "2026-11-26T18:00:10Z"), start + 10);
        Assert.Equal(ActionEta.Shown, half.Eta);
        Assert.True(Math.Abs((half.SecondsLeft ?? 0) - 10) < 0.001);
        Assert.True(half.CanCancel);
        var stalled = watch.Read(Running(50, "2026-11-26T18:00:10Z", "2026-11-26T18:00:30Z"), start + 30);
        Assert.Equal(ActionEta.Pending, stalled.Eta);
        Assert.Null(stalled.SecondsLeft);
        var moving = watch.Read(Running(75, "2026-11-26T18:00:31Z", "2026-11-26T18:00:31Z"), start + 31);
        Assert.Equal(ActionEta.Shown, moving.Eta);
        // 0.3 × (31 s × 0.25 / 0.75) + 0.7 × 10 s
        Assert.True(Math.Abs((moving.SecondsLeft ?? 0) - (0.3 * 31.0 / 3 + 0.7 * 10)) < 0.001);
        // A reply that is not a record keeps what the view showed, and says why.
        var kept = watch.Read("{}", start + 32);
        Assert.Equal(ActionRecordProblems.BadContract, kept.Ignored);
        Assert.Equal(moving.Percent, kept.Percent);
    }

    [Fact]
    public void InstantsFollowTheContract()
    {
        Assert.Equal(1_795_716_000.0, ActionInstant.Parse("2026-11-26T18:00:00Z"));
        Assert.Equal(1_795_716_000.5, ActionInstant.Parse("2026-11-26T18:00:00.5Z"));
        Assert.Null(ActionInstant.Parse("2026-11-26T18:00:00+00:00"));
        Assert.Null(ActionInstant.Parse("2026-02-30T18:00:00Z"));
        Assert.Null(ActionInstant.Parse("2026-11-26 18:00:00Z"));
        Assert.Null(ActionInstant.Parse("2026-11-26T18:00:00.Z"));
    }

    [Fact]
    public void RunTotalsAreTheReference()
    {
        var runs = Data()["runs"]!.AsArray();
        Assert.Equal(7, runs.Count);
        foreach (var example in runs)
        {
            var run = new ActionRun(example!["position"]!.GetValue<int>(), example["count"]!.GetValue<int>());
            var step = example["step_fraction"]?.GetValue<double>();
            var total = example["total"]!;
            Assert.True(total["count"]!.GetValue<int>() == run.Steps, Name(example));
            Assert.True(total["shown"]!.GetValue<bool>() == run.IsShown, Name(example));
            Assert.True(total["fraction"]!.GetValue<double>() == run.Fraction(step), Name(example));
            Assert.True(total["percent"]!.GetValue<int>() == run.Percent(step), Name(example));
        }
    }

    // MARK: The texts of the view, as ActionProgressViewsTests says them

    [Fact]
    public void ARunOfSeveralStepsSaysTheStepAndTheTotal()
    {
        var snapshot = new ActionSnapshot(ActionDisplay.Running, 25, 0.25, ActionEta.None);
        Assert.Equal("Paso 2 de 6 · este paso 25\u00A0% · total 20\u00A0%", ActionTexts.RunLine(new ActionRun(2, 6), snapshot));
        var noTotal = new ActionSnapshot(ActionDisplay.Running, null, null, ActionEta.None);
        Assert.Equal("Paso 3 de 3 · total 66\u00A0%", ActionTexts.RunLine(new ActionRun(3, 2), noTotal));
    }

    static string Record(string state, string extra = "")
    {
        var running = state == "running";
        return "{\"contract\":\"nu9ve-action/1\",\"progress_id\":\"a\",\"action\":\"copy\",\"label\":\"Copiando finales\"," +
               $"\"state\":\"{state}\",\"stage\":\"copying\",\"overall_done\":{(running ? 40 : 100)},\"overall_total\":100," +
               "\"unit\":\"files\",\"files_done\":4,\"files_total\":10," +
               (running ? "\"current\":{\"name\":\"C0001.MP4\",\"from\":\"A\",\"to\":\"B\",\"action\":\"copy\",\"file_done\":5,\"file_total\":10}," : "") +
               "\"log\":[{\"at\":\"2026-11-26T18:00:01Z\",\"kind\":\"copied\",\"name\":\"C0000.MP4\",\"target\":\"B\"}]," +
               $"\"cancellable\":{(running ? "true" : "false")},\"started_at\":\"2026-11-26T18:00:00Z\"," +
               "\"progressed_at\":\"2026-11-26T18:00:02Z\",\"updated_at\":\"2026-11-26T18:00:02Z\"" + extra + "}";
    }

    [Fact]
    public void TheViewSaysWhatRunsAndHowItClosed()
    {
        var now = At("2026-11-26T18:00:03Z");
        var running = new ActionWatch("a").Read(Record("running"), now);
        Assert.Equal(ActionDisplay.Running, running.Display);
        Assert.Equal("Copiando", ActionTexts.Status(running));
        Assert.Equal("40\u00A0% · 40 archivos de 100 archivos", ActionTexts.Summary(running));
        Assert.Equal("Copiando finales", ActionTexts.Headline(running));
        Assert.Equal("✓ copiado y verificado C0000.MP4 → B", ActionTexts.Line(running.Record!.Log[0]));
        Assert.Equal(0.5, running.Record.Current!.Fraction);
        Assert.Equal("A → B", ActionTexts.Route("A", "B"));
        Assert.Equal("info", ActionTexts.Role("copy"));

        var done = new ActionWatch("a").Read(Record("complete", ",\"outcome\":{\"summary\":\"10 archivos\",\"warnings\":[]}"), now);
        Assert.Equal(ActionDisplay.Complete, done.Display);
        Assert.Equal("10 archivos", ActionTexts.ClosingHeadline(done));
        Assert.False(done.CanCancel);
        Assert.Null(done.OffersResume);

        var warned = new ActionWatch("a").Read(Record("complete", ",\"outcome\":{\"summary\":\"9\",\"warnings\":[{\"code\":\"changed\",\"message\":\"1 cambió\"}]}"), now);
        Assert.Equal(ActionDisplay.CompleteWithWarnings, warned.Display);
        Assert.Equal("warning", ActionTexts.ClosingRole(warned));

        var failed = new ActionWatch("a").Read(Record("failed", ",\"error\":{\"code\":\"disk_full\",\"message\":\"Lleno\"},\"resumable\":true"), now);
        Assert.Equal(ActionDisplay.Failed, failed.Display);
        Assert.Equal("Lleno", failed.Record!.Error!.Message);
        Assert.True(failed.OffersResume == true);
        Assert.Equal("Puedes reanudar desde donde quedó.", ActionTexts.ResumeHint(failed));

        var cancelled = new ActionWatch("a").Read(Record("cancelled", ",\"resumable\":false"), now);
        Assert.Equal("Cancelado", ActionTexts.ClosingHeadline(cancelled));
        Assert.Equal("Puedes volver a intentarlo.", ActionTexts.ResumeHint(cancelled));

        Assert.Equal("2 acciones", ActionTexts.IndicatorCaption(new[] { running, running, done }));
        Assert.Equal("40 %", ActionTexts.IndicatorCaption(new[] { done, running }));
        // As the Swift indicator (ActionProgressViews.swift): a closed action keeps the percent it reached (the fixture
        // closes at 100 of 100).
        Assert.Equal("100 %", ActionTexts.IndicatorCaption(new[] { cancelled }));
        Assert.Equal("[████░░░░░░]", ActionTexts.TextBar(0.4, 10));
    }

    [Fact]
    public void NoSignalSaysForHowLong()
    {
        var silent = new ActionWatch("a").Read(Record("running"), At("2026-11-26T18:01:10Z"));
        Assert.Equal(ActionDisplay.NoSignal, silent.Display);
        Assert.Equal("Sin señal de la acción desde hace 68 s", ActionTexts.Status(silent));
        Assert.True(silent.CanCancel);
    }

    // MARK: The monitor

    [Fact]
    public async Task TheMonitorReadsUntilTheEnd()
    {
        var replies = new Queue<string>(new[] { Record("running"), Record("complete", ",\"outcome\":{\"summary\":\"10 archivos\",\"warnings\":[]}") });
        var now = At("2026-11-26T18:00:03Z");
        using var monitor = new ActionMonitor("a", (_, _) => Task.FromResult(Encoding.UTF8.GetBytes(replies.Count > 1 ? replies.Dequeue() : replies.Peek())),
            clock: () => now);
        var seen = new List<ActionDisplay>();
        monitor.Changed += (_, snapshot) => seen.Add(snapshot.Display);
        await monitor.ReadOnceAsync();
        Assert.Equal(ActionDisplay.Running, monitor.Snapshot.Display);
        await monitor.ReadOnceAsync();
        Assert.Equal(ActionDisplay.Complete, monitor.Snapshot.Display);
        Assert.Null(monitor.LastFetchError);
        Assert.Equal(new[] { ActionDisplay.Running, ActionDisplay.Complete }, seen);
    }

    [Fact]
    public async Task AFailedFetchKeepsTheLastSnapshot()
    {
        using var monitor = new ActionMonitor("a", (_, _) => Task.FromException<byte[]>(new IOException("down")));
        await monitor.ReadOnceAsync();
        Assert.Equal(ActionDisplay.Preparing, monitor.Snapshot.Display);
        Assert.Equal("down", monitor.LastFetchError);
        Assert.Equal(TimeSpan.FromMilliseconds(750), ActionMonitor.Interval(ActionViewSize.Screen));
        Assert.Equal(TimeSpan.FromSeconds(5), ActionMonitor.Interval(ActionViewSize.Indicator));
    }
}
