namespace Nu9ve.Sound;

/// <summary>The skin the window shows and the voice it sounds in (nu9ve-sound-v1 §3).</summary>
/// <param name="Skin">Its id: when it changes, <c>shift</c> sounds in the new voice.</param>
/// <param name="Voice">Null: the skin has no voice, and the app stays quiet with it.</param>
public readonly record struct SoundLook(string Skin, SoundTheme? Voice);

/// <summary>Where an app keeps its sound settings, its look and its moment: what <see cref="AppSounds"/> needs from it.</summary>
public sealed record SoundSource
{
    /// <summary>What is saved. Read when it starts, after a change and with <see cref="AppSounds.Reread"/>, not at every sound.</summary>
    public required Func<SoundSettings> Settings { get; init; }
    /// <summary>Saves at once, durably (§7).</summary>
    public required Action<SoundSettings> Save { get; init; }
    /// <summary>Asked at every sound, so a window that turned dark sounds dark.</summary>
    public required Func<SoundLook> Look { get; init; }
    /// <summary>The moment (§6), asked at every sound: what is in front, who records, what plays.</summary>
    public required Func<SoundContext> Moment { get; init; }
    /// <summary>Whether this installation already showed the first-sound line (§7), and keeping that it did.</summary>
    public required Func<bool> NoticeShown { get; init; }
    public required Action KeepNoticeShown { get; init; }
}

/// <summary>
/// An app's interface sounds, attached: the views report what happened (<see cref="Play(SoundCue, double, double?, Func{SoundContext, SoundContext}?)"/>),
/// the settings and the moment decide (<see cref="InterfaceSounds"/>), the player plays. The pair of <c>AppSounds</c> of
/// Nu9veSoundUI. Nothing sounds until <see cref="Attach"/>, which on Windows is of <c>Nu9ve.WinUI.Sound.AppSoundsPlayer</c>;
/// the settings work without it. From the window's thread; a sound asked from another one goes there.
/// </summary>
public sealed class AppSounds
{
    readonly SoundSource source;
    InterfaceSounds? sounds;
    SynchronizationContext? home;
    int thread;
    string skin;

    public AppSounds(SoundSource source)
    {
        this.source = source;
        Settings = source.Settings();
        skin = source.Look().Skin;
    }

    public SoundSettings Settings { get; private set; }

    /// <summary>For the title of a menu: «Silenciar sonidos» or «Sonidos: silenciados» (§7).</summary>
    public bool Muted => !Settings.Enabled;

    /// <summary>The skin the window shows now has a voice.</summary>
    public bool HasVoice => source.Look().Voice is not null;

    /// <summary>
    /// The line «Los sonidos de la interfaz están encendidos · Silenciar · Ajustes» (§7): from the first sound of this
    /// installation until somebody closes it or silences the app.
    /// </summary>
    public bool ShowsNotice { get; private set; }

    /// <summary>The settings changed, wherever it was.</summary>
    public event Action? Changed;
    /// <summary><see cref="ShowsNotice"/> changed. It may be in the middle of the gesture that sounded: build nothing heavy here.</summary>
    public event Action? NoticeChanged;

    public bool IsAttached => sounds is not null;

    /// <summary>Starts sounding through <paramref name="output"/>. A second call does nothing.</summary>
    public void Attach(ISoundSink output)
    {
        if (sounds is not null) return;
        (home, thread) = (SynchronizationContext.Current, Environment.CurrentManagedThreadId);
        Settings = source.Settings();
        var look = source.Look();
        skin = look.Skin;
        sounds = new InterfaceSounds(output, look.Voice, Settings, noticeShown: source.NoticeShown());
        sounds.FirstSound += (_, _) =>
        {
            source.KeepNoticeShown();
            Notice(true);
        };
    }

    /// <summary>Stops sounding.</summary>
    public void Detach() => sounds = null;

    /// <summary>
    /// What <paramref name="signal"/> sounds like, if the settings and the moment allow it: what was decided, or null
    /// without a signal, before <see cref="Attach"/> or from another thread. <paramref name="placement"/>: −1 the left
    /// edge of the window, 1 the right one. <paramref name="adjusting"/> changes the moment for this sound only.
    /// </summary>
    public SoundDecision? Play(SoundCue? signal, double placement = 0, double? intensity = null, Func<SoundContext, SoundContext>? adjusting = null)
    {
        if (signal is not { } cue || sounds is not { } now) return null;
        if (home is not null && Environment.CurrentManagedThreadId != thread)
        {
            home.Post(_ => Play(cue, placement, intensity, adjusting), null);
            return null;
        }
        now.Context = Moment(adjusting);
        now.Theme = source.Look().Voice;
        return now.Play(cue, placement, intensity);
    }

    /// <summary>The same for a signal by its kind; <paramref name="direction"/> follows a move: −1 back, 1 forward.</summary>
    public SoundDecision? Play(SoundCueKind kind, int direction = 0) => Play(new SoundCue(kind, direction));

    /// <summary>The end of one or more long actions: a failure wins over a success (§2). Also with the app in the background (§6).</summary>
    public SoundDecision? JobsEnded(bool failed) => Play(failed ? SoundCueKind.JobFailed : SoundCueKind.JobSucceeded);

    /// <summary>What a signal would do now, without sounding: for a sound that the app makes itself. Also before <see cref="Attach"/>.</summary>
    public SoundDecision Decide(SoundCue signal) => SoundDecision.Of(signal, Settings, Moment(null));

    /// <summary>Whether a system notice may carry its theme sound now, and at what gain (§6). Also before <see cref="Attach"/>.</summary>
    public SoundDecision NotificationSound() => SoundDecision.OfNotification(Settings, Moment(null));

    SoundContext Moment(Func<SoundContext, SoundContext>? adjusting) => adjusting is null ? source.Moment() : adjusting(source.Moment());

    /// <summary>Changes the settings over what is saved now, saves them and applies them at once.</summary>
    public void Change(Func<SoundSettings, SoundSettings> edit)
    {
        var saved = source.Settings();
        var next = edit(saved);
        if (!next.Equals(saved)) source.Save(next);
        Apply(source.Settings());
    }

    /// <summary>«Silenciar» and «Activar» of a menu or a key: durable.</summary>
    /// <param name="answers">Turning them on answers with the sound of a switch.</param>
    public void ToggleMuted(bool answers = false)
    {
        Change(settings => settings with { Enabled = !settings.Enabled });
        if (answers && !Muted) Play(SoundCueKind.ToggleOn);
    }

    /// <summary>The first-sound line's «Silenciar»: it never turns them back on (§7).</summary>
    public void Mute() => Change(settings => settings with { Enabled = false });

    /// <summary>The first-sound line was closed.</summary>
    public void DismissNotice() => Notice(false);

    /// <summary>
    /// The settings or the look changed elsewhere (Ajustes, the engine): reads both again. The new voice gets ready before
    /// its first click, and a new skin sounds <c>shift</c> in it (§3).
    /// </summary>
    public void Reread()
    {
        Apply(source.Settings());
        var look = source.Look();
        if (sounds is not null) sounds.Theme = look.Voice;
        if (look.Skin == skin) return;
        skin = look.Skin;
        Play(SoundCueKind.SpaceEntered);
    }

    void Apply(SoundSettings next)
    {
        if (next.Equals(Settings)) return;
        Settings = next;
        if (sounds is not null)
        {
            sounds.Settings = next;
            // A look may give no voice while the app is silent, so that nothing opens the audio.
            sounds.Theme = source.Look().Voice;
        }
        if (Muted) Notice(false);
        Changed?.Invoke();
    }

    void Notice(bool shows)
    {
        if (ShowsNotice == shows) return;
        ShowsNotice = shows;
        NoticeChanged?.Invoke();
    }
}
