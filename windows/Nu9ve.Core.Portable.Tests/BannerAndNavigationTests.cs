using Nu9ve.Theme;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>
/// The banner (nu9ve-theme-v1 §8 «Avisos») and the navigation's capsule (§8 «Superficie de la navegación»), drawn by
/// <see cref="SurfaceChrome"/>: the message reads on every banner and the active tab is ink on accentSoft.
/// </summary>
public class BannerAndNavigationTests
{
    [Theory, MemberData(nameof(ThemeRolesTests.SkinsAndModes), MemberType = typeof(ThemeRolesTests))]
    public void TheMessageReadsOnEveryBanner(ThemeSkin skin, bool dark)
    {
        foreach (var (h, s, v) in ThemeRolesTests.Seeds())
        {
            var r = new ThemeRoles(skin, dark, h, s, v);
            foreach (var role in Enum.GetValues<BannerRole>())
            {
                var spec = SurfaceChrome.Banner(r, role);
                var fill = r.Canvas.Mixed(spec.Fill, spec.FillOpacity);
                Assert.Equal(r.Ink, spec.Foreground);
                Assert.True(spec.Foreground.Contrast(fill) >= 4.5, $"{skin} dark={dark} seed={r.Seed} {role}: {spec.Foreground} on {fill}");
            }
        }
    }

    [Fact]
    public void EachSkinDrawsItsCapsule()
    {
        var seed = ThemeColor.Hex("#2F78D6");
        var mac = ThemeRoles.From(ThemeSkin.ClassicMac, false, seed);
        Assert.Equal(2, SurfaceChrome.For(mac, SurfaceKind.Navigation).HardShadow);
        Assert.Equal(4, SurfaceChrome.For(mac, SurfaceKind.Navigation).Radius);
        Assert.Equal(2, SurfaceChrome.Banner(mac, BannerRole.Info).HardShadow);
        var win = ThemeRoles.From(ThemeSkin.Win9x, false, seed);
        Assert.All(SurfaceChrome.For(win, SurfaceKind.Navigation).Edges, e => Assert.False(e.Uniform));
        Assert.Equal(0, SurfaceChrome.For(win, SurfaceKind.Navigation).HardShadow);
        foreach (var skin in ThemeSkinInfo.All)
        {
            var r = ThemeRoles.From(skin, false, seed);
            var active = SurfaceChrome.For(r, SurfaceKind.NavigationItemSelected);
            Assert.Equal(r.AccentSoft, active.Fill);
            Assert.True(active.Strong);
            Assert.Equal(skin.PillRadius(), active.Radius);
            Assert.Equal(0, SurfaceChrome.For(r, SurfaceKind.NavigationItem).FillOpacity);
        }
        var glass = ThemeRoles.From(ThemeSkin.Glass, false, seed);
        Assert.Equal(glass.InfoSoft, SurfaceChrome.Banner(glass, BannerRole.Info).Fill);
        Assert.Equal("Hecho", BannerRole.Success.SpokenName());
        Assert.Equal(("warning", "warningSoft"), BannerRole.Warning.RoleNames());
    }
}
