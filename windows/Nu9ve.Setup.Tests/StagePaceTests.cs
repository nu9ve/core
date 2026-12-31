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
    public void An_install_lasts_eight_beats_and_never_goes_ahead_of_windows()
    {
        var least = StagePace.Least(moves: true, beat: 0.6);
        Assert.Equal(4.8, least, 9);
        Assert.Equal(4, StagePace.Least(moves: true, beat: null));
        Assert.Equal(0.5, StagePace.Shown(real: 1, elapsed: 2.4, least), 9);
        Assert.Equal(0.1, StagePace.Shown(real: 0.1, elapsed: 60, least));
        Assert.Equal(1, StagePace.Shown(real: 1, elapsed: 4.8, least));
        // Without animations it is only the real one.
        Assert.Equal(0, StagePace.Least(moves: false, beat: 0.6));
        Assert.Equal(1, StagePace.Shown(real: 1, elapsed: 0, least: 0));
        Assert.Equal(0.3, StagePace.Shown(real: 0.3, elapsed: 0, least: 0));
    }

    [Fact]
    public void The_way_out_goes_by_the_samples_of_its_sound()
    {
        // Stereo: two samples for each instant.
        Assert.Equal((0, 2), StagePace.Clock(at: 0, length: 176_400, rate: 44_100));
        Assert.Equal((0.5, 2), StagePace.Clock(at: 44_100, length: 176_400, rate: 44_100));
        Assert.Equal((2, 2), StagePace.Clock(at: 200_000, length: 176_400, rate: 44_100));
        Assert.Equal(0.25, StagePace.Part(0.5, 2));
        Assert.Equal(1, StagePace.Part(3, 2));
        Assert.Equal(0, StagePace.Part(-1, 2));
        Assert.Equal(1, StagePace.Part(0, 0));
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

    [Theory]
    [InlineData(999, 999)]
    [InlineData(1000, 400)]
    [InlineData(-1, 599)]
    [InlineData(-600, 0)]
    [InlineData(-601, 599)]
    public void Going_back_stays_inside_the_music(long position, long expected) => Assert.Equal(expected, StagePace.Around(position, 1000, 600));

    [Fact]
    public void Between_two_samples_there_is_a_smooth_way()
    {
        Assert.Equal(2, StagePace.Between([1, 2, 3, 4], 0));
        Assert.Equal(3, StagePace.Between([1, 2, 3, 4], 1), 5);
        Assert.Equal(2.25f, StagePace.Between([1, 2, 3, 4], 0.25), 5);
        // A tone at half speed keeps its shape.
        for (var i = 1; i < 60; i++)
        {
            float At(double x) => (float)Math.Sin(x * 0.2);
            Assert.Equal(At(i + 0.5), StagePace.Between([At(i - 1), At(i), At(i + 1), At(i + 2)], 0.5), 0.0005f);
        }
    }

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
