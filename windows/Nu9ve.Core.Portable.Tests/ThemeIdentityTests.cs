using Nu9ve.Theme;
using Xunit;

namespace Nu9ve.Core.Tests;

// nu9ve-theme-v1 §5 y §7: la identidad es de cada app. Par de ThemeIdentityTests.swift (Nu9veTheme).
public class ThemeIdentityTests
{
    [Fact]
    public void TheThreeCommonsAreTheSameForEveryApp()
    {
        Assert.Equal([ThemeSkin.ClassicMac, ThemeSkin.Win9x, ThemeSkin.Terminal], ThemeSkinInfo.Commons);
        Assert.Equal(ThemeSkinInfo.Commons, ThemeSkinInfo.All.Where(s => s.IsCommon()));
        Assert.False(ThemeSkin.Glass.IsCommon());
        Assert.False(ThemeSkin.Gothic.IsCommon());
    }

    [Fact]
    public void PresetsAndDefaultsBelongToTheApp()
    {
        var lime = new ThemePreset("lime", "#B6E35A");
        Assert.Equal("#B6E35A", lime.Color.ToHex());
        // Another app's defaults: unknown or missing fields fall back to them, not to anyone else's.
        var other = ThemePreferences.For("#1d7a85", ThemeSkin.Gothic);
        Assert.Equal("#1D7A85", other.Base);
        Assert.Equal(other, ThemePreferences.Parse("{\"skin\": \"dither\", \"base\": \"nope\"}", other));
        Assert.Equal(ThemeSkin.Win9x, ThemePreferences.Parse("{\"skin\": \"win9x\"}", other).Skin);
    }

    [Fact]
    public void SystemModeStartsATintedMacintoshOnLightPaper()
    {
        // nu9ve-theme-v1 §5: with «Sistema» and no mode of its own, a tinted Macintosh starts light, as on the Mac
        // (AppearanceRecord.isDark); Windows 9x tinted follows the system; a mode chosen by hand still wins.
        var mac = ThemePreferences.For("#FFBB5C").WithSkin(ThemeSkin.ClassicMac);
        Assert.Equal(ThemeEra.Tinted, mac.Era);
        Assert.False(mac.IsDark(systemDark: true));
        Assert.False(mac.Roles(systemDark: true).Dark);
        Assert.False(mac.FollowsSystem);
        Assert.True((mac with { Mode = ThemeMode.Dark }).IsDark(systemDark: false));
        var win = ThemePreferences.For("#FFBB5C").WithSkin(ThemeSkin.Win9x);
        Assert.True(win.IsDark(systemDark: true));
        Assert.True(win.FollowsSystem);
        // The original era keeps its period mode, whatever was chosen.
        Assert.False((win with { Era = ThemeEra.Original, Mode = ThemeMode.Dark }).IsDark(systemDark: true));
        Assert.True(ThemePreferences.For("#FFBB5C").WithSkin(ThemeSkin.Terminal).IsDark(systemDark: false));
        Assert.True(ThemePreferences.For("#FFBB5C").IsDark(systemDark: true));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void CatalogSurfacesGiveTheSameRoles(bool dark)
    {
        foreach (var skin in ThemeSkinInfo.All)
        {
            var catalog = ThemeRoles.From(skin, dark, ThemeColor.Hex("#7CC6E6"));
            var given = new ThemeRoles(skin, catalog.Dark, catalog.Seed, ThemeSurfaces.For(skin, catalog.Dark, catalog.Seed));
            Assert.Equal(catalog.ByName(), given.ByName());
        }
    }

    [Fact]
    public void AnAppsOwnSkinIsSavedByItsIdAndFallsBackToTheAppsDefault()
    {
        string[] own = ["harbor", "chart"];
        var defaults = ThemePreferences.For("#1D7A85", ThemeSkin.Glass, appSkin: "harbor");
        Assert.Equal("harbor", defaults.SkinId);
        // Its own contrast skin round-trips by id; the catalog skin lends the metrics.
        var chart = defaults.WithAppSkin("chart", ThemeSkin.Glass);
        Assert.Contains("\"skin\": \"chart\"", chart.ToJson());
        Assert.Equal(chart, ThemePreferences.Parse(chart.ToJson(), defaults, own));
        // A common skin clears the app's own.
        var win = defaults.WithSkin(ThemeSkin.Win9x);
        Assert.Null(win.AppSkin);
        Assert.Equal(win, ThemePreferences.Parse(win.ToJson(), defaults, own));
        // An id the app does not declare, or one from another app, is the app's default.
        Assert.Equal(defaults, ThemePreferences.Parse("{\"skin\": \"chart\"}", defaults));
        Assert.Equal(defaults, ThemePreferences.Parse("{\"skin\": \"washi\"}", defaults, own));
    }

    [Fact]
    public void OwnSurfacesChooseTheBackdrop()
    {
        var seed = ThemeColor.Hex("#1D7A85");
        var paper = new ThemeSurfaces(ThemeColor.Hex("#F4EFE4"), ThemeColor.Hex("#FBF8F1"), ThemeColor.White, ThemeColor.Hex("#CFC6B4"), ThemeColor.Hex("#1D1B18"), WindowBackdrop.Solid);
        Assert.Equal(WindowBackdrop.Solid, new ThemeRoles(ThemeSkin.Glass, false, seed, paper).Backdrop);
        Assert.Equal(WindowBackdrop.Mica, new ThemeRoles(ThemeSkin.Glass, false, seed, paper with { Backdrop = null }).Backdrop);
        Assert.All(ThemeSkinInfo.All, s => Assert.Equal(s.Backdrop(), ThemeRoles.From(s, false, seed).Backdrop));
    }

    [Fact]
    public void AnAppsOwnSkinKeepsTheContrastRules()
    {
        // An original outside the catalog (a paper tone): the app gives its surfaces.
        var paper = new ThemeSurfaces(ThemeColor.Hex("#F4EFE4"), ThemeColor.Hex("#FBF8F1"), ThemeColor.White, ThemeColor.Hex("#CFC6B4"), ThemeColor.Hex("#1D1B18"));
        var r = new ThemeRoles(ThemeSkin.Glass, false, ThemeColor.Hex("#B6E35A"), paper);
        foreach (var background in new[] { r.Canvas, r.Surface, r.Raised })
        {
            Assert.True(r.Ink.Contrast(background) >= 7);
            Assert.True(r.Muted.Contrast(background) >= 4.5);
            Assert.True(r.AccentText.Contrast(background) >= 4.5);
            Assert.True(r.Danger.Contrast(background) >= 4.5);
        }
        Assert.True(r.Ink.Contrast(r.AccentSoft) >= 7);
        Assert.Equal(ThemeColor.Hex("#F4EFE4"), r.Canvas);
    }
}
