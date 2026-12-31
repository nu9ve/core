using System.Diagnostics;
using Microsoft.Graphics.Canvas;
using Microsoft.Graphics.Canvas.UI.Xaml;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;
using Windows.Foundation;
using Windows.Graphics.DirectX;
using Windows.Storage.Streams;
using Windows.UI;

namespace Nu9ve.Stage;

/// <summary>
/// Paints a <see cref="StageScene"/> on a transparent swap chain, once per frame of the screen while it is seen; four
/// times a second and without movement when the person turned Windows' animations off.
/// </summary>
public sealed partial class StageView : IDisposable
{
    readonly Stopwatch clock = Stopwatch.StartNew();
    readonly StageSound sound;
    readonly double width, height;
    CanvasSwapChain? chain;
    // Each frame is painted here and handed over whole: with the swap chain alone, one frame in a thousand was seen half painted.
    CanvasRenderTarget? canvas;
    // Only while it leaves: the window in the units of the drawing, and the picture of its page and buttons.
    CanvasRenderTarget? whole;
    CanvasBitmap? controls;
    Action<CanvasDrawingSession, StageDeparture>? gesture;
    StageStyle? style;
    StageScene? scene;
    double scale, last, drawn, flash, progress, idle;
    bool running;

    public StageView(double width, double height, StageSound sound)
    {
        (this.width, this.height, this.sound) = (width, height, sound);
        Panel.IsHitTestVisible = false;
    }

    public CanvasSwapChainPanel Panel { get; } = new();

    public StageFrame Frame { get; } = new();

    /// <summary>The install's fraction as Windows reports it; the drawing goes there smoothly.</summary>
    public double Progress { get; set; }

    public bool Moves { get; set; } = true;

    /// <summary>The scene's record under the hand (<see cref="StageScene.Record"/>).</summary>
    public StagePlatter Platter { get; } = new();

    public StageRecord? Record => scene?.Record;

    /// <summary>What a hand can press of the scene (<see cref="StageScene.Pads"/>).</summary>
    public Rect[] Pads => scene?.Pads ?? [];

    /// <summary>Where the mouse is over the drawing, asked once per frame.</summary>
    public Func<(double X, double Y)?>? Pointer { get; set; }

    /// <summary>Where the hand that pressed is while it is down; null when there is none.</summary>
    public Func<(double X, double Y)?>? Hand { get; set; }

    (double X, double Y)? pressed;

    /// <summary>A hand pressed there: the next frame has it.</summary>
    public void Press(double x, double y) => pressed = (x, y);

    /// <summary>Frames painted since it started: for a test that the drawing lives.</summary>
    public long Painted { get; private set; }

    /// <summary>What the last frame took to paint, in milliseconds.</summary>
    public double Cost { get; private set; }

    /// <summary>A burst of light over the drawing that fades: the blow of a change.</summary>
    public void Flash(double amount) => flash = Moves ? amount : 0;

    /// <summary>The burst of the scene (<see cref="StageScene.Burst"/>) when the install ends.</summary>
    public void Burst() => Flash(scene?.Burst ?? 0);

    /// <summary>One unit of the drawing is <paramref name="unit"/> DIPs, and a DIP is <paramref name="dip"/> pixels.</summary>
    public void Resize(double unit, double dip)
    {
        Panel.Width = width * unit;
        Panel.Height = height * unit;
        scale = unit * dip;
        var dpi = (float)(96 * dip);
        chain?.Dispose();
        chain = new CanvasSwapChain(CanvasDevice.GetSharedDevice(), (float)(width * unit), (float)(height * unit), dpi, DirectXPixelFormat.B8G8R8A8UIntNormalized, 3, CanvasAlphaMode.Premultiplied);
        canvas?.Dispose();
        canvas = new CanvasRenderTarget(chain.Device, (float)(width * unit), (float)(height * unit), dpi);
        Panel.SwapChain = chain;
        drawn = 0;
    }

    public void Show(StageScene next)
    {
        scene = next;
        sound.Insert = next.Insert;
        drawn = 0;
    }

    /// <summary>The window is leaving (<see cref="StageSpec.Departure"/>).</summary>
    public bool Departing => gesture is not null;

    /// <summary>
    /// From now on each frame is the whole window as <paramref name="how"/> paints it, by the clock of <see cref="StageSound.Entrance"/>.
    /// </summary>
    /// <param name="page">The controls over the drawing, which the window hides: premultiplied BGRA of <paramref name="across"/> × <paramref name="down"/> pixels.</param>
    public void Depart(Action<CanvasDrawingSession, StageDeparture> how, StageStyle style, IBuffer page, int across, int down)
    {
        Stay();
        var device = CanvasDevice.GetSharedDevice();
        controls = CanvasBitmap.CreateFromBytes(device, page, across, down, DirectXPixelFormat.B8G8R8A8UIntNormalized);
        whole = new CanvasRenderTarget(device, (float)width, (float)height, (float)(96 * scale));
        (this.style, gesture) = (style, how);
    }

    /// <summary>The window does not leave after all.</summary>
    public void Stay()
    {
        gesture = null;
        whole?.Dispose();
        controls?.Dispose();
        (whole, controls) = (null, null);
    }

    public void Run(bool on)
    {
        if (on == running) return;
        running = on;
        if (on) { last = clock.Elapsed.TotalSeconds; CompositionTarget.Rendering += OnFrame; }
        else CompositionTarget.Rendering -= OnFrame;
    }

    void OnFrame(object? sender, object args)
    {
        var now = clock.Elapsed.TotalSeconds;
        if (now - drawn < (Moves ? 0.0125 : 0.25)) return;
        Paint(now);
    }

    /// <summary>One frame now, on its own clock.</summary>
    internal void Paint() => Paint(clock.Elapsed.TotalSeconds);

    /// <summary>One frame now: also what a capture without a screen asks for.</summary>
    public void Paint(double now)
    {
        if (chain is null || canvas is null || scene is null) return;
        drawn = now;
        var delta = Math.Clamp(now - last, 0, 0.1);
        last = now;
        Frame.Delta = Moves ? delta : 0;
        Frame.Time = Moves ? now : 2;
        progress = Moves && Progress > progress ? StagePace.Ease(progress, Progress, delta, 0.18) : Progress;
        Frame.Progress = progress;
        Frame.Drive = StagePace.Ease(Frame.Drive, StagePace.Drive(Frame.Step, progress), Moves ? delta : 10, Frame.Step == StageStep.Done ? 0.35 : 1.2);
        if (scene.Record is { } record)
        {
            // In silence nothing plays, so nothing turns; an install turns it because it advances.
            Platter.Tick(Frame.Delta, sound.On || Frame.Step == StageStep.Installing ? record.Speed(Frame.Drive) : 0, record.Full);
            Frame.Turn = Platter.Turn;
            sound.Pace = Platter.Rate;
        }
        else sound.Pace = 1;
        var hand = Moves ? Hand?.Invoke() : null;
        (Frame.Pointer, Frame.Press, Frame.Held) = Moves ? (hand ?? Pointer?.Invoke(), pressed, hand is not null) : default;
        pressed = null;
        Frame.Beat *= Math.Exp(-delta * 7);
        if (!Moves || !sound.Read(Frame, delta))
        {
            idle += Frame.Delta;
            for (var i = 0; i < Frame.Bands.Length; i++) Frame.Bands[i] = StagePace.Ease(Frame.Bands[i], 0.1 + 0.05 * Math.Sin(idle * 1.4 + i), Moves ? delta : 10, 0.3);
            Frame.Level = 0.1;
        }
        flash = StagePace.Ease(flash, 0, delta, 0.13);
        var watch = Stopwatch.GetTimestamp();
        try
        {
            var unit = System.Numerics.Matrix3x2.CreateScale((float)(Panel.Width / width));
            using (var session = (whole ?? canvas).CreateDrawingSession())
            {
                session.Clear(Color.FromArgb(0, 0, 0, 0));
                // The whole window is already in the units of the drawing.
                if (whole is null) session.Transform = unit;
                scene.Draw(session, Frame);
                if (flash > 0.01)
                {
                    using var light = new Microsoft.Graphics.Canvas.Effects.ColorSourceEffect { Color = Color.FromArgb(255, 255, 255, 255) };
                    var all = new Rect(0, 0, width, height);
                    session.DrawImage(light, all, all, (float)Math.Min(1, flash), CanvasImageInterpolation.NearestNeighbor, CanvasComposite.SourceAtop);
                }
                if (controls is not null) session.DrawImage(controls, new Rect(0, 0, width, height));
            }
            if (gesture is not null && whole is not null)
                using (var session = canvas.CreateDrawingSession())
                {
                    session.Clear(Color.FromArgb(0, 0, 0, 0));
                    session.Transform = unit;
                    // Once the entrance ended there is no window left, though the app may still be opening.
                    if (sound.Entrance is { } at) gesture(session, new(whole, new Rect(0, 0, width, height), style!, Frame, at.Seconds, at.Duration));
                }
            using (var session = chain.CreateDrawingSession(Color.FromArgb(0, 0, 0, 0)))
                session.DrawImage(canvas, 0, 0, canvas.Bounds, 1, CanvasImageInterpolation.NearestNeighbor, CanvasComposite.Copy);
            chain.Present();
            Painted++;
        }
        catch (Exception error) when (CanvasDevice.GetSharedDevice().IsDeviceLost(error.HResult))
        {
            CanvasDevice.GetSharedDevice().RaiseDeviceLost();
            // Its pictures went with the device: the window just goes.
            Stay();
            Lost?.Invoke();
        }
        Cost = Stopwatch.GetElapsedTime(watch).TotalMilliseconds;
    }

    /// <summary>The graphics device went away (a driver update): the window loads the art again.</summary>
    public event Action? Lost;

    public void Dispose()
    {
        Run(false);
        Stay();
        Panel.RemoveFromVisualTree();
        chain?.Dispose();
        canvas?.Dispose();
    }
}
