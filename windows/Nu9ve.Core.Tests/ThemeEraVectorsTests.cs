using System.Text.Json.Nodes;
using Nu9ve.Theme;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>
/// nu9ve-theme-v1 §4 «Época»: data/theme-era-vectors-v1.json holds the tinted Macintosh and Windows 9x for every base
/// and mode, written by Nu9veTheme (Swift, NU9VE_WRITE_THEME_VECTORS=1 swift test). The original era stays in
/// theme-vectors-v1.json, which ThemeVectorsTests checks unchanged.
/// </summary>
public class ThemeEraVectorsTests
{
    static string VectorsPath()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "data", "theme-era-vectors-v1.json"))) dir = dir.Parent;
        Assert.NotNull(dir);
        return Path.Combine(dir!.FullName, "data", "theme-era-vectors-v1.json");
    }

    [Fact]
    public void TintedEraMatchesTheSwiftVectors()
    {
        var cases = JsonNode.Parse(File.ReadAllText(VectorsPath()))!["cases"]!.AsArray();
        Assert.Equal(44, cases.Count);
        foreach (var item in cases)
        {
            var skin = ThemeSkinInfo.FromId(item!["skin"]!.GetValue<string>());
            Assert.NotNull(skin);
            var era = ThemeEraInfo.FromId(item["era"]!.GetValue<string>());
            Assert.Equal(ThemeEra.Tinted, era);
            var dark = item["dark"]!.GetValue<bool>();
            var hex = item["base"]!.GetValue<string>();
            var roles = ThemeRoles.From(skin!.Value, dark, ThemeColor.Hex(hex), ThemeEra.Tinted);
            var label = $"{skin} dark={dark} base={hex}";
            Assert.True(roles.Dark == item["resolvedDark"]!.GetValue<bool>(), label);
            foreach (var (name, color) in roles.ByName())
                Assert.True(color.ToHex() == item["roles"]![name]!.GetValue<string>(), $"{label} role={name}: {color.ToHex()}");
        }
    }

    [Fact]
    public void OnlyThePeriodSkinsHaveAnEra()
    {
        foreach (var skin in ThemeSkinInfo.All)
        {
            var original = ThemeRoles.From(skin, false, ThemeColor.Hex("#D66154"));
            var tinted = ThemeRoles.From(skin, false, ThemeColor.Hex("#D66154"), ThemeEra.Tinted);
            if (skin.HasEra()) Assert.NotEqual(original.Canvas, tinted.Canvas);
            else Assert.Equal(original, tinted);
        }
    }

    [Fact]
    public void TheOriginalEraKeepsTheChromeOfBefore()
    {
        var mac = ThemeRoles.From(ThemeSkin.ClassicMac, false, ThemeColor.Hex("#2F78D6"));
        Assert.Equal(ThemeColor.White, SurfaceChrome.For(mac, SurfaceKind.PillSelected).Foreground);
        var win = ThemeRoles.From(ThemeSkin.Win9x, false, ThemeColor.Hex("#2F78D6"));
        Assert.Equal(ThemeColor.White, SurfaceChrome.For(win, SurfaceKind.Well).Fill);
        Assert.Equal(ThemeColor.White, SurfaceChrome.For(win, SurfaceKind.Panel).Edges[0].TopLeft);
    }

    /// <summary>Macintosh with your color starts light, the opposite of Terminal; the same as Swift's defaultDark(era:).</summary>
    [Fact]
    public void DefaultDarkMatchesSwift()
    {
        Assert.False(ThemeSkin.ClassicMac.DefaultDark(ThemeEra.Tinted));
        Assert.False(ThemeSkin.ClassicMac.DefaultDark(ThemeEra.Original));
        Assert.Null(ThemeSkin.Win9x.DefaultDark(ThemeEra.Tinted));
        Assert.True(ThemeSkin.Terminal.DefaultDark(ThemeEra.Tinted));
        Assert.Null(ThemeSkin.Glass.DefaultDark(ThemeEra.Tinted));
    }
}
