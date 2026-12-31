using System.Globalization;
using Nu9ve.Shell;
using Nu9ve.Stage;

namespace Nu9ve.WinUI.Setup;

// windows-app-v1 §9: errores en palabras que la persona puede usar. Una sola tabla para todos los Setups de la suite
// (antes divergían); el nombre de la app, el certificado y los scripts entran como parámetros. Puro: lo prueba
// Nu9ve.Setup.Tests en cualquier sistema.

/// <summary>
/// How a Setup names its app in its messages: <paramref name="AppName"/> as the person reads it, the certificate file a
/// release carries beside its package, and the scripts that package and trust it (as the app's repository names them).
/// </summary>
public sealed record InstallerVoice(
    string AppName,
    string CertificateFile = "nu9ve-dev.cer",
    string PackageScript = @"scripts\windows\package-msix.ps1",
    string TrustScript = @"vendor\nu9ve-core\scripts\windows\trust-dev-cert.ps1",
    string DataFolder = "")
{
    /// <summary>The language of its messages. A Setup with a <c>StageSpec</c> says it there.</summary>
    public StageLanguage Language { get; init; }
}

/// <summary>The words of a Setup: what failed, in a sentence the person can act on.</summary>
public static class InstallerTexts
{
    // HRESULTs of the deployment API, by name, so the table reads as what happened.
    public const uint CertificateUntrusted = 0x800B0109, CertificateChainUntrusted = 0x800B010A, NotSigned = 0x800B0100;
    public const uint InvalidPackage = 0x80073CF0, HigherVersionInstalled = 0x80073CFB, PackageInUse = 0x80073D02;
    public const uint DependencyMissing = 0x80073CF3, DeploymentFailed = 0x80073CF9, AccessDenied = 0x80070005;

    /// <summary>The package is signed by a certificate this Windows does not trust yet: the one case a Setup offers to fix.</summary>
    public static bool Untrusted(int hresult) => unchecked((uint)hresult) is CertificateUntrusted or CertificateChainUntrusted;

    /// <summary>What <paramref name="hresult"/> means for the person, with Windows' own <paramref name="detail"/> when the table has no entry.</summary>
    public static string Explain(int hresult, string? detail, InstallerVoice voice) => unchecked((uint)hresult) switch
    {
        CertificateUntrusted or CertificateChainUntrusted =>
            voice.Language.Say($"Windows no confía todavía en el certificado de desarrollo de {voice.AppName}. Se agrega una sola vez, como administrador (es lo mismo que {voice.TrustScript}), y después se vuelve a instalar.",
                $"Windows does not trust the development certificate of {voice.AppName} yet. It is added only once, as administrator (the same as {voice.TrustScript}), and then you install again."),
        NotSigned => voice.Language.Say($"El paquete no está firmado. Vuelve a empaquetarlo con {voice.PackageScript} -Sign.",
            $"The package is not signed. Package it again with {voice.PackageScript} -Sign."),
        InvalidPackage => voice.Language.Say("Windows no pudo abrir el paquete: el archivo no es un MSIX completo o está dañado.",
            "Windows could not open the package: the file is not a whole MSIX or it is damaged."),
        HigherVersionInstalled => voice.Language.Say($"Ya está instalada una versión igual o más nueva de {voice.AppName}. Empaqueta otra vez: la revisión sube sola.",
            $"The same version of {voice.AppName}, or a newer one, is already installed. Package it again: the revision goes up by itself."),
        PackageInUse => voice.Language.Say($"La app {voice.AppName} está abierta. Ciérrala y vuelve a intentar; el instalador no la cierra por ti.",
            $"{voice.AppName} is open. Close it and try again; the installer does not close it for you."),
        DependencyMissing => voice.Language.Say("Falta una dependencia del paquete o entra en conflicto con lo instalado.",
            "A dependency of the package is missing or conflicts with what is installed."),
        DeploymentFailed => voice.Language.Say("Windows no pudo completar la instalación. El detalle está en el Visor de eventos → AppXDeployment-Server.",
            "Windows could not complete the installation. The detail is in Event Viewer → AppXDeployment-Server."),
        AccessDenied => voice.Language.Say("Windows negó el acceso al instalar. Si una directiva del equipo bloquea las apps de prueba, la decide quien administra el equipo.",
            "Windows denied access while installing. If a policy of this PC blocks test apps, whoever manages it decides."),
        _ => $"{voice.Language.Say("No se pudo instalar", "It could not be installed")}: {(string.IsNullOrWhiteSpace(detail) ? voice.Language.Say("error desconocido", "unknown error") : detail.Trim())} (0x{hresult:X8}).",
    };

    /// <summary>The message of a finished install: where the app opens, how it uninstalls and that the data stays.</summary>
    public static string Installed(InstallerVoice voice) =>
        voice.Language.Say($"La app {voice.AppName} quedó instalada. Se abre desde Inicio y se desinstala desde Configuración → Aplicaciones",
            $"{voice.AppName} is installed. Open it from Start and uninstall it from Settings → Apps")
        + (voice.DataFolder.Length > 0 ? voice.Language.Say($"; tus datos en {voice.DataFolder} se conservan.", $"; your data in {voice.DataFolder} stays.") : ".");

    public const string Cancelled = "Instalación cancelada. No quedó nada a medias: Windows revierte el paquete.";

    /// <summary><see cref="Cancelled"/> in the language of <paramref name="voice"/>.</summary>
    public static string CancelledIn(InstallerVoice voice) =>
        voice.Language.Say(Cancelled, "Installation cancelled. Nothing was left halfway: Windows rolls the package back.");

    /// <summary>
    /// The certificate a release carries beside its package (<see cref="InstallerVoice.CertificateFile"/>), or null. Only
    /// that file is ever offered for trust: never one the person did not ship with the package.
    /// </summary>
    public static string? CertificateBeside(string package, InstallerVoice voice)
    {
        var folder = Path.GetDirectoryName(Path.GetFullPath(package));
        var certificate = folder is null ? null : Path.Combine(folder, voice.CertificateFile);
        return certificate is not null && File.Exists(certificate) ? certificate : null;
    }

    /// <summary>Exit code in words, for <c>--quiet</c> output and the log of a script.</summary>
    public static string ExitName(int code, StageLanguage language = StageLanguage.Es) => code switch
    {
        InstallerExit.Installed => language.Say("instalado", "installed"),
        InstallerExit.Failed => language.Say("falló", "failed"),
        InstallerExit.InvalidArguments => language.Say("argumentos", "arguments"),
        InstallerExit.Cancelled => language.Say("cancelado", "cancelled"),
        _ => code.ToString(CultureInfo.InvariantCulture),
    };
}
