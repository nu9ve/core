using System.Reflection;
using System.Security.Cryptography;

namespace Nu9ve.Stage;

// windows-app-v1 §9: el Setup de un solo archivo. SetupPayload.targets mete el paquete y compila su huella; aquí se
// comprueba. Puro: lo prueba Nu9ve.Setup.Tests en cualquier sistema.

/// <summary>
/// The package a one-file Setup carries inside. .NET extracts it to a folder where any program of the person can write,
/// so it is checked against the SHA-256 compiled into the Setup and stays open: nobody changes it between the check and
/// the install. The same for the development certificate, which the person may accept as administrator.
/// </summary>
public sealed class SetupPayload(string package, string? packageSha256, string? certificateSha256 = null)
{
    /// <summary>What <c>SetupPayload.targets</c> writes in the Setup's assembly.</summary>
    public const string PackageKey = "Nu9veSetupPackage", PackageHashKey = "Nu9veSetupPackageSha256", CertificateHashKey = "Nu9veSetupCertificateSha256";

    readonly List<FileStream> held = [];

    public string Package { get; } = package;

    /// <summary>The one <paramref name="setup"/> was built with, extracted under <paramref name="folder"/>; null when it carries none.</summary>
    public static SetupPayload? Of(Assembly? setup, string folder)
    {
        var facts = setup?.GetCustomAttributes<AssemblyMetadataAttribute>().ToArray() ?? [];
        string? Fact(string key) => facts.FirstOrDefault(fact => fact.Key == key)?.Value is { Length: > 0 } value ? value : null;
        return Fact(PackageKey) is { } name ? new(Path.Combine(folder, "package", name), Fact(PackageHashKey), Fact(CertificateHashKey)) : null;
    }

    /// <summary>
    /// Why what it carries cannot be used, in words, or null when it is whole; from then on nobody else writes it.
    /// <paramref name="certificateFile"/> is the one the Setup would offer to trust: beside the package there is either
    /// the one it was built with or none.
    /// </summary>
    public string? Hold(string executable, string certificateFile)
    {
        try
        {
            var whole = Matches(Package, packageSha256);
            var certificate = Path.Combine(Path.GetDirectoryName(Package)!, certificateFile);
            if (certificateSha256 is not null) whole &= Matches(certificate, certificateSha256);
            else if (File.Exists(certificate)) whole = false;
            return whole ? null : $"El paquete que trae {executable} no es el que se publicó: está dañado o alguien lo cambió. Consigue el Setup otra vez.";
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            return $"No pude leer el paquete que trae {executable}: {error.Message}";
        }
    }

    bool Matches(string path, string? expected)
    {
        var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
        held.Add(file);
        return Convert.ToHexString(SHA256.HashData(file)).Equals(expected, StringComparison.OrdinalIgnoreCase);
    }
}
