using Nu9ve.Theme;
using Xunit;

namespace Nu9ve.Core.Tests;

// nu9ve-icon-v1 §6: la marca de la barra se reduce sin romper sus líneas y toma la tinta del tema.
public sealed class MarkRasterTests
{
    static byte AlphaAt(byte[] pixels, int width, int x, int y) => pixels[(y * width + x) * 4 + 3];

    [Fact]
    public void AtItsOwnSizeItIsTheSameSilhouette()
    {
        byte[] alpha = [0, 255, 128, 64];
        var pixels = new MarkRaster(alpha, 2, 2).Render(2, 2, 255, 255, 255);
        Assert.Equal(alpha, Enumerable.Range(0, 4).Select(i => pixels[i * 4 + 3]));
    }

    [Theory]
    [InlineData(20)]
    [InlineData(14)]
    [InlineData(25)]
    [InlineData(60)]
    public void AThinLineSurvivesEveryReduction(int target)
    {
        // A line one pixel wide in a 60 px mark: skipping pixels would lose it or keep it whole, by luck.
        for (var line = 0; line < 60; line++)
        {
            var alpha = new byte[60 * 60];
            for (var y = 0; y < 60; y++) alpha[y * 60 + line] = 255;
            var pixels = new MarkRaster(alpha, 60, 60).Render(target, target, 0, 0, 0);
            var ink = Enumerable.Range(0, target).Sum(x => AlphaAt(pixels, target, x, target / 2));
            Assert.InRange(ink, 255.0 * target / 60 - 1, 255.0 * target / 60 + 1);
        }
    }

    [Fact]
    public void AFullSilhouetteStaysFullToItsEdges()
    {
        var pixels = new MarkRaster([.. Enumerable.Repeat((byte)255, 52 * 60)], 52, 60).Render(12, 14, 10, 20, 30);
        for (var i = 0; i < 12 * 14; i++) Assert.Equal([30, 20, 10, 255], pixels[(i * 4)..(i * 4 + 4)]);
    }

    [Fact]
    public void TheInkIsPremultipliedAndCarriesItsOpacity()
    {
        var mark = new MarkRaster([128], 1, 1);
        Assert.Equal([0, 50, 128, 128], mark.Render(1, 1, 255, 100, 0));
        Assert.Equal([0, 25, 64, 64], mark.Render(1, 1, 255, 100, 0, opacity: 128));
    }

    [Fact]
    public void ReadsTheAlphaChannelAndRefusesAWrongSize()
    {
        var mark = MarkRaster.FromPixels([1, 2, 3, 40, 5, 6, 7, 80], 2, 1);
        Assert.Equal([40, 80], mark.Alpha);
        Assert.Equal(2, mark.Aspect);
        Assert.Throws<ArgumentException>(() => MarkRaster.FromPixels([1, 2, 3], 1, 1));
        Assert.Throws<ArgumentOutOfRangeException>(() => mark.Render(0, 1, 0, 0, 0));
    }
}
