using System.IO.Compression;
using System.Xml.Linq;
using Nu9ve.Shell;
using Nu9ve.WinUI.Setup;
using Xunit;

namespace Nu9ve.Setup.Tests;

// windows-app-v1 §9 «Instalador con identidad»: las reglas que repiten los Setups de la suite, sin ventanas ni sistema.
public class SetupArgumentsTests
{
    const string Usage = "Uso: AppSetup.exe";
    static readonly string[] Skins = ["original", "terminal"];

    [Fact]
    public void UnknownWordsAndOptionsWithoutValueAreRefused()
    {
        Assert.Equal("No conozco «--bogus»", SetupArguments.Unknown(["--quiet", "--bogus"]));
        Assert.Equal("--package necesita un valor", SetupArguments.Unknown(["--package"]));
        Assert.Equal("--skin necesita un valor", SetupArguments.Unknown(["--skin", "--quiet"]));
        Assert.Null(SetupArguments.Unknown(["--package", "a.msix", "--quiet", "--skin", "terminal"]));
    }

    [Fact]
    public void ASlashIsReadLikeInOtherInstallers()
    {
        Assert.Equal(["--quiet", "--package", "a.msix"], SetupArguments.Usual(["/QUIET", "/package", "a.msix"]));
        Assert.Equal(["--package", "/quiet", "--demo"], SetupArguments.Usual(["--package", "/quiet", "/demo"]));
        Assert.Equal(["/bogus", "/"], SetupArguments.Usual(["/bogus", "/"]));
    }

    [Fact]
    public void QuietWithAnUnknownWordNeverInstallsThePackageBeside()
    {
        var (_, problem) = SetupArguments.Resolve(["--quiet", "--bogus"], Usage, () => "app-1.0.0.1-x64.msix", _ => true);
        Assert.NotNull(problem);
        Assert.EndsWith(Usage, problem);
    }

    [Fact]
    public void ThePackageBesideIsTakenUnlessDemo()
    {
        var (taken, problem) = SetupArguments.Resolve([], Usage, () => "app-1.0.0.1-x64.msix", _ => true);
        Assert.Null(problem);
        Assert.Equal("app-1.0.0.1-x64.msix", taken.Package);
        Assert.False(taken.Demo);

        var (demo, none) = SetupArguments.Resolve(["--demo"], Usage, () => "app-1.0.0.1-x64.msix", _ => true);
        Assert.Null(none);
        Assert.True(demo.Demo);
        Assert.Null(demo.Package);
    }

    [Fact]
    public void DemoRefusesAPackageAndQuiet()
    {
        Assert.NotNull(SetupArguments.Resolve(["--demo", "--package", "a.msix"], Usage, () => null, _ => true).Problem);
        Assert.NotNull(SetupArguments.Resolve(["--demo", "--quiet"], Usage, () => null, _ => true).Problem);
    }

    [Fact]
    public void QuietWithoutAPackageIsAProblemAndADoubleClickWithoutOneIsADemo()
    {
        Assert.NotNull(SetupArguments.Resolve(["--quiet"], Usage, () => null, _ => true).Problem);
        var (arguments, problem) = SetupArguments.Resolve([], Usage, () => null, _ => true);
        Assert.Null(problem);
        Assert.True(arguments.Demo);
    }

    [Fact]
    public void AnUnknownSkinIsAProblem()
    {
        Assert.NotNull(SetupArguments.Resolve(["--skin", "aero"], Usage, () => null, _ => true, Skins).Problem);
        Assert.Null(SetupArguments.Resolve(["--skin", "terminal"], Usage, () => null, _ => true, Skins).Problem);
    }

    [Fact]
    public void PackageBesideTakesTheNewestInTheFolderOrTheOneAbove()
    {
        var root = Directory.CreateTempSubdirectory("nu9ve-setup-");
        try
        {
            var setup = Directory.CreateDirectory(Path.Combine(root.FullName, "Setup"));
            Assert.Null(SetupArguments.PackageBeside(setup.FullName, "app-*.msix"));
            var older = Path.Combine(root.FullName, "app-1.0.0.1-x64.msix");
            var newer = Path.Combine(root.FullName, "app-1.0.0.2-x64.msix");
            File.WriteAllText(older, "");
            File.WriteAllText(newer, "");
            File.SetLastWriteTimeUtc(older, DateTime.UtcNow.AddMinutes(-5));
            Assert.Equal(newer, SetupArguments.PackageBeside(setup.FullName, "app-*.msix"));
            File.WriteAllText(Path.Combine(root.FullName, "other-9.0.0.0-x64.msix"), "");
            Assert.Equal(newer, SetupArguments.PackageBeside(setup.FullName, "app-*.msix"));
        }
        finally { root.Delete(recursive: true); }
    }
}

public class PackageIdentityTests
{
    const string Manifest = """
        <?xml version="1.0" encoding="utf-8"?>
        <Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10">
          <Identity Name="app.nu9ve.example" Publisher="CN=nu9ve dev (local)" Version="0.32.0.7" ProcessorArchitecture="x64" />
        </Package>
        """;

    [Fact]
    public void ReadsTheIdentityWhateverItsNamespace()
    {
        var identity = PackageIdentity.FromManifest(XDocument.Parse(Manifest), 1048576 * 3 / 2);
        Assert.NotNull(identity);
        Assert.Equal("app.nu9ve.example", identity.Name);
        Assert.Equal("0.32.0.7", identity.Version);
        Assert.Equal("CN=nu9ve dev (local)", identity.Publisher);
        Assert.Equal("x64", identity.Architecture);
        Assert.Equal("1.5 MB", identity.Size);
        Assert.Null(PackageIdentity.FromManifest(XDocument.Parse("<Package/>"), 0));
    }

    [Fact]
    public void ReadsAnMsixAndRefusesWhatIsNotOne()
    {
        var root = Directory.CreateTempSubdirectory("nu9ve-setup-");
        try
        {
            var msix = Path.Combine(root.FullName, "app.msix");
            using (var zip = ZipFile.Open(msix, ZipArchiveMode.Create))
            using (var writer = new StreamWriter(zip.CreateEntry("AppxManifest.xml").Open()))
                writer.Write(Manifest);
            var read = PackageIdentity.Read(msix);
            Assert.Equal("0.32.0.7", read?.Version);
            Assert.Null(PackageIdentity.Refusal(read, msix, "app.nu9ve.example", "Example"));
            Assert.Contains("no Other", PackageIdentity.Refusal(read, msix, "app.nu9ve.other", "Other"));

            var broken = Path.Combine(root.FullName, "broken.msix");
            File.WriteAllText(broken, "not a zip");
            Assert.Null(PackageIdentity.Read(broken));
            Assert.Contains("no parece un MSIX", PackageIdentity.Refusal(null, broken, "app.nu9ve.example", "Example"));
        }
        finally { root.Delete(recursive: true); }
    }

    [Theory]
    [InlineData(PackageUpgrade.Older, 0, true)]
    [InlineData(PackageUpgrade.Older, 1, true)]
    [InlineData(PackageUpgrade.Same, 0, true)]
    // The old one is still there: installing again is what takes it away.
    [InlineData(PackageUpgrade.Same, 1, false)]
    [InlineData(PackageUpgrade.Newer, 0, false)]
    [InlineData(PackageUpgrade.New, 0, false)]
    [InlineData(PackageUpgrade.Unknown, 0, false)]
    public void OffersToOpenWhenThereIsNothingToInstall(PackageUpgrade upgrade, int replaced, bool expected) => Assert.Equal(expected, upgrade.Settled(replaced));

    [Theory]
    [InlineData(null, PackageUpgrade.New)]
    [InlineData("0.32.0.6", PackageUpgrade.Newer)]
    [InlineData("0.32.0.7", PackageUpgrade.Same)]
    [InlineData("0.32.0.8", PackageUpgrade.Older)]
    [InlineData("roto", PackageUpgrade.Unknown)]
    public void ComparesWithTheInstalledVersionBeforeTrying(string? installed, PackageUpgrade expected)
    {
        var identity = new PackageIdentity("app.nu9ve.example", "0.32.0.7", "CN=x", "x64", 0);
        Assert.Equal(expected, identity.Upgrade(installed));
        Assert.StartsWith("0.32.0.7", identity.VersionLine(installed));
    }
}

public class InstallerTextsTests
{
    static readonly InstallerVoice Voice = new("Example", DataFolder: @"%LOCALAPPDATA%\Example");

    [Fact]
    public void KnownFailuresAreExplainedWithTheAppsName()
    {
        Assert.Contains("Example", InstallerTexts.Explain(unchecked((int)InstallerTexts.CertificateUntrusted), null, Voice));
        Assert.Contains(@"vendor\nu9ve-core\scripts\windows\trust-dev-cert.ps1", InstallerTexts.Explain(unchecked((int)InstallerTexts.CertificateUntrusted), null, Voice));
        Assert.Contains("está abierta", InstallerTexts.Explain(unchecked((int)InstallerTexts.PackageInUse), null, Voice));
        Assert.Contains("igual o más nueva", InstallerTexts.Explain(unchecked((int)InstallerTexts.HigherVersionInstalled), null, Voice));
    }

    [Fact]
    public void AnUnknownFailureKeepsWindowsDetailAndItsCode()
    {
        var text = InstallerTexts.Explain(unchecked((int)0x80004005), " algo falló ", Voice);
        Assert.Contains("algo falló", text);
        Assert.Contains("0x80004005", text);
        Assert.Contains("error desconocido", InstallerTexts.Explain(unchecked((int)0x80004005), null, Voice));
    }

    [Fact]
    public void OnlyAnUntrustedCertificateOffersTrust()
    {
        Assert.True(InstallerTexts.Untrusted(unchecked((int)InstallerTexts.CertificateUntrusted)));
        Assert.True(InstallerTexts.Untrusted(unchecked((int)InstallerTexts.CertificateChainUntrusted)));
        Assert.False(InstallerTexts.Untrusted(unchecked((int)InstallerTexts.NotSigned)));
    }

    [Fact]
    public void TheCertificateOfferedIsOnlyTheOneBesideThePackage()
    {
        var root = Directory.CreateTempSubdirectory("nu9ve-setup-");
        try
        {
            var package = Path.Combine(root.FullName, "app.msix");
            Assert.Null(InstallerTexts.CertificateBeside(package, Voice));
            File.WriteAllText(Path.Combine(root.FullName, Voice.CertificateFile), "");
            Assert.Equal(Path.Combine(root.FullName, Voice.CertificateFile), InstallerTexts.CertificateBeside(package, Voice));
        }
        finally { root.Delete(recursive: true); }
    }

    [Fact]
    public void ExitCodesHaveStableWords()
    {
        Assert.Equal("instalado", InstallerTexts.ExitName(InstallerExit.Installed));
        Assert.Equal("falló", InstallerTexts.ExitName(InstallerExit.Failed));
        Assert.Equal("argumentos", InstallerTexts.ExitName(InstallerExit.InvalidArguments));
        Assert.Equal("cancelado", InstallerTexts.ExitName(InstallerExit.Cancelled));
        Assert.Contains(@"%LOCALAPPDATA%\Example", InstallerTexts.Installed(Voice));
    }
}

public class WindowOutlineTests
{
    [Fact]
    public void ASquareIsSimpleAndABowTieIsNot()
    {
        OutlinePoint[] square = [new(0, 0), new(10, 0), new(10, 10), new(0, 10)];
        OutlinePoint[] bowTie = [new(0, 0), new(10, 10), new(10, 0), new(0, 10)];
        Assert.True(WindowOutline.IsSimple(square));
        Assert.False(WindowOutline.IsSimple(bowTie));
        Assert.False(WindowOutline.IsSimple([new(0, 0), new(1, 1)]));
    }

    [Fact]
    public void PixelsScaleAndRound()
    {
        Assert.Equal(new (int, int)[] { (0, 0), (15, 8) }, WindowOutline.Pixels([new(0, 0), new(10, 5)], 1.5));
        Assert.Equal((10.0, 5.0), WindowOutline.Bounds([new(0, 0), new(10, 5)]));
    }

    [Fact]
    public void AWaveEndsAtItsEdgesAndFollowsItsEnvelope()
    {
        var wave = WindowOutline.Wave(0, 100, 50, 10, 2, step: 3);
        Assert.Equal(0.0, wave[0].X);
        Assert.Equal(100.0, wave[^1].X);
        Assert.All(wave, p => Assert.InRange(p.Y, 40 - 1e-9, 60 + 1e-9));
        var flat = WindowOutline.Wave(0, 100, 50, 10, 2, envelope: _ => 0);
        Assert.All(flat, p => Assert.Equal(50.0, p.Y, 9));
        Assert.Empty(WindowOutline.Wave(10, 0, 0, 1, 1));
    }

    [Fact]
    public void AnArcGoesFromOneAngleToTheOther()
    {
        var arc = WindowOutline.Arc(0, 0, 10, 0, 90, segments: 4);
        Assert.Equal(5, arc.Length);
        Assert.Equal(10.0, arc[0].X, 9);
        Assert.Equal(0.0, arc[0].Y, 9);
        Assert.Equal(0.0, arc[^1].X, 9);
        Assert.Equal(10.0, arc[^1].Y, 9);
    }
}
