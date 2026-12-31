using Nu9ve.WinUI.Setup;

namespace Nu9ve.Stage;

/// <summary>
/// The shortcut on the desktop that a Setup offers on its first page, when its app asks for it (<see cref="StageSpec.Shortcut"/>):
/// the person ticks it, it is off until then. It opens the app as Inicio does, with the icon of its package. Never with
/// <c>--quiet</c>, where nobody ticked anything.
/// </summary>
public sealed record StageShortcut
{
    /// <summary>What it is called; null: <see cref="InstallerVoice.AppName"/>.</summary>
    public string? Name { get; init; }

    /// <summary>
    /// Only the first time: an update keeps the shortcut there is and does not bring back one that was deleted. What it
    /// replaces, from another signer or with another name, is an update for the person.
    /// </summary>
    public static bool Offers(StageShortcut? asked, PackageUpgrade upgrade, int replaced) => asked is not null && upgrade == PackageUpgrade.New && replaced == 0;

    /// <summary>The name of its file: what Windows does not allow in one becomes a space.</summary>
    public static string FileName(string name)
    {
        var clean = new string([.. name.Select(c => c < ' ' || "<>:\"/\\|?*".Contains(c) ? ' ' : c)]);
        clean = string.Join(' ', clean.Split(' ', StringSplitOptions.RemoveEmptyEntries)).TrimEnd('.', ' ');
        return (clean is "" ? "App" : clean) + ".lnk";
    }
}
