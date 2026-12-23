using System.Numerics;
using System.Text.Json;
using Microsoft.Graphics.Canvas;
using Windows.UI;
using Xunit;
using Xunit.Abstractions;

namespace Nu9ve.Drawing.Tests;

/// <summary>nu9ve-draw-list-v1 against <c>data/draw-list-examples-v1.json</c> and its images.</summary>
public sealed class DrawListCanvasTests(ITestOutputHelper output)
{
    static readonly string Data = Find("data/draw-list-examples-v1.json")[..^".json".Length];
    static readonly JsonElement Examples = JsonDocument.Parse(File.ReadAllText(Data + ".json")).RootElement;

    static string Find(string relative)
    {
        for (var folder = new DirectoryInfo(AppContext.BaseDirectory); folder is not null; folder = folder.Parent)
            if (File.Exists(Path.Combine(folder.FullName, relative))) return Path.GetFullPath(Path.Combine(folder.FullName, relative));
        throw new FileNotFoundException(relative);
    }

    static JsonElement Example(string name) => Examples.GetProperty("valid").EnumerateArray().First(e => e.GetProperty("name").GetString() == name);
    static DrawList ListOf(JsonElement example) => new(example.GetProperty("list").EnumerateArray().Select(v => v.GetSingle()).ToArray());

    /// <summary>Each example with the video card and with WARP, which is what a virtual machine has.</summary>
    public static TheoryData<string, bool> Cases()
    {
        var cases = new TheoryData<string, bool>();
        foreach (var example in Examples.GetProperty("valid").EnumerateArray())
            foreach (var software in new[] { false, true })
                cases.Add(example.GetProperty("name").GetString()!, software);
        return cases;
    }

    [Theory, MemberData(nameof(Cases))]
    public async Task Direct2D_paints_the_reference(string name, bool software)
    {
        var example = Example(name);
        using var device = new CanvasDevice(software);
        using var image = DrawListCanvas.Image(ListOf(example), device, example.GetProperty("width").GetInt32(), example.GetProperty("height").GetInt32());
        await Close(image, name, software ? "WARP" : "GPU");
    }

    async Task Close(CanvasBitmap image, string name, string player)
    {
        using var reference = await CanvasBitmap.LoadAsync(image.Device, Path.Combine(Data, name + ".png"), 96, CanvasAlphaMode.Premultiplied);
        Assert.Equal(reference.SizeInPixels, image.SizeInPixels);
        var (different, ssim) = Compare(reference.GetPixelBytes(), image.GetPixelBytes(), (int)image.SizeInPixels.Width, (int)image.SizeInPixels.Height);
        output.WriteLine($"{player} {name}: different {different:0.00000}, ssim {ssim:0.00000}");
        var tolerance = Example(name).TryGetProperty("tolerance", out var own) ? own : Examples.GetProperty("tolerance");
        Assert.True(different <= tolerance.GetProperty("different").GetDouble() && ssim >= tolerance.GetProperty("ssim").GetDouble(),
            $"{player} {name}: different {different}, ssim {ssim}");
    }

    /// <summary>The two measures of the contract (§8). BGRA, premultiplied.</summary>
    static (double Different, double Ssim) Compare(byte[] a, byte[] b, int width, int height)
    {
        int painted = 0, different = 0;
        double[] p = new double[width * height], q = new double[width * height];
        for (var i = 0; i < a.Length; i += 4)
        {
            int alphaA = a[i + 3], alphaB = b[i + 3];
            if (alphaA > 0 || alphaB > 0)
            {
                painted++;
                // On black, and on white.
                if (Enumerable.Range(i, 3).Any(k => Math.Abs(a[k] - b[k]) > 32 || Math.Abs(a[k] - b[k] - alphaA + alphaB) > 32)) different++;
            }
            p[i / 4] = 0.299 * a[i + 2] + 0.587 * a[i + 1] + 0.114 * a[i] + 255 - alphaA;
            q[i / 4] = 0.299 * b[i + 2] + 0.587 * b[i + 1] + 0.114 * b[i] + 255 - alphaB;
        }
        var total = 0.0;
        var windows = 0;
        for (var top = 0; top <= height - 8; top += 4)
            for (var left = 0; left <= width - 8; left += 4)
            {
                double ma = 0, mb = 0, aa = 0, bb = 0, ab = 0;
                var blank = true;
                for (var y = top; y < top + 8; y++)
                    for (var x = left; x < left + 8; x++)
                    {
                        double u = p[y * width + x], v = q[y * width + x];
                        if (u < 254.999 || v < 254.999) blank = false;
                        (ma, mb, aa, bb, ab) = (ma + u, mb + v, aa + u * u, bb + v * v, ab + u * v);
                    }
                if (blank) continue;
                ma /= 64;
                mb /= 64;
                double va = aa / 64 - ma * ma, vb = bb / 64 - mb * mb, both = ab / 64 - ma * mb;
                total += (2 * ma * mb + 6.5025) * (2 * both + 58.5225) / ((ma * ma + mb * mb + 6.5025) * (va + vb + 58.5225));
                windows++;
            }
        return (painted == 0 ? 0 : (double)different / painted, windows == 0 ? 1 : total / windows);
    }

    [Fact]
    public void The_session_keeps_its_state()
    {
        using var device = new CanvasDevice(true);
        using var target = new CanvasRenderTarget(device, 8, 8, 96);
        using var session = target.CreateDrawingSession();
        var before = Matrix3x2.CreateScale(2, 3);
        session.Transform = before;
        using var player = new DrawListCanvas();
        player.Draw(session, ListOf(Example("state")));
        Assert.Equal(before, session.Transform);
        // Nor does a clip stay.
        session.Transform = Matrix3x2.Identity;
        session.Clear(Color.FromArgb(0, 0, 0, 0));
        session.FillRectangle(0, 0, 8, 8, Color.FromArgb(255, 1, 2, 3));
        session.Flush();
        Assert.All(target.GetPixelColors(), color => Assert.Equal(Color.FromArgb(255, 1, 2, 3), color));
    }

    [Fact]
    public async Task One_device_paints_long_lists_and_many_frames()
    {
        // Each square covers the last one, with its own path and gradient; only the last color stays.
        var values = new List<float>();
        for (var n = 0; n < 4000; n++)
            values.AddRange([6, 0, 0, 1, 0, 1, 0, n, 1, 5, 13, 0, 0, 0, 1, 8, 0, 1, 8, 8, 1, 0, 8, 4, 9, n, n, 0]);
        values.Add(0);
        using var device = new CanvasDevice(true);
        using (var image = DrawListCanvas.Image(new DrawList(values.ToArray()), device, 8, 8))
            Assert.Equal(new byte[] { 3999 & 255, 3999 >> 8, 0, 255 }, image.GetPixelBytes()[..4]);

        // The brushes it keeps from one drawing do not reach another.
        using var player = new DrawListCanvas();
        foreach (var name in new[] { "linear-gradients", "radial-gradients", "state", "linear-gradients", "radial-gradients", "radial-gradients" })
        {
            var example = Example(name);
            using var frame = new CanvasRenderTarget(device, example.GetProperty("width").GetInt32(), example.GetProperty("height").GetInt32(), 96);
            using (var session = frame.CreateDrawingSession())
            {
                session.Clear(Color.FromArgb(0, 0, 0, 0));
                player.Draw(session, ListOf(example));
            }
            await Close(frame, name, "WARP, after others");
        }
    }

    /// <summary>A swap chain has the density of its screen, and the list, pixels.</summary>
    [Theory, InlineData("radial-gradients"), InlineData("strokes"), InlineData("nested-clips")]
    public async Task Another_density_paints_the_same_pixels(string name)
    {
        var example = Example(name);
        var (width, height) = (example.GetProperty("width").GetInt32(), example.GetProperty("height").GetInt32());
        using var device = new CanvasDevice(true);
        using var frame = new CanvasRenderTarget(device, width / 1.5f, height / 1.5f, 144);
        using (var session = frame.CreateDrawingSession())
        {
            session.Clear(Color.FromArgb(0, 0, 0, 0));
            session.Units = CanvasUnits.Pixels;
            using var player = new DrawListCanvas();
            player.Draw(session, ListOf(example));
        }
        await Close(frame, name, "WARP at 144 DPI");
    }
}
