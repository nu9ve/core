using Nu9ve.Stage;
using Nu9ve.WinUI.Setup;
using Xunit;

namespace Nu9ve.Setup.Tests;

public class StageShortcutTests
{
    [Fact]
    public void Is_offered_only_when_the_app_asks_and_only_the_first_time()
    {
        var asked = new StageShortcut();
        Assert.True(StageShortcut.Offers(asked, PackageUpgrade.New, replaced: 0));
        Assert.False(StageShortcut.Offers(null, PackageUpgrade.New, replaced: 0));
        // An update, also over another signer's or another name's: it keeps what the person did with the shortcut.
        Assert.False(StageShortcut.Offers(asked, PackageUpgrade.New, replaced: 1));
        foreach (var had in new[] { PackageUpgrade.Newer, PackageUpgrade.Same, PackageUpgrade.Older, PackageUpgrade.Unknown })
            Assert.False(StageShortcut.Offers(asked, had, replaced: 0));
    }

    [Theory]
    [InlineData("Mi app", "Mi app.lnk")]
    [InlineData("Sonido: ¿uno/dos?", "Sonido ¿uno dos.lnk")]
    [InlineData("App 2.0.", "App 2.0.lnk")]
    [InlineData("  a \t b ", "a b.lnk")]
    [InlineData("???", "App.lnk")]
    public void Its_name_is_one_windows_allows(string name, string file) => Assert.Equal(file, StageShortcut.FileName(name));
}
