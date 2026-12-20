using Nu9ve.Shell;
using Nu9ve.Theme;
using Xunit;

namespace Nu9ve.Core.Tests;

// nu9ve-theme-v1 §4: el formato guardado común, campo por campo, con los valores por omisión de la app.
public class ThemePreferencesTests
{
    static readonly ThemePreferences Defaults = ThemePreferences.For("#2F78D6");

    [Fact]
    public void UnknownFieldsFallBackOneByOne()
    {
        var parsed = ThemePreferences.Parse("""{"version":1,"skin":"dither","base":"#D52B1E","mode":"sepia","contrast":"high","texture":"plasma","typography":"mono"}""", Defaults);
        Assert.Equal(ThemeSkin.Glass, parsed.Skin);            // retired skin → the app's default
        Assert.Equal("#D52B1E", parsed.Base);                  // kept
        Assert.Equal(ThemeMode.System, parsed.Mode);           // unknown → default
        Assert.Equal(ThemeContrast.High, parsed.Contrast);     // kept
        Assert.Equal("auto", parsed.Texture);
        Assert.Equal("mono", parsed.Typography);
    }

    [Fact]
    public void BrokenJsonIsTheDefaultAndRoundTripIsExact()
    {
        Assert.Equal(Defaults, ThemePreferences.Parse("{not json", Defaults));
        Assert.Equal(Defaults, ThemePreferences.Parse(null, Defaults));
        var choice = Defaults with { Skin = ThemeSkin.Win9x, Base = "#7CC6E6", Mode = ThemeMode.Dark, InterfaceSounds = true };
        Assert.Equal(choice, ThemePreferences.Parse(choice.ToJson(), Defaults));
        Assert.Contains("\"skin\": \"win9x\"", choice.ToJson());
    }

    [Fact]
    public void TheIconIsSavedAndAnUnknownOneIsBender()
    {
        // nu9ve-icon-v1 §5
        Assert.Equal(AppIconStyle.Bender, Defaults.Icon);
        var original = Defaults with { Icon = AppIconStyle.Original };
        Assert.Contains("\"icon\": \"original\"", original.ToJson());
        Assert.Equal(original, ThemePreferences.Parse(original.ToJson(), Defaults));
        Assert.Equal(AppIconStyle.Bender, ThemePreferences.Parse("""{"version":1,"icon":"retro"}""", Defaults).Icon);
        Assert.Equal(AppIconStyle.Bender, ThemePreferences.Parse("""{"version":1}""", Defaults).Icon);
        Assert.Equal(Path.Combine("icons", "original", "app.ico"), AppIconStyle.Original.IcoPath("icons"));
        Assert.Equal("Bender", AppIconStyle.Bender.Title());
    }

    [Fact]
    public void TheEraIsSavedAndATintedEraFollowsTheMode()
    {
        // Without a saved era the period skins take the person's color (§5); Original is chosen.
        Assert.Equal(ThemeEra.Tinted, Defaults.Era);
        Assert.Equal(ThemeEra.Tinted, ThemePreferences.Parse("""{"version":1}""", Defaults).Era);
        var tinted = Defaults with { Skin = ThemeSkin.ClassicMac, Era = ThemeEra.Tinted };
        Assert.Contains("\"era\": \"tinted\"", tinted.ToJson());
        Assert.Equal(tinted, ThemePreferences.Parse(tinted.ToJson(), Defaults));
        Assert.Equal(ThemeEra.Tinted, ThemePreferences.Parse("""{"version":1,"era":"sepia"}""", Defaults).Era);
        var original = Defaults with { Skin = ThemeSkin.ClassicMac, Era = ThemeEra.Original };
        Assert.Equal(original, ThemePreferences.Parse(original.ToJson(), Defaults));
        Assert.False(original.Roles(systemDark: true).Dark);
        // A tinted Macintosh follows the person's mode, but «Sistema» starts it on light paper (§5, DefaultDark).
        Assert.False(tinted.Roles(systemDark: true).Dark);
        Assert.True((tinted with { Mode = ThemeMode.Dark }).Roles(systemDark: false).Dark);
    }

    [Fact]
    public void SystemModeFollowsTheSystemUnlessTheSkinFixesIt()
    {
        Assert.True(Defaults.Roles(systemDark: true).Dark);
        Assert.False(Defaults.Roles(systemDark: false).Dark);
        // Original Windows 9x is a light skin; with the person's color (the default, §5) it follows their mode.
        Assert.False((Defaults with { Skin = ThemeSkin.Win9x, Era = ThemeEra.Original }).Roles(systemDark: true).Dark);
        Assert.True((Defaults with { Skin = ThemeSkin.Win9x }).Roles(systemDark: true).Dark);
    }
}

// nu9ve-interaction-v1 §1 y windows-app-v1 §4: las reglas que todo catálogo de atajos debe pasar.
public class ShortcutRulesTests
{
    static Shortcut S(string id, KeyChord? keys, ShortcutScope scope) => new(id, id, id, "g", keys, scope, "", "");

    [Fact]
    public void LabelsUseWindowsNames()
    {
        Assert.Equal("Ctrl+Shift+N", new KeyChord(Modifiers.Ctrl | Modifiers.Shift, "N").Label);
        Assert.Equal("Ctrl+,", new KeyChord(Modifiers.Ctrl, "Comma").Label);
        Assert.Equal("Ctrl+/", new KeyChord(Modifiers.Ctrl, "Slash").Label);
    }

    [Fact]
    public void SameChordConflictsInTheSameScopeOrWithAGlobal()
    {
        var ctrl1 = new KeyChord(Modifiers.Ctrl, "1");
        Assert.Single(ShortcutRules.Conflicts([S("a", ctrl1, ShortcutScope.View), S("b", ctrl1, ShortcutScope.View)]));
        Assert.Single(ShortcutRules.Conflicts([S("a", ctrl1, ShortcutScope.Global), S("b", ctrl1, ShortcutScope.Panel)]));
        Assert.Empty(ShortcutRules.Conflicts([S("a", ctrl1, ShortcutScope.View), S("b", ctrl1, ShortcutScope.Panel)]));
        Assert.Empty(ShortcutRules.Conflicts([S("a", null, ShortcutScope.Global), S("b", null, ShortcutScope.Global)]));
    }

    [Fact]
    public void TheSystemKeepsItsKeys()
    {
        Assert.Contains(new KeyChord(Modifiers.Alt, "F4"), ShortcutRules.Reserved);
        Assert.Contains(new KeyChord(Modifiers.Shift, "F10"), ShortcutRules.Reserved);
    }
}

// windows-app-v1 §2: canaleta y marco recordado.
public class LayoutTests
{
    [Fact]
    public void GutterFollowsTheWindowsSettingsPattern()
    {
        Assert.Equal(16, Layout.Gutter(440));
        Assert.Equal(24, Layout.Gutter(780));
        Assert.Equal(32, Layout.Gutter(1180));
    }

    [Fact]
    public void RememberedFrameStaysOnAnAvailableMonitor()
    {
        var work = (0, 0, 1280, 720);
        Assert.Equal((100, 0, 1180, 720), Layout.Fit((100, 20, 1180, 900), work));
        Assert.Equal((840, 0, 440, 700), Layout.Fit((3000, -50, 440, 700), work));
    }

    [Fact]
    public void TreemapIsProportionalAndInside()
    {
        var bounds = new Treemap.Rect(0, 0, 400, 200);
        double[] values = [50, 30, 15, 5, 0];
        var rects = Treemap.Layout(values, bounds);
        var area = bounds.Width * bounds.Height;
        for (var i = 0; i < 4; i++)
        {
            Assert.Equal(values[i] / 100 * area, rects[i].Width * rects[i].Height, 3);
            Assert.True(rects[i].X >= 0 && rects[i].Y >= 0 && rects[i].X + rects[i].Width <= 400.001 && rects[i].Y + rects[i].Height <= 200.001);
        }
        Assert.Equal(default, rects[4]);
    }
}
