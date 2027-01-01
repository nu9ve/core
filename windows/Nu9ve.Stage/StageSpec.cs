using Microsoft.Graphics.Canvas;
using Nu9ve.WinUI.Setup;
using Windows.Foundation;

namespace Nu9ve.Stage;

/// <summary>The colors (0xRRGGBB) and letters of a style's page, over its drawing.</summary>
public sealed record StageLook
{
    public required uint Ink { get; init; }
    /// <summary>What sits behind the text in the drawing: for the flyout and to check contrast.</summary>
    public required uint Paper { get; init; }
    public required uint Accent { get; init; }
    public required uint Line { get; init; }
    public required uint Selected { get; init; }
    /// <summary>The main button, from top to bottom, and its text.</summary>
    public required (uint Top, uint Bottom, uint Text) Go { get; init; }
    public double Radius { get; init; } = 6;
    public string TitleFont { get; init; } = "Segoe UI Variable Display";
    public double TitleSize { get; init; } = 28;
    /// <summary>How heavy the titles are, 1…999: 400 regular, 600 semibold, 700 bold.</summary>
    public ushort TitleWeight { get; init; } = 400;
    public string BodyFont { get; init; } = "Segoe UI Variable Text";
    public double BodySize { get; init; } = 14;
    /// <summary>The window's own buttons, when they sit on something other than the page.</summary>
    public uint? Buttons { get; init; }
}

/// <summary>One of the ways a Setup and its app look: the choice of the welcome page.</summary>
public sealed record StageStyle
{
    public required string Id { get; init; }
    public required string Label { get; init; }
    /// <summary>How the app is called in this style.</summary>
    public required string AppName { get; init; }
    /// <summary>The <c>.ico</c> of the window and the taskbar, and the picture beside the choice.</summary>
    public required string Icon { get; init; }
    public required string Picture { get; init; }
    public required StageLook Look { get; init; }
    public required Func<StageScene> Scene { get; init; }
    public StageTrack? Track { get; init; }
    /// <summary>Legacy install label. The installer now supplies its own verb for each action.</summary>
    public string? Install { get; init; }
    /// <summary>A custom label requests the app name after the localized Open verb.</summary>
    public string? Open { get; init; }
    public string? Ready { get; init; }
}

/// <summary>What a Setup says and how it is shaped. The names, the words, the art and the music are the app's.</summary>
public sealed record StageSpec
{
    public required InstallerVoice Voice { get; init; }
    /// <summary>
    /// The language of the installer's own words, its numbers and its dates, also with <c>--quiet</c>; the app gives its own
    /// words in the same one. <see cref="StageLanguages.Shown"/> is the one of the person's Windows. Null: Spanish.
    /// What Windows itself says of an error comes in the language of Windows.
    /// </summary>
    public StageLanguage? Language { get; init; }
    /// <summary>
    /// Optional ES/EN button (38 × 32). Provide the same setup in the other language. Only its copy is used,
    /// never its package, callbacks, scene, sound or installation options.
    /// </summary>
    public (Point At, Func<StageLanguage, StageSpec> Translate)? LanguagePicker { get; init; }

    internal StageSpec Translate(StageLanguage language)
    {
        if (LanguagePicker is not { } picker || language == Speaks) return this;
        var text = picker.Translate(language);
        if (text.Width != Width || text.Height != Height ||
            !StageWelcome.Accepts(language, text.Speaks, Identity, text.Identity, Styles.Select(s => s.Id), text.Styles.Select(s => s.Id))) return this;
        return this with
        {
            Language = language, Voice = Voice with { Language = language },
            What = text.What, Facts = text.Facts, Details = text.Details, Question = text.Question, Doing = text.Doing, Later = text.Later,
            Styles = Styles.Zip(text.Styles, (original, words) => original with
            {
                Label = words.Label, AppName = words.AppName, Open = words.Open, Ready = words.Ready,
            }).ToArray(),
        };
    }

    /// <summary>The identity of the only package this Setup installs.</summary>
    public required string Identity { get; init; }
    /// <summary>
    /// The identities the app had before, when it changed its name. Their packages, and the one of <see cref="Identity"/>
    /// from another signer, are removed after installing (<see cref="StageFormer"/>), so the app must keep nothing of the
    /// person's inside its package (windows-app-v1 §9).
    /// </summary>
    public string[] Former { get; init; } = [];
    public required StageStyle[] Styles { get; init; }
    public string? First { get; init; }
    public double Width { get; init; } = 760;
    public double Height { get; init; } = 770;
    /// <summary>Where the page goes in the drawing, and the corner of the sound, minimize and close buttons (114 × 32).</summary>
    public required Rect Page { get; init; }
    public required Point Buttons { get; init; }
    /// <summary>Where the main button goes when the drawing has a place for it, big and with its glyph; null: with the others.</summary>
    public Rect? Main { get; init; }
    /// <summary>The page is round: its text goes centred.</summary>
    public bool Centered { get; init; }
    /// <summary>
    /// The outline of the drawing with room for its shadow: outside it a click belongs to what is behind. The edge that
    /// is seen is the one of the drawing, which is transparent by pixel.
    /// </summary>
    public required OutlinePoint[] Outline { get; init; }
    /// <summary>The parts of the drawing that drag the window: nothing to press in them.</summary>
    public required Rect[] Drag { get; init; }
    public required string What { get; init; }
    /// <summary>Label and text of each fact after the version: where it goes, the person's data, the permissions.</summary>
    public required (string Label, string Text)[] Facts { get; init; }
    /// <summary>The longer facts behind «Detalles»: what changes in the system, the attributions.</summary>
    public required (string Label, string Text)[] Details { get; init; }
    /// <summary>Over the styles; null: «¿Cómo quieres que arranque?», in the installer's language.</summary>
    public string? Question { get; init; }
    public required string Doing { get; init; }
    /// <summary>Where the style is changed later, in the app. It is only said with <see cref="Keep"/>. Null: that it is in Ajustes, in the installer's language.</summary>
    public string? Later { get; init; }
    /// <summary>
    /// What stands in the way of installing this package, or null. It is asked every second on the welcome page and once
    /// more before installing, off the window's thread; the page waits and goes on by itself. With <c>--quiet</c> what
    /// it says is the error, after trying the act that may run <see cref="StageWaitAct.Unattended"/>. A demonstration never asks.
    /// It is given the path of the package; to read it, <see cref="StageSetup.OpenPackage"/>: the file may not be there yet.
    /// </summary>
    public Func<string, StageWait?>? Before { get; init; }
    /// <summary>
    /// What this PC lacks for the app, in words, or null: a processor, a component of Windows. Asked once before the
    /// window opens, so it must be quick; the Setup then only says it. For what the person can solve meanwhile,
    /// <see cref="Before"/>. A demonstration never asks. That Windows 11 is needed is already checked.
    /// </summary>
    public Func<string?>? Check { get; init; }
    /// <summary>
    /// What is left to do after a real install that ended well, or null: removing the installation of another installer
    /// that this one replaces, so that only one version stays. An act that may run <see cref="StageWaitAct.Unattended"/>
    /// is part of installing, also with <c>--quiet</c>: the welcome page has to say it (<see cref="Facts"/>). What could
    /// not be done, or needs permission, is on the last page with its button, and with <c>--quiet</c> on the line of the
    /// result. It runs off the window's thread. A demonstration never asks.
    /// </summary>
    public Func<StageWait?>? After { get; init; }
    /// <summary>
    /// Keeps the chosen style for the app, after a real install that ended well and only then: a demonstration, a
    /// cancelled or a failed install write nothing. Null: the style is only the Setup's, and the last page does not
    /// promise that the app opens with it; <see cref="Question"/> should not either.
    /// </summary>
    public Action<StageStyle>? Keep { get; init; }
    /// <summary>
    /// The name of the look the app opens with after <see cref="Keep"/>, when it is not one of <see cref="Styles"/>: who updates an
    /// app with another look and leaves the choice as it was keeps it. Null, or null for a style: the style's own label.
    /// </summary>
    public Func<StageStyle, string?>? Opens { get; init; }
    /// <summary>
    /// How the whole window leaves while <c>open</c> sounds, painted once per frame (<see cref="StageDeparture"/>); what it
    /// does not paint shows what is behind, and nothing is seen outside <see cref="Outline"/>. The app opens at the same
    /// time, below, and clicks are already its own. If it does not open, the window comes back. Closing without opening,
    /// silence, a style without that effect high contrast and Windows' animations turned off skip it. Null: the window goes at once.
    /// </summary>
    public Action<CanvasDrawingSession, StageDeparture>? Departure { get; init; }
    /// <summary>Offers a shortcut on the desktop, <c>new()</c>. Null: the Setup does not mention it.</summary>
    public StageShortcut? Shortcut { get; init; }

    internal StageLanguage Speaks => Language ?? Voice.Language;
    /// <summary>The same Setup, with its messages in its language.</summary>
    internal StageSpec Spoken() => this with { Voice = Voice with { Language = Speaks } };
}
