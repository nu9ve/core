using Nu9ve.WinUI.Setup;

namespace Nu9ve.Stage;

/// <summary>
/// Only one version stays (windows-app-v1 §9). For Windows, a package from another signer or with another identity is
/// another app: it would stay beside the new one, with the same name in Inicio. After installing, the Setup removes it as
/// part of installing, before what the app itself has left (<see cref="StageSpec.After"/>).
/// </summary>
public static class StageFormer
{
    /// <param name="find">The packages that are left, asked again every time.</param>
    /// <param name="isOpen">Something of that package is running: it is never ended, it may be working.</param>
    /// <param name="remove">Removes it for this person: null, or why it could not.</param>
    /// <param name="then">What the app has left once none remains.</param>
    public static Func<StageWait?> After(Func<InstalledPackage[]> find, Func<InstalledPackage, bool> isOpen,
        Func<InstalledPackage, string?> remove, Func<StageWait?>? then,
        StageLanguage language = StageLanguage.Es) => () => find() is [var one, ..] ? Left(one, isOpen, remove, language) : then?.Invoke();

    static StageWait Left(InstalledPackage one, Func<InstalledPackage, bool> isOpen, Func<InstalledPackage, string?> remove, StageLanguage say) =>
        new(say.Say("Queda la versión anterior", "The previous version is still here"),
            say.Say($"Es {one.Label} {one.Version}. La quito para que sólo tengas una; tus datos se quedan.", $"It is {one.Label} {one.Version}. I remove it so that you only have one; your data stays."))
        {
            Act = new(say.Say("Quitarla", "Remove it"), say.Say("Quitando la versión anterior", "Removing the previous version"),
                say.Say($"{one.Label} {one.Version}. Tus datos se quedan.", $"{one.Label} {one.Version}. Your data stays."),
                () => isOpen(one) ? say.Say($"{one.Label} {one.Version} está abierta y no la corto. Elige Salir en su ícono, junto al reloj, y vuelve a intentar.",
                    $"{one.Label} {one.Version} is open and I do not cut it off. Choose Quit in its icon, beside the clock, and try again.") : remove(one)) { Unattended = true },
            Unattended = say.Say($"Es {one.Label} {one.Version}: quítala en Configuración, Aplicaciones. Tus datos se quedan.",
                $"It is {one.Label} {one.Version}: remove it in Settings, Apps. Your data stays."),
        };
}
