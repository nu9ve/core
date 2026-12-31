using Nu9ve.Format;
using Nu9ve.Theme;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>The same numbers as LevelMeterTests.swift.</summary>
public class LevelMeterTests
{
    [Fact]
    public void Meter_fills_read_against_the_track_with_a_custom_seed()
    {
        foreach (var skin in Enum.GetValues<ThemeSkin>())
        foreach (var dark in new[] { false, true })
        foreach (var seed in new[] { "#FFFFFF", "#060403", "#FFABCD", "#206FEF", "#00FF70" })
        {
            var roles = ThemeRoles.From(skin, dark, ThemeColor.Hex(seed));
            var colors = LevelMeterColors.For(roles);
            foreach (var zone in new[] { colors.Normal, colors.Warm, colors.Hot })
                Assert.True(zone.Contrast(colors.Track) >= 2.98, $"{skin} {seed} {dark}");
            if (skin == ThemeSkin.Terminal)
                Assert.True(colors.Track.Contrast(roles.Canvas) < roles.Line.Contrast(roles.Canvas));
        }
    }

    [Fact]
    public void TheScalePlacesALevel()
    {
        var scale = new LevelScale();
        Assert.Equal(0, scale.Position(-60));
        Assert.Equal(0.5, scale.Position(-30));
        Assert.Equal(1, scale.Position(0));
        Assert.Equal(1, scale.Position(12));
        Assert.Equal(0, scale.Position(double.NegativeInfinity));
        Assert.Equal(0, scale.Position(double.NaN));
        Assert.Equal(1, new LevelScale(floor: 0, ceiling: -10).Ceiling);
    }

    [Fact]
    public void ZonesStartOverTheirLimit()
    {
        var scale = new LevelScale(warm: -12, hot: -3);
        Assert.Equal(LevelZone.Normal, scale.Zone(-12));
        Assert.Equal(LevelZone.Warm, scale.Zone(-11.9));
        Assert.Equal(LevelZone.Warm, scale.Zone(-3));
        Assert.Equal(LevelZone.Hot, scale.Zone(-2.9));
    }

    [Fact]
    public void ALinearPeakInDecibels()
    {
        Assert.Equal(0, LevelScale.Decibels(1));
        Assert.Equal(-6.0206, LevelScale.Decibels(0.5), 3);
        Assert.Equal(double.NegativeInfinity, LevelScale.Decibels(0));
        Assert.Equal(double.NegativeInfinity, LevelScale.Decibels(-1));
    }

    [Fact]
    public void ThePeakRisesAtOnceAndLasts()
    {
        var hold = new LevelHold();
        static TimeSpan At(double seconds) => TimeSpan.FromSeconds(1000) + TimeSpan.FromMilliseconds(seconds * 1000);
        Assert.True(hold.Feed(-20, At(0)));
        Assert.False(hold.Feed(-30, At(1)));
        Assert.Equal(-20, hold.Peak);
        hold.Feed(-10, At(1.2));
        Assert.Equal(-10, hold.Peak);
        hold.Feed(-30, At(2.6));
        Assert.Equal(-10, hold.Peak);
        hold.Feed(-30, At(2.7));
        Assert.Equal(-30, hold.Peak);
        Assert.False(hold.Feed(double.NaN, At(9)));
        Assert.Equal(-30, hold.Peak);
        hold.Clear();
        Assert.Equal(double.NegativeInfinity, hold.Peak);
        Assert.True(hold.Feed(-50, At(9)));
    }

    [Theory]
    [InlineData(null, "Inactivo", "Inactive")]
    [InlineData(-80.0, "En silencio", "Silent")]
    [InlineData(double.NaN, "En silencio", "Silent")]
    [InlineData(-12.4, "-12 dBFS", "-12 dBFS")]
    [InlineData(-12.5, "-13 dBFS", "-13 dBFS")]
    [InlineData(double.PositiveInfinity, "0 dBFS", "0 dBFS")]
    public void TheScreenReaderSaysTheLevel(double? level, string spanish, string english)
    {
        Assert.Equal(spanish, LevelScale.Default.Spoken(level));
        Assert.Equal(english, LevelScale.Default.Spoken(level, english: true));
    }

    [Fact]
    public void TheBarEndsAtTheLevelAndChangesColorAtItsZones()
    {
        var scale = LevelScale.Default;
        Assert.Equal(new(0, 100), LevelMeterLook.Lit(scale, -30, 200).Normal);
        Assert.Equal(0, LevelMeterLook.Lit(scale, -30, 200).Warm.Length);
        Assert.Equal(default, LevelMeterLook.Lit(scale, null, 200));
        Assert.Equal(0, LevelMeterLook.Lit(scale, -60, 200).Normal.Length);
        var (normal, warm, hot) = LevelMeterLook.Lit(scale, 0, 200);
        Assert.Equal(180, normal.To, 6);
        Assert.Equal(180, warm.From, 6);
        Assert.Equal(200 * 59 / 60.0, warm.To, 6);
        Assert.Equal(warm.To, hot.From, 6);
        Assert.Equal(200, hot.To, 6);
    }

    [Fact]
    public void APeakIsMarkedPastTheBarAndNeverAtTheFloor()
    {
        var scale = LevelScale.Default;
        Assert.Equal(new LevelSpan(148.5, 150), LevelMeterLook.Mark(scale, -15, 200));
        Assert.Equal(new LevelSpan(0, 1.5), LevelMeterLook.Mark(scale, -59.99, 200));
        Assert.Null(LevelMeterLook.Mark(scale, -60, 200));
        Assert.Null(LevelMeterLook.Mark(scale, double.NegativeInfinity, 200));
        Assert.Null(LevelMeterLook.Mark(scale, null, 200));
        Assert.Null(LevelMeterLook.Zero(scale, 200));
        Assert.Equal(new LevelSpan(99.5, 100), LevelMeterLook.Zero(new(floor: -10, ceiling: 10), 200));
    }

    [Fact]
    public void EverySkinCutsItsOwnBlocks()
    {
        Assert.Empty(LevelMeterLook.For(ThemeSkin.Glass, 6).Gaps(200));
        Assert.Empty(LevelMeterLook.For(ThemeSkin.Gothic, 6).Gaps(200));
        Assert.Equal([new(4, 5), new(9, 10)], LevelMeterLook.For(ThemeSkin.ClassicMac, 6).Gaps(12));
        Assert.Equal([new(6, 8), new(14, 15)], LevelMeterLook.For(ThemeSkin.Win9x, 6).Gaps(15));
        Assert.Equal([new(4, 6)], LevelMeterLook.For(ThemeSkin.Terminal, 6).Gaps(10));
        Assert.Equal(3, LevelMeterLook.For(ThemeSkin.Glass, 6).Radius);
        Assert.True(LevelMeterLook.For(ThemeSkin.Gothic, 4).Radius <= 2);
    }
}
