using System.Globalization;
using Nu9ve.Shell;
using Nu9ve.Stage;
using Nu9ve.WinUI.Setup;
using Xunit;

namespace Nu9ve.Setup.Tests;

public class StageLanguageTests
{
    static readonly InstallerVoice Spanish = new("Mi app", DataFolder: "Documentos"), English = Spanish with { Language = StageLanguage.En };
    static readonly PackageIdentity Package = new("app.test", "1.2.0.0", "CN=test", "x64", 1610612736);
    static readonly int[] Codes = [.. new[]
    {
        InstallerTexts.CertificateUntrusted, InstallerTexts.CertificateChainUntrusted, InstallerTexts.NotSigned, InstallerTexts.InvalidPackage, InstallerTexts.HigherVersionInstalled,
        InstallerTexts.PackageInUse, InstallerTexts.DependencyMissing, InstallerTexts.DeploymentFailed, InstallerTexts.AccessDenied, 0x80004005,
    }.Select(code => unchecked((int)code))];

    [Theory]
    [InlineData("en-US", StageLanguage.En)]
    [InlineData("en-GB", StageLanguage.En)]
    [InlineData("es-MX", StageLanguage.Es)]
    [InlineData("fr-FR", StageLanguage.Es)]
    public void It_is_spanish_unless_the_person_reads_english(string shown, StageLanguage language) => Assert.Equal(language, StageLanguages.Of(CultureInfo.GetCultureInfo(shown)));

    [Fact]
    public void Without_asking_everything_stays_in_spanish()
    {
        Assert.Equal(StageLanguage.Es, new InstallerVoice("Mi app").Language);
        Assert.Equal("falló", InstallerTexts.ExitName(InstallerExit.Failed));
        Assert.StartsWith("Uso: ", SetupArguments.Usage("AppSetup.exe", "app.msix", ["a"]));
        Assert.Equal(InstallerTexts.Cancelled, InstallerTexts.CancelledIn(Spanish));
        Assert.StartsWith("Es Mi app 1.0", StageFormer.After(() => [new("app.old", "CN=test", "1.0", "Mi app", "f", "")], _ => false, _ => null, null)()!.Text);
    }

    [Fact]
    public void Every_message_changes_with_the_language()
    {
        string[] Words(InstallerVoice voice)
        {
            var language = voice.Language;
            var old = StageFormer.After(() => [new("app.old", "CN=test", "1.0", "Mi app", "f", "")], _ => true, _ => null, null, language)()!;
            return
            [
                .. Codes.Select(code => InstallerTexts.Explain(code, null, voice)),
                InstallerTexts.Installed(voice), InstallerTexts.CancelledIn(voice),
                .. Enumerable.Range(0, 4).Select(code => InstallerTexts.ExitName(code, language)),
                PackageIdentity.Refusal(null, "a.msix", "app.test", "Mi app", language)!, PackageIdentity.Refusal(Package, "a.msix", "app.other", "Mi app", language)!,
                .. new[] { "1.0.0.0", "1.2.0.0", "2.0.0.0", "?" }.Select(there => Package.VersionLine(there, language)),
                SetupArguments.Usage("AppSetup.exe", "app.msix", ["a"], language),
                .. new string[][] { ["--bogus"], ["--package"], ["--demo", "--package", "a.msix"], ["--demo", "--quiet"], ["--skin", "z"], ["--quiet"], ["--package", "a.zip"], ["--package", "a.msix"] }
                    .Select(args => SetupArguments.Resolve(args, "", () => null, _ => false, ["a"], language).Problem!),
                old.Title, old.Text, old.Unattended!, old.Act!.Label, old.Act.Title, old.Act.Text, old.Act.Run()!,
                new SetupPayload("missing.exe", "a.msix", null, Path.Combine(Path.GetTempPath(), Guid.NewGuid().ToString("N")), language: language).Prepare()!,
            ];
        }
        var (spanish, english) = (Words(Spanish), Words(English));
        Assert.All(spanish.Zip(english), pair => Assert.NotEqual(pair.First, pair.Second));
        Assert.All(english, text => Assert.DoesNotMatch("[áéíóúñ«¿]| el | la | que ", text));
    }

    [Fact]
    public void Numbers_go_in_its_language()
    {
        Assert.Equal("1536.0 MB", Package.SizeIn(StageLanguage.En));
        Assert.Equal(Package.Size, Package.SizeIn(StageLanguage.Es));
        Assert.Equal("en-US", StageLanguage.En.Culture().Name);
        Assert.Equal("es-MX", StageLanguage.Es.Culture().Name);
    }
}
