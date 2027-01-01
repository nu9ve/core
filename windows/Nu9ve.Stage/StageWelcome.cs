using Nu9ve.WinUI.Setup;
using Nu9ve.Shell;

namespace Nu9ve.Stage;

/// <summary>The payload is compared with the installed version, never the other way round.</summary>
internal readonly record struct StageWelcome(PackageUpgrade Upgrade, StageLanguage Language, int Replaced = 0)
{
    public bool Opens => Upgrade.Settled(Replaced);
    public string Verb => Opens ? Language.Say("Abrir", "Open") :
        Upgrade == PackageUpgrade.Newer ? Language.Say("Actualizar", "Update") : Language.Say("Instalar", "Install");

    public string Button => Upgrade == PackageUpgrade.Older
        ? Language.Say("Abrir la que tengo", "Open the one I have") : Verb;

    // Keep the copy in sync with the actual operation, including after a live language switch.
    internal string ProgressTitle(string name, bool demo) => demo
        ? Language.Say($"Demostración de {name}", $"{name} demo")
        : Upgrade == PackageUpgrade.Newer
            ? Language.Say($"Actualizando {name}", $"Updating {name}")
            : Language.Say($"Instalando {name}", $"Installing {name}");

    internal string VersionText(PackageIdentity? package, string? installed, InstalledPackage[] former)
    {
        if (package is null) return Language.Say("La demostración no instala nada.", "The demo installs nothing.");
        var version = package.Version;
        var description = Upgrade switch
        {
            PackageUpgrade.Newer => Language.Say($"De {installed} a {version}.", $"From {installed} to {version}."),
            PackageUpgrade.Same => Language.Say($"{version} ya está instalada.", $"{version} is already installed."),
            PackageUpgrade.Older => Language.Say($"Tienes la {installed}. Este paquete incluye la {version}.",
                $"You have {installed}. This package contains {version}."),
            _ => $"{version} · {package.SizeIn(Language)}",
        };
        if (former.Length == 0 || Opens) return description;
        var copies = string.Join(Language.Say(" y ", " and "), former.Select(p => $"{p.Label} {p.Version}"));
        return description + Language.Say($" El instalador quitará {copies}.", $" Setup will remove {copies}.");
    }

    internal static bool Accepts(StageLanguage requested, StageLanguage offered, string identity, string translatedIdentity,
        IEnumerable<string> styles, IEnumerable<string> translatedStyles) =>
        requested == offered && identity == translatedIdentity && styles.SequenceEqual(translatedStyles);

    // Re-render our words from the result, even when the person switched languages during deployment.
    // Keep any diagnostics or extra notices from the system and app intact.
    internal string Message(InstallerVoice voice, int code, string original, bool demo)
    {
        if (code == InstallerExit.Failed) return original;
        if (demo) return code == InstallerExit.Installed
            ? Language.Say("No se instaló nada. Abrir sólo muestra la salida.", "Nothing was installed. Open only previews the exit.")
            : Language.Say("Demostración cancelada. No se escribió nada.", "Demonstration cancelled. Nothing was written.");
        if (code == InstallerExit.Cancelled) return InstallerTexts.CancelledIn(voice);
        var other = InstallerTexts.Installed(voice with { Language = Language == StageLanguage.En ? StageLanguage.Es : StageLanguage.En });
        return original.StartsWith(other, StringComparison.Ordinal) ? InstallerTexts.Installed(voice) + original[other.Length..] : original;
    }

    // Older styles supplied themed phrases here. Keep the choice of a named button, never obscure the action.
    public string Open(string appName, string? label)
    {
        var verb = Language.Say("Abrir", "Open");
        return string.IsNullOrWhiteSpace(label) || label == "Abrir" || label == "Open" ? verb : $"{verb} {appName}";
    }
}
