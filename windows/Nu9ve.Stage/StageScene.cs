using Microsoft.Graphics.Canvas;
using Windows.Foundation;
using Windows.UI;

namespace Nu9ve.Stage;

/// <summary>One stereo sample of the music on its way out, to be changed in place (<see cref="StageScene.Insert"/>).</summary>
public delegate void StageInsert(ref float left, ref float right);

/// <summary>
/// The drawing of a Setup in one of its styles, <see cref="StageSpec.Width"/> × <see cref="StageSpec.Height"/> units with
/// y down. What it does not paint is not window. From the window's thread.
/// </summary>
public abstract class StageScene : IDisposable
{
    /// <summary>Loads the art for a screen where one unit is <paramref name="scale"/> pixels; again when that changes.</summary>
    public abstract Task LoadAsync(CanvasDevice device, double scale);

    public abstract void Draw(CanvasDrawingSession session, StageFrame frame);

    /// <summary>
    /// How much light bursts over the whole drawing when the install ends, 0…1. 0 for a scene that draws its own burst and
    /// leaves what is behind the page as it was.
    /// </summary>
    public virtual double Burst => 0.5;

    /// <summary>What a hand can grab of this drawing, when it has a record; null: nothing.</summary>
    public virtual StageRecord? Record => null;

    /// <summary>
    /// The parts of this drawing that a hand can press, in its units: <see cref="StageFrame.Press"/> says where. They may not
    /// be in <see cref="StageSpec.Drag"/>, which keeps the clicks. An ornament: what matters is a control of the page.
    /// </summary>
    public virtual Rect[] Pads => [];

    /// <summary>
    /// What this drawing does to its music, when a hand can touch it: it gets every sample of the music, left and right,
    /// before the effects and the volume. Null: nothing. It is called from the sound's own thread, 44,100 times a second:
    /// it may not wait, allocate or touch the window.
    /// </summary>
    public virtual StageInsert? Insert => null;

    public abstract void Dispose();

    protected static Color Rgb(uint color, double alpha = 1) =>
        Color.FromArgb((byte)(255 * Math.Clamp(alpha, 0, 1)), (byte)(color >> 16), (byte)(color >> 8), (byte)color);

    protected static void Paint(CanvasDrawingSession session, StageLayer layer, double opacity = 1, CanvasComposite composite = CanvasComposite.SourceOver) =>
        session.DrawImage(layer.Image, layer.Place, layer.Image.Bounds, (float)opacity, CanvasImageInterpolation.Linear, composite);
}
