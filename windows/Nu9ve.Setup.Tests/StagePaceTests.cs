using Nu9ve.Stage;
using Xunit;

namespace Nu9ve.Setup.Tests;

public class StagePaceTests
{
    [Fact]
    public void Waits_calm_climbs_with_the_install_and_ends_full()
    {
        Assert.Equal(StagePace.Idle, StagePace.Drive(StageStep.Welcome, 1));
        Assert.Equal(StagePace.Idle, StagePace.Drive(StageStep.Installing, 0), 6);
        Assert.True(StagePace.Idle <= 0.1);
        var before = 0.0;
        for (var p = 0.0; p <= 1; p += 0.05)
        {
            var drive = StagePace.Drive(StageStep.Installing, p);
            Assert.InRange(drive, before, 0.7);
            before = drive;
        }
        Assert.Equal(1, StagePace.Drive(StageStep.Done, 1));
    }

    [Fact]
    public void Eases_the_same_at_any_frame_rate()
    {
        double fast = 0, slow = 0;
        for (var i = 0; i < 120; i++) fast = StagePace.Ease(fast, 1, 1 / 120.0, 0.4);
        for (var i = 0; i < 20; i++) slow = StagePace.Ease(slow, 1, 1 / 20.0, 0.4);
        Assert.Equal(fast, slow, 9);
        Assert.Equal(3, StagePace.Ease(0, 3, 0.1, 0));
        Assert.Equal(0, StagePace.Ease(0, 3, -1, 0.4));
    }

    [Theory]
    [InlineData(999, 999)]
    [InlineData(1000, 400)]
    [InlineData(1599, 999)]
    [InlineData(1600, 400)]
    public void Loops_without_skipping_a_sample(long position, long expected) => Assert.Equal(expected, StagePace.Wrap(position, 1000, 600));

    [Fact]
    public void Finds_a_tone_where_it_is()
    {
        var signal = new float[1024];
        for (var i = 0; i < signal.Length; i++) signal[i] = (float)(0.5 * Math.Sin(2 * Math.PI * 64 * i / 1024));
        var magnitude = new float[512];
        StagePace.Spectrum(signal, magnitude);
        Assert.Equal(64, Array.IndexOf(magnitude, magnitude.Max()));
        Assert.Equal(0.5, magnitude[64], 2);
        var bands = new double[16];
        StagePace.Bands(magnitude, bands);
        Assert.Equal(12, Array.IndexOf(bands, bands.Max()));
        Assert.All(bands, band => Assert.InRange(band, 0, 1));
        StagePace.Bands(new float[512], bands);
        Assert.All(bands, band => Assert.Equal(0, band));
    }
}
