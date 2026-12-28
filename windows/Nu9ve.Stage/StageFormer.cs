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
        Func<InstalledPackage, string?> remove, Func<StageWait?>? then) => () => find() is [var one, ..] ? Left(one, isOpen, remove) : then?.Invoke();

    static StageWait Left(InstalledPackage one, Func<InstalledPackage, bool> isOpen, Func<InstalledPackage, string?> remove) =>
        new("Queda la versión anterior", $"Es {one.Label} {one.Version}. La quito para que sólo tengas una; tus datos se quedan.")
        {
            Act = new("Quitarla", "Quitando la versión anterior", $"{one.Label} {one.Version}. Tus datos se quedan.",
                () => isOpen(one) ? $"{one.Label} {one.Version} está abierta y no la corto. Elige Salir en su ícono, junto al reloj, y vuelve a intentar." : remove(one)) { Unattended = true },
            Unattended = $"Es {one.Label} {one.Version}: quítala en Configuración, Aplicaciones. Tus datos se quedan.",
        };
}
