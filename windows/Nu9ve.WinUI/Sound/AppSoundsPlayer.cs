using Nu9ve.Sound;

namespace Nu9ve.WinUI.Sound;

/// <summary>
/// What makes an app's <see cref="AppSounds"/> be heard on Windows: the pack of files beside the app, played by
/// <see cref="NuSoundPlayer"/>, and the theme, followed so that a new skin sounds in its own voice. The app keeps it while
/// it runs and disposes it when it closes.
/// </summary>
public sealed class AppSoundsPlayer : IDisposable
{
    readonly AppSounds sounds;
    readonly NuSoundPlayer player;

    AppSoundsPlayer(AppSounds sounds, string folder)
    {
        (this.sounds, player) = (sounds, new NuSoundPlayer(NuSoundPlayer.Folder(folder)));
        sounds.Attach(player);
        ThemeService.Current.Changed += OnTheme;
    }

    /// <summary>
    /// From the window's thread, after the theme. Null, and the app works the same and stays quiet, in QA and in a build
    /// without its pack: then nothing says either that the sounds are on.
    /// </summary>
    /// <param name="folder">The pack, laid out as <see cref="SoundRecipe.PackPath"/>; null: <see cref="Folder"/>.</param>
    public static AppSoundsPlayer? Attach(AppSounds sounds, string? folder = null) =>
        Storage.IsQa || sounds.IsAttached || !HasPack(folder) ? null : new(sounds, folder ?? Folder);

    /// <summary>Where a build leaves the pack: <c>Assets\sounds</c>, beside the app.</summary>
    public static string Folder { get; } = Path.Combine(AppContext.BaseDirectory, "Assets", "sounds");

    /// <summary>There is something to play: for Ajustes, which says why the app is quiet.</summary>
    public static bool HasPack(string? folder = null)
    {
        folder ??= Folder;
        try { return Directory.Exists(folder) && Directory.EnumerateFiles(folder, "*.wav", SearchOption.AllDirectories).Any(); }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { return false; }
    }

    /// <summary>The skin and the voice of <see cref="ThemeService"/>, for <see cref="SoundSource.Look"/>. An app with a skin or a voice of its own gives its own.</summary>
    public static SoundLook Look()
    {
        var theme = ThemeService.Current;
        return new(theme.Preferences.SkinId, SoundVoices.ForSkin(theme.Roles.Skin, theme.Roles.Dark));
    }

    /// <summary>Why the last sound did not play, for the app's log.</summary>
    public string? LastProblem => player.LastProblem;

    void OnTheme(bool _) => sounds.Reread();

    public void Dispose()
    {
        ThemeService.Current.Changed -= OnTheme;
        sounds.Detach();
        player.Dispose();
    }
}
