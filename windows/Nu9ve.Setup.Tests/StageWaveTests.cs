using System.Text;
using Nu9ve.Stage;
using Xunit;

namespace Nu9ve.Setup.Tests;

public class StageWaveTests
{
    static byte[] Wave(int rate, short channels, short[] samples, bool junk = true)
    {
        using var stream = new MemoryStream();
        using var write = new BinaryWriter(stream);
        void Chunk(string name, byte[] body) { write.Write(Encoding.ASCII.GetBytes(name)); write.Write(body.Length); write.Write(body); if (body.Length % 2 == 1) write.Write((byte)0); }
        write.Write("RIFF"u8);
        write.Write(0);
        write.Write("WAVE"u8);
        if (junk) Chunk("JUNK", new byte[27]);
        using var format = new MemoryStream();
        using (var f = new BinaryWriter(format)) { f.Write((short)1); f.Write(channels); f.Write(rate); f.Write(rate * channels * 2); f.Write((short)(channels * 2)); f.Write((short)16); f.Write((short)0); }
        Chunk("fmt ", format.ToArray());
        Chunk("data", samples.SelectMany(BitConverter.GetBytes).ToArray());
        return stream.ToArray();
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void Reads_the_samples_whatever_comes_before(bool junk) =>
        Assert.Equal([0.5f, -1f, 0f, 0.25f], StageWave.Samples(Wave(44100, 2, [16384, -32768, 0, 8192], junk), 44100)!);

    [Fact]
    public void Refuses_another_rate_or_shape_instead_of_playing_it_slow()
    {
        Assert.Null(StageWave.Samples(Wave(48000, 2, [1, 2]), 44100));
        Assert.Null(StageWave.Samples(Wave(44100, 1, [1, 2]), 44100));
        Assert.Null(StageWave.Samples([], 44100));
        Assert.Null(StageWave.Samples(new byte[64], 44100));
    }

    [Fact]
    public void Takes_what_there_is_of_a_cut_file() =>
        Assert.Equal(2, StageWave.Samples(Wave(44100, 2, [1, 2, 3, 4]).AsSpan()[..^2], 44100)!.Length);
}
