using Nu9ve.Agent;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>The offer of the agent (nu9ve-agent-v1 §3.2) with a fake binary, with the cases of Swift's AgentOfferTests and those of Windows. Nothing runs.</summary>
public class AgentOfferTests
{
    static readonly AgentOfferText Words = new("Notas", "Ajustes › Cuenta.");
    string? answer;

    /// <summary>Answers with what each call says, and keeps the arguments.</summary>
    sealed class Fake(string auto, string state = "absent")
    {
        public string Auto = auto, State = state;
        /// <summary>What <c>--auto</c> does before it answers: each call takes one, and none is left when it works.</summary>
        public readonly Queue<Func<AgentOutput>> First = new();
        public AgentOutput Install = new(Stdout: """{"action":"install","version":"0.16.1","build":"public"}""");
        public AgentOutput Start = new(Stdout: """{"started":true}""");
        public TaskCompletionSource? Gate;
        public readonly List<string> Calls = [];

        public async Task<AgentOutput> Run(IReadOnlyList<string> arguments)
        {
            var call = string.Join(' ', arguments);
            Calls.Add(call);
            switch (call)
            {
                case "agent state": return new(Stdout: $$"""{"state":"{{State}}"}""");
                case "agent start": return Start;
                case "agent install --by notes --auto": return First.TryDequeue(out var first) ? first() : new(Stdout: Auto);
                case "agent install --by notes":
                    if (Gate is not null) await Gate.Task;
                    return Install;
                default: throw new InvalidOperationException(call);
            }
        }
    }

    static string Auto(string reason, string? installed = null, string build = "public")
    {
        var there = installed is null ? "null" : $$"""{"version":"{{installed}}","build":"public"}""";
        var bundled = $$"""{"version":"0.16.1","build":"{{build}}"}""";
        return $$"""{"auto":"{{reason}}","action":"keep","installed":{{there}},"bundled":{{bundled}} }""";
    }

    readonly List<string> notes = [];
    readonly List<TimeSpan> waits = [];
    Func<TimeSpan, Task> between = _ => Task.CompletedTask;

    AgentOffer Offer(Fake fake) => new("notes", fake.Run, Words, new(() => answer, a => answer = a, notes.Add),
        time => { waits.Add(time); return between(time); });

    [Fact]
    public async Task ASignedAppShowsTheSheetOnceAndActivateInstalls()
    {
        var fake = new Fake(Auto("ask_install"));
        var offer = Offer(fake);
        await offer.StartAsync();
        Assert.True(offer.IsPresented && offer.Phase == AgentOfferPhase.Offered && offer.Answer is null);
        Assert.Equal(["agent install --by notes --auto"], fake.Calls);
        await offer.ActivateAsync();
        Assert.Equal("agent install --by notes", fake.Calls[^1]);
        Assert.True(offer.Phase == AgentOfferPhase.Activated && offer.IsPresented && offer.Answer == AgentOfferAnswer.Accepted, "the result is in the same sheet");
        offer.Close();
        Assert.False(offer.IsPresented);
        await offer.StartAsync();
        Assert.Equal(2, fake.Calls.Count);
    }

    [Fact]
    public async Task AnOlderAgentIsUpdatedAtLaunchWithoutAskingAndSaidOnce()
    {
        var fake = new Fake("""{"auto":"update","action":"update","version":"0.25.0","build":"public"}""");
        var offer = Offer(fake);
        await offer.StartAsync();
        Assert.True(!offer.IsPresented && offer.Phase == AgentOfferPhase.Present && offer.UpdatedVersion == "0.25.0");
        Assert.Equal(["agent install --by notes --auto"], fake.Calls);
        offer.ForgetUpdate();
        Assert.Null(offer.UpdatedVersion);
    }

    const string Updated = """{"auto":"update","action":"update","version":"0.26.0","build":"public"}""";

    [Fact]
    public async Task AFailureAtLaunchIsTriedAgainAndLeavesWhy()
    {
        var fake = new Fake(Updated);
        fake.First.Enqueue(() => throw new AgentCommandException(AgentCommandProblem.NotRunnable, cause: new IOException("Access is denied")));
        fake.First.Enqueue(() => new(1, "", "nu9ve agent: the running agent (pid 7)\r\ndid not stop"));
        fake.First.Enqueue(() => new(Stdout: Auto("not_in_app", "0.24.0")));
        var offer = Offer(fake);
        await offer.StartAsync();
        Assert.True(offer.Phase == AgentOfferPhase.Present && offer.UpdatedVersion == "0.26.0" && !offer.IsPresented);
        Assert.Equal(AgentOffer.Retries, waits);
        Assert.Equal(["not updated, NotRunnable: Access is denied (try 1 of 4)",
            "not updated, Refused: the running agent (pid 7) did not stop (try 2 of 4)",
            "not updated, answered not_in_app (try 3 of 4)", "updated to 0.26.0 (try 4)"], notes);
    }

    [Fact]
    public async Task ItGivesUpInSilenceAndSaysSoInTheNotes()
    {
        var fake = new Fake(Updated);
        for (var i = 0; i < 5; i++) fake.First.Enqueue(() => throw new AgentCommandException(AgentCommandProblem.TimedOut));
        var offer = Offer(fake);
        await offer.StartAsync();
        Assert.Equal(4, fake.Calls.Count);
        Assert.True(notes.Count == 4 && notes[^1] == "not updated, TimedOut (try 4 of 4)");
        Assert.True(offer.Phase == AgentOfferPhase.Unknown && offer.Error is null && !offer.IsPresented);
    }

    [Theory]
    [InlineData("keep", "0.26.0")]
    [InlineData("qa", null)]
    [InlineData("unsupported", null)]
    [InlineData("ask_install", null)]
    public async Task AnAnswerThatWouldNotChangeIsNotAskedAgain(string auto, string? installed)
    {
        var fake = new Fake(Auto(auto, installed));
        await Offer(fake).StartAsync();
        Assert.True(fake.Calls.Count == 1 && waits.Count == 0 && notes.Count == 0);
    }

    [Fact]
    public async Task WhatThePersonDidMeanwhileEndsTheTries()
    {
        var fake = new Fake(Auto("ask_install"));
        fake.First.Enqueue(() => throw new AgentCommandException(AgentCommandProblem.TimedOut));
        AgentOffer? offer = null;
        between = _ => offer!.ActivateAsync();
        offer = Offer(fake);
        await offer.StartAsync();
        Assert.Equal(AgentOfferPhase.Activated, offer.Phase);
        Assert.Equal("agent install --by notes", fake.Calls[^1]);
        Assert.False(offer.IsPresented);
    }

    [Fact]
    public void TheNotesGoBesideTheAnswer()
    {
        var folder = Directory.CreateTempSubdirectory();
        try
        {
            var memory = AgentOfferMemory.InFile(Path.Combine(folder.FullName, "app", "agent-offer.txt"));
            memory.Note!("one");
            memory.Note("two");
            memory.Write("declined");
            var log = Path.Combine(folder.FullName, "app", "agent-offer.log");
            Assert.Collection(File.ReadAllLines(log), l => Assert.EndsWith("Z one", l), l => Assert.EndsWith("Z two", l));
            Assert.Equal("declined", memory.Read());
            File.WriteAllText(log, new string('x', 70_000));
            memory.Note("three");
            Assert.EndsWith("Z three", Assert.Single(File.ReadAllLines(log)));
        }
        finally { folder.Delete(recursive: true); }
    }

    [Fact]
    public async Task WithNothingThatProvesTheCopyItIsOfferedOnlyWhereItIsAskedFor()
    {
        var fake = new Fake(Auto("unsupported"));
        var offer = Offer(fake);
        await offer.StartAsync();
        Assert.True(!offer.IsPresented && offer.Phase == AgentOfferPhase.Offered, "nothing proves this copy is the official one");
        Assert.False(await offer.RequireAgentAsync());
        Assert.True(offer.IsPresented);
        await offer.ActivateAsync();
        Assert.Equal(AgentOfferPhase.Activated, offer.Phase);
    }

    [Fact]
    public async Task NotNowIsRememberedAndTheOfferStaysInContext()
    {
        var fake = new Fake(Auto("ask_install"));
        var first = Offer(fake);
        await first.StartAsync();
        first.Decline();
        Assert.True(!first.IsPresented && first.Answer == AgentOfferAnswer.Declined);
        var next = Offer(fake);
        await next.StartAsync();
        Assert.True(!next.IsPresented && next.Phase == AgentOfferPhase.Offered);
        Assert.False(await next.RequireAgentAsync());
        Assert.True(next.IsPresented);
    }

    [Theory]
    [InlineData("keep", "0.16.1", AgentOfferPhase.Present)]
    [InlineData("unsupported", "0.3.0", AgentOfferPhase.Present)]
    [InlineData("qa", "0.16.1", AgentOfferPhase.Present)]
    [InlineData("qa", null, AgentOfferPhase.Offered)]
    [InlineData("app_elsewhere", null, AgentOfferPhase.Unavailable)]
    public async Task NoSheetWithAnAgentInQAOrInAnotherPlace(string auto, string? installed, AgentOfferPhase phase)
    {
        var offer = Offer(new Fake(Auto(auto, installed)));
        await offer.StartAsync();
        Assert.True(!offer.IsPresented && offer.Phase == phase);
    }

    [Fact]
    public async Task ACopyThatMayNotInstallExplainsAndNeverInstalls()
    {
        var fake = new Fake(Auto("app_elsewhere"));
        var offer = Offer(fake);
        Assert.False(await offer.RequireAgentAsync());
        await offer.ActivateAsync();
        Assert.Equal(AgentOfferPhase.Unavailable, offer.Phase);
        Assert.DoesNotContain("agent install --by notes", fake.Calls);
        Assert.Contains("instala Notas", Words.Status(offer));
    }

    [Fact]
    public async Task AFailureSaysWhyAndCanBeTriedAgain()
    {
        var fake = new Fake(Auto("unsupported")) { Install = new(1, "", "nu9ve agent: disk full.\r\n") };
        var offer = Offer(fake);
        await offer.StartAsync();
        await offer.ActivateAsync();
        Assert.Equal("No se pudieron activar: disk full.", Words.Status(offer));
        Assert.Null(offer.Answer);
        await offer.LookAsync();
        Assert.Equal(AgentOfferPhase.Failed, offer.Phase);
        fake.Install = new(Stdout: """{"action":"keep"}""");
        await offer.ActivateAsync();
        Assert.Equal(AgentOfferPhase.Activated, offer.Phase);
    }

    [Fact]
    public async Task ABinaryThatDoesNotAnswerIsSilentAtLaunchAndSaidInContext()
    {
        var offer = new AgentOffer("notes", _ => throw new AgentCommandException(AgentCommandProblem.NotRunnable), Words, new(() => null, _ => { }), _ => Task.CompletedTask);
        await offer.StartAsync();
        Assert.True(offer.Phase == AgentOfferPhase.Unknown && !offer.IsPresented);
        Assert.False(await offer.RequireAgentAsync());
        Assert.True(offer.Phase == AgentOfferPhase.Failed && offer.IsPresented);
        Assert.Equal(AgentCommandProblem.BadReply, Assert.Throws<AgentCommandException>(() => AgentReply.Of(new(Stdout: "hola"))).Problem);
    }

    [Fact]
    public async Task LookingNeverInstallsNorUpdatesAndUpdateDoes()
    {
        var fake = new Fake("", "outdated") { Install = new(Stdout: """{"action":"update","version":"0.16.1"}""") };
        var offer = Offer(fake);
        await offer.LookAsync();
        Assert.True(await offer.RequireAgentAsync());
        Assert.Equal(["agent state", "agent state"], fake.Calls);
        Assert.Equal(AgentPresence.Outdated, offer.Presence);
        Assert.Contains("más nuevo", Words.Status(offer));
        fake.State = "running";
        await offer.UpdateAsync();
        Assert.True(offer.Phase == AgentOfferPhase.Present && offer.Presence == AgentPresence.Running && offer.UpdatedVersion == "0.16.1");
        Assert.Null(Words.Status(offer));
        offer.ForgetUpdate();
        Assert.Null(offer.UpdatedVersion);
    }

    [Fact]
    public async Task AStoppedAgentIsStarted()
    {
        var fake = new Fake("", "installed") { Start = new(1, "", "nu9ve agent: access denied") };
        var offer = Offer(fake);
        await offer.LookAsync();
        Assert.Equal(Words.Stopped, Words.Status(offer));
        await offer.StartAgentAsync();
        Assert.Contains("access denied", Words.Status(offer));
        await offer.LookAsync();
        Assert.Equal(AgentOfferPhase.Failed, offer.Phase);
        fake.Start = new(Stdout: """{"started":true}""");
        fake.State = "running";
        await offer.StartAgentAsync();
        Assert.True(offer.Phase == AgentOfferPhase.Present && offer.Presence == AgentPresence.Running);
    }

    [Fact]
    public async Task AStaleOfferDoesNotOpenTheSheet()
    {
        var fake = new Fake(Auto("ask_install"));
        var offer = Offer(fake);
        await offer.StartAsync();
        Assert.True(await offer.MaySheetOpenAsync());
        fake.State = "installed";
        Assert.False(await offer.MaySheetOpenAsync());
        Assert.True(offer.Phase == AgentOfferPhase.Present && !offer.IsPresented && offer.Answer is null);
    }

    [Fact]
    public async Task NoSheetOpensDuringAnInstallation()
    {
        var fake = new Fake(Auto("unsupported")) { Gate = new() };
        var offer = Offer(fake);
        await offer.StartAsync();
        var installing = offer.ActivateAsync();
        Assert.Equal(AgentOfferPhase.Installing, offer.Phase);
        Assert.False(await offer.RequireAgentAsync());
        Assert.False(offer.IsPresented);
        offer.Decline();
        Assert.Null(offer.Answer);
        fake.Gate.SetResult();
        await installing;
        Assert.Equal(AgentOfferPhase.Activated, offer.Phase);
        fake.State = "running";
        await offer.LookAsync();
        Assert.Equal(AgentOfferPhase.Activated, offer.Phase);
    }

    [Fact]
    public async Task TheAccountLineSaysWhenItsModuleComesApart()
    {
        var offer = Offer(new Fake(Auto("unsupported", build: "cloud")));
        await offer.StartAsync();
        Assert.True(offer.CarriesAccount);
        Assert.DoesNotContain("aparte", Words.Common(true)[0]);
        Assert.Contains("aparte", Words.Common(false)[0]);
        Assert.Throws<ArgumentException>(() => new AgentOffer("Mi App", new Fake("").Run, Words, new(() => null, _ => { })));
    }

    [Fact]
    public void TheAnswerIsKeptInAFile()
    {
        var folder = Directory.CreateTempSubdirectory("nu9ve-offer-");
        try
        {
            var memory = AgentOfferMemory.InFile(Path.Combine(folder.FullName, "datos", "agent-offer"));
            Assert.Null(memory.Read());
            memory.Write("declined");
            Assert.Equal("declined", memory.Read());
        }
        finally { folder.Delete(recursive: true); }
    }
}
