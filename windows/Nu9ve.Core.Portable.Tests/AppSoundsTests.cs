using Nu9ve.Sound;
using Xunit;

namespace Nu9ve.Core.Tests;

public class AppSoundsTests
{
    sealed class Sink : ISoundSink
    {
        public List<(SoundGesture Gesture, SoundTheme Theme)> Played { get; } = [];
        public List<SoundTheme> Prepared { get; } = [];
        public void Prepare(SoundTheme theme, SoundGesture[] gestures) => Prepared.Add(theme);
        public void Play(SoundGesture gesture, SoundTheme theme, SoundExpression expression, DateTimeOffset now) => Played.Add((gesture, theme));
    }

    /// <summary>What an app gives: here, in memory.</summary>
    sealed class App
    {
        public SoundSettings Saved = SoundSettings.Default;
        public SoundLook Look = new("glass", SoundTheme.Light);
        public SoundContext Moment = SoundContext.Calm;
        public bool NoticeShown;
        public int Saves;
        public readonly Sink Sink = new();
        public readonly AppSounds Sounds;

        public App(bool attached = true, bool noticeShown = true)
        {
            NoticeShown = noticeShown;
            Sounds = new(new()
            {
                Settings = () => Saved, Save = next => { Saved = next; Saves++; }, Look = () => Look, Moment = () => Moment,
                NoticeShown = () => NoticeShown, KeepNoticeShown = () => NoticeShown = true,
            });
            if (attached) Sounds.Attach(Sink);
        }
    }

    [Fact]
    public void NothingSoundsBeforeAttachingAndTheSettingsWork()
    {
        var app = new App(attached: false);
        Assert.Null(app.Sounds.Play(SoundCueKind.Press));
        app.Sounds.ToggleMuted();
        Assert.True(app.Sounds.Muted);
        Assert.False(app.Saved.Enabled);
        Assert.Equal(SoundQuietReason.Off, app.Sounds.NotificationSound().Reason);
        Assert.Empty(app.Sink.Prepared);
    }

    [Fact]
    public void TheMomentAndTheVoiceAreReadAtEachSound()
    {
        var app = new App();
        Assert.True(app.Sounds.Play(SoundCueKind.Press)!.Value.Plays);
        app.Moment = app.Moment with { Active = false };
        Assert.Equal(SoundQuietReason.Background, app.Sounds.Play(SoundCueKind.Press)!.Value.Reason);
        Assert.True(app.Sounds.JobsEnded(failed: true)!.Value.Plays);
        Assert.True(app.Sounds.Play(new SoundCue(SoundCueKind.Press), adjusting: now => now with { Active = true })!.Value.Plays);
        app.Look = new("glass", SoundTheme.Dark);
        app.Sounds.JobsEnded(failed: false);
        Assert.Equal([(SoundGesture.Select, SoundTheme.Light), (SoundGesture.Error, SoundTheme.Light), (SoundGesture.Select, SoundTheme.Light), (SoundGesture.Success, SoundTheme.Dark)], app.Sink.Played);
        Assert.Null(app.Sounds.Play((SoundCue?)null));
    }

    [Fact]
    public void TheFirstSoundSaysThatTheyAreOnOnce()
    {
        var app = new App(noticeShown: false);
        var told = 0;
        app.Sounds.NoticeChanged += () => told++;
        app.Moment = app.Moment with { Active = false };
        app.Sounds.Play(SoundCueKind.Press);
        Assert.False(app.Sounds.ShowsNotice);
        app.Moment = SoundContext.Calm;
        app.Sounds.Play(SoundCueKind.Press);
        app.Sounds.Play(SoundCueKind.Press);
        Assert.True(app.Sounds.ShowsNotice);
        Assert.True(app.NoticeShown);
        Assert.Equal(1, told);
        app.Sounds.DismissNotice();
        app.Sounds.Play(SoundCueKind.Press);
        Assert.False(app.Sounds.ShowsNotice);
        Assert.Equal(2, told);
    }

    [Fact]
    public void TheLinesSilenceOnlyTurnsOffAndTakesTheLineAway()
    {
        var app = new App(noticeShown: false);
        app.Sounds.Play(SoundCueKind.Press);
        app.Sounds.Mute();
        app.Sounds.Mute();
        Assert.True(app.Sounds.Muted);
        Assert.False(app.Sounds.ShowsNotice);
        Assert.Equal(1, app.Saves);
        Assert.Equal(SoundQuietReason.Off, app.Sounds.Play(SoundCueKind.Press)!.Value.Reason);
    }

    [Fact]
    public void TurningThemOnAnswersOnlyWhenAsked()
    {
        var app = new App();
        app.Sounds.ToggleMuted(answers: true);
        Assert.Empty(app.Sink.Played);
        app.Sounds.ToggleMuted(answers: true);
        Assert.Equal([(SoundGesture.ToggleOn, SoundTheme.Light)], app.Sink.Played);
        app.Sounds.ToggleMuted();
        app.Sounds.ToggleMuted();
        Assert.Single(app.Sink.Played);
    }

    [Fact]
    public void ANewSkinSoundsInItsOwnVoiceAndANewModeOnlyGetsReady()
    {
        var app = new App();
        app.Look = new("glass", SoundTheme.Dark);
        app.Sounds.Reread();
        Assert.Empty(app.Sink.Played);
        app.Look = new("win9x", SoundTheme.Win99);
        app.Sounds.Reread();
        app.Sounds.Reread();
        Assert.Equal([(SoundGesture.Shift, SoundTheme.Win99)], app.Sink.Played);
        Assert.Equal([SoundTheme.Light, SoundTheme.Dark, SoundTheme.Win99], app.Sink.Prepared);
        app.Look = new("mine", null);
        app.Sounds.Reread();
        Assert.False(app.Sounds.HasVoice);
        Assert.Equal(SoundQuietReason.NoVoice, app.Sounds.Play(SoundCueKind.Press)!.Value.Reason);
    }

    [Fact]
    public void WhatChangesElsewhereIsReadAgainAndToldOnce()
    {
        var app = new App();
        var told = 0;
        app.Sounds.Changed += () => told++;
        app.Saved = app.Saved with { Volume = 0 };
        Assert.True(app.Sounds.Play(SoundCueKind.Press)!.Value.Plays);
        app.Sounds.Reread();
        app.Sounds.Reread();
        Assert.Equal(SoundQuietReason.Muted, app.Sounds.Play(SoundCueKind.Press)!.Value.Reason);
        Assert.Equal(1, told);
        // The change goes over what is saved now, not over what this one last read.
        app.Saved = app.Saved with { Haptics = false };
        app.Sounds.Change(settings => settings with { Volume = 1 });
        Assert.False(app.Saved.Haptics);
        Assert.Equal(1, app.Saved.Volume);
        Assert.Equal(1, app.Sounds.Decide(new SoundCue(SoundCueKind.Press)).Gain);
    }

    sealed class Queue : SynchronizationContext
    {
        public readonly System.Collections.Concurrent.ConcurrentQueue<Action> Waiting = new();
        public override void Post(SendOrPostCallback d, object? state) => Waiting.Enqueue(() => d(state));
    }

    [Fact]
    public void FromAnotherThreadItGoesToTheWindows()
    {
        var (queue, before) = (new Queue(), SynchronizationContext.Current);
        SynchronizationContext.SetSynchronizationContext(queue);
        try
        {
            var app = new App();
            SoundDecision? there = SoundDecision.Play(1);
            var other = new Thread(() => there = app.Sounds.Play(SoundCueKind.Press));
            other.Start();
            other.Join();
            Assert.Null(there);
            Assert.Empty(app.Sink.Played);
            Assert.True(queue.Waiting.TryDequeue(out var later));
            later();
            Assert.Single(app.Sink.Played);
        }
        finally { SynchronizationContext.SetSynchronizationContext(before); }
    }
}
