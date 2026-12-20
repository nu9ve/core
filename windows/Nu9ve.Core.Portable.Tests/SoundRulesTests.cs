using System.Text.Json.Nodes;
using Nu9ve.Sound;
using Nu9ve.Theme;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>
/// nu9ve-sound-v1 §2, §3, §6 and §7 against data/sound-examples-v1.json, written by scripts/sound-examples.py: the same
/// signals, skins, settings and moments give the same answers here as in SoundRulesTests of swift/Tests/Nu9veSoundTests.
/// Then the player's rules and InterfaceSounds with a sink that plays nothing. Nothing here opens the audio.
/// </summary>
public class SoundRulesTests
{
    static JsonNode Data() => Examples.Load("sound-examples-v1.json");

    static SoundSettings Settings(JsonNode s)
    {
        var mix = new Dictionary<string, double>(StringComparer.Ordinal);
        foreach (var (name, value) in s["mix"]!.AsObject())
        {
            Assert.NotNull(SoundCategory.From(name));
            mix[name] = value!.GetValue<double>();
        }
        return new SoundSettings
        {
            Enabled = s["enabled"]!.GetValue<bool>(),
            Volume = s["volume"]!.GetValue<double>(),
            Haptics = s["haptics"]!.GetValue<bool>(),
            Mix = mix,
            WhileRecording = SoundCodes.Policy(s["while_recording"]!.GetValue<string>()) ?? throw new InvalidOperationException(),
            QuietWhilePlaying = s["quiet_while_playing"]!.GetValue<bool>(),
        };
    }

    [Fact]
    public void EverySignalPlaysTheReferenceGesture()
    {
        var data = Data();
        var signals = data["signals"]!.AsArray();
        var background = data["background"]!.AsArray().Select(node => node!.GetValue<string>()).ToHashSet();
        Assert.Equal(Enum.GetValues<SoundCueKind>().Select(kind => kind.Code()).ToArray(),
            signals.Select(row => row!["signal"]!.GetValue<string>()).ToArray());
        foreach (var row in signals)
        {
            var name = row!["signal"]!.GetValue<string>();
            var signal = new SoundCue(SoundCodes.Cue(name) ?? throw new InvalidOperationException(name));
            Assert.True(row["gesture"]!.GetValue<string>() == signal.Gesture.Code(), name);
            Assert.True(row["category"]!.GetValue<string>() == signal.Category.Name, name);
            Assert.True(row["level"]!.GetValue<double>() == signal.Level, name);
            Assert.True(background.Contains(name) == signal.SoundsInBackground, name);
        }
    }

    [Fact]
    public void EverySkinHasTheReferenceVoice()
    {
        foreach (var row in Data()["skins"]!.AsArray())
        {
            var skin = row!["skin"]!.GetValue<string>();
            var dark = row["dark"]!.GetValue<bool>();
            Assert.True(row["theme"]?.GetValue<string>() == SoundVoices.ForSkin(skin, dark)?.Code(), $"{skin} dark={dark}");
        }
        // Every skin of the theme catalog has a voice (§3).
        foreach (var skin in Enum.GetValues<ThemeSkin>())
            Assert.True(SoundVoices.ForSkin(skin, dark: false) is not null, skin.ToString());
    }

    [Fact]
    public void SettingsAreReadLikeTheReference()
    {
        foreach (var row in Data()["settings"]!.AsArray())
        {
            var read = SoundSettings.Read(row!["text"]!.GetValue<string>());
            Assert.True(Settings(row["settings"]!) == read, $"{row["name"]!.GetValue<string>()}: {read.ToCanonicalString()}");
        }
        Assert.Equal(SoundSettings.Default, SoundSettings.Read("{}"));
        Assert.Equal(SoundSettings.Default, SoundSettings.Read("not json"));
    }

    [Fact]
    public void SettingsSurviveTheirOwnBytes()
    {
        var music = SoundCategory.From("music") ?? throw new InvalidOperationException();
        var settings = (SoundSettings.Default with { Volume = 0.35, WhileRecording = SoundRecordingPolicy.QuietInterface, QuietWhilePlaying = true })
            .WithMix(music, 0.2);
        Assert.Equal(settings, SoundSettings.Read(settings.ToCanonicalString()));
        Assert.Equal(0.2, settings.LevelOf(music));
        Assert.Equal(1.0, SoundSettings.Default.LevelOf(music));
    }

    [Fact]
    public void DecisionsAreTheReference()
    {
        foreach (var row in Data()["decisions"]!.AsArray())
        {
            var name = row!["name"]!.GetValue<string>();
            var c = row["context"]!;
            var context = new SoundContext(c["active"]!.GetValue<bool>(), c["system_effects"]!.GetValue<bool>(),
                c["recording"]!.GetValue<bool>(), c["playback"]!.GetValue<bool>(), c["screen_reader"]!.GetValue<bool>());
            var settings = Settings(row["settings"]!);
            var signal = row["signal"]!.GetValue<string>();
            var got = signal == "notification"
                ? SoundDecision.OfNotification(settings, context)
                : SoundDecision.Of(new SoundCue(SoundCodes.Cue(signal) ?? throw new InvalidOperationException(signal)), settings, context);
            var want = row["decision"]!;
            if (want["plays"]!.GetValue<bool>())
                Assert.True(SoundDecision.Play(want["gain"]!.GetValue<double>()) == got, $"{name}: {got}");
            else
                Assert.True(SoundDecision.Quiet(SoundCodes.Reason(want["reason"]!.GetValue<string>())!.Value) == got, $"{name}: {got}");
        }
    }

    [Fact]
    public void ACategoryNameIsChecked()
    {
        Assert.NotNull(SoundCategory.From("music"));
        Assert.Null(SoundCategory.From("Música"));
        Assert.Null(SoundCategory.From(""));
        Assert.Null(SoundCategory.From("1st"));
        Assert.Equal("screen_reader", SoundQuietReason.ScreenReader.Code());
        Assert.Equal("toggleOn", SoundGesture.ToggleOn.Code());
        Assert.Equal("win99", SoundTheme.Win99.Code());
        Assert.Equal("keep_playing", SoundRecordingPolicy.KeepPlaying.Code());
    }

    // MARK: The player's rules

    [Fact]
    public void ATakeTooSoonDoesNotPlayAndRepeatsSoften()
    {
        var throttle = new SoundThrottle();
        var start = new DateTimeOffset(2026, 12, 19, 12, 0, 0, TimeSpan.Zero);
        Assert.Equal(1.0, throttle.Take(SoundGesture.Select, start));
        Assert.Null(throttle.Take(SoundGesture.Select, start.AddMilliseconds(10)));
        Assert.Equal(0.94, throttle.Take(SoundGesture.Select, start.AddMilliseconds(20)));
        var gain = 1.0;
        for (var i = 1; i <= 20; i++) gain = throttle.Take(SoundGesture.Select, start.AddMilliseconds(20 + 20 * i)) ?? 0;
        Assert.Equal(SoundThrottle.StreakFloor, gain);
        // After a pause the run starts again; a gesture without a limit never softens.
        Assert.Equal(1.0, throttle.Take(SoundGesture.Select, start.AddSeconds(5)));
        Assert.Equal(1.0, throttle.Take(SoundGesture.Success, start));
        Assert.Equal(1.0, throttle.Take(SoundGesture.Success, start.AddMilliseconds(1)));
        Assert.Equal(4, SoundThrottle.MaximumVoices(SoundGesture.Select));
        Assert.Equal(3, SoundThrottle.MaximumVoices(SoundGesture.Achievement));
    }

    [Fact]
    public void APackNamesEachFile()
    {
        Assert.Equal("win99/tab+1-0.wav", SoundRecipe.PackPath(SoundTheme.Win99, SoundGesture.Tab, 1, 0));
        Assert.Equal("light/select-2.wav", SoundRecipe.PackPath(SoundTheme.Light, SoundGesture.Select, 1, 2));
        Assert.Equal("matrix/nav-1-1.wav", SoundRecipe.PackPath(SoundTheme.Matrix, SoundGesture.Nav, -1, 1));
        Assert.Equal((-37.0, -20.0), SoundRecipe.Target(SoundGesture.Hover));
        Assert.Equal((-14.0, -3.0), SoundRecipe.Target(SoundGesture.Achievement));
    }

    // MARK: InterfaceSounds, as in Swift

    sealed class Silent : ISoundSink
    {
        public readonly List<SoundTheme> Prepared = new();
        public readonly List<(SoundGesture Gesture, SoundTheme Theme, SoundExpression Expression)> Played = new();
        public void Prepare(SoundTheme theme, SoundGesture[] gestures) => Prepared.Add(theme);
        public void Play(SoundGesture gesture, SoundTheme theme, SoundExpression expression, DateTimeOffset now) =>
            Played.Add((gesture, theme, expression));
    }

    [Fact]
    public void ASignalReachesThePlayerWithItsGainAndMovement()
    {
        var output = new Silent();
        var sounds = new InterfaceSounds(output, SoundVoices.ForSkin("terminal", dark: true));
        Assert.Equal(new[] { SoundTheme.Matrix }, output.Prepared);
        sounds.Play(new SoundCue(SoundCueKind.Tab, Direction: 1), placement: 0.5);
        var (gesture, theme, expression) = output.Played[0];
        Assert.Equal(SoundGesture.Tab, gesture);
        Assert.Equal(SoundTheme.Matrix, theme);
        Assert.Equal(1, expression.Direction);
        Assert.Equal(0.5, expression.Placement);
        Assert.Equal(0.6, expression.Level);
        sounds.Play(new SoundCue(SoundCueKind.Expand, DurationMs: 300));
        Assert.Equal(300, output.Played[1].Expression.DurationMs);
    }

    [Fact]
    public void RecordingSoundsByDefaultAndQuietsByChoice()
    {
        var output = new Silent();
        var sounds = new InterfaceSounds(output, SoundTheme.Light);
        sounds.Context = sounds.Context with { Recording = true };
        Assert.Equal(0.6, sounds.Play(SoundCueKind.Press).Gain);
        Assert.Equal(0.6, sounds.NotificationSound().Gain);
        sounds.Settings = sounds.Settings with { WhileRecording = SoundRecordingPolicy.QuietAll };
        Assert.Equal(SoundDecision.Quiet(SoundQuietReason.Recording), sounds.Play(SoundCueKind.Press));
        Assert.Equal(SoundDecision.Quiet(SoundQuietReason.Recording), sounds.NotificationSound());
        Assert.Single(output.Played);
    }

    [Fact]
    public void OwnPlaybackSoundsByDefaultAndQuietsByChoice()
    {
        var output = new Silent();
        var sounds = new InterfaceSounds(output, SoundTheme.Light);
        sounds.Context = sounds.Context with { Playback = true };
        Assert.Equal(0.6, sounds.Play(SoundCueKind.Press).Gain);
        sounds.Settings = sounds.Settings with { QuietWhilePlaying = true };
        Assert.Equal(SoundDecision.Quiet(SoundQuietReason.Playback), sounds.Play(SoundCueKind.Press));
        Assert.Equal(SoundDecision.Quiet(SoundQuietReason.Playback), sounds.Play(SoundCueKind.JobSucceeded));
        Assert.Equal(0.6, sounds.NotificationSound().Gain);
        sounds.Context = sounds.Context with { Playback = false };
        Assert.Equal(0.6, sounds.Play(SoundCueKind.Press).Gain);
        Assert.Equal(2, output.Played.Count);
    }

    [Fact]
    public void TheFirstSoundAsksForTheNoticeOnce()
    {
        var output = new Silent();
        var notices = 0;
        var sounds = new InterfaceSounds(output, SoundTheme.Light);
        sounds.FirstSound += (_, _) => notices++;
        sounds.Settings = sounds.Settings with { Enabled = false };
        sounds.Play(SoundCueKind.Press);
        Assert.Equal(0, notices);
        sounds.Settings = sounds.Settings with { Enabled = true };
        sounds.Play(SoundCueKind.Press);
        sounds.Play(SoundCueKind.Press);
        Assert.Equal(1, notices);
        Assert.True(sounds.NoticeShown);
    }

    [Fact]
    public void ASkinWithoutAVoiceIsQuiet()
    {
        var output = new Silent();
        var sounds = new InterfaceSounds(output, SoundVoices.ForSkin("dither", dark: false));
        Assert.Equal(SoundDecision.Quiet(SoundQuietReason.NoVoice), sounds.Play(SoundCueKind.Press));
        Assert.Empty(output.Played);
        Assert.Empty(output.Prepared);
        sounds.Theme = SoundTheme.Win99;
        Assert.Equal(new[] { SoundTheme.Win99 }, output.Prepared);
    }
}
