using Microsoft.Graphics.Canvas;
using Windows.Foundation;

namespace Nu9ve.Stage;

/// <summary>
/// One frame of a window that leaves into its app (<see cref="StageSpec.Departure"/>), in the units of the drawing.
/// </summary>
/// <param name="Window">
/// The whole window as it was, the scene still alive and its page and buttons on it, to be drawn as it wants to go:
/// moved, masked or as the source of an effect. It covers <paramref name="Place"/>.
/// </param>
/// <param name="Place">The drawing, <see cref="StageSpec.Width"/> × <see cref="StageSpec.Height"/> from 0, 0.</param>
/// <param name="Frame">What the scene painted from; its music is already leaving.</param>
/// <param name="Seconds">What has sounded of the effect <c>open</c>, from its first sample that is heard.</param>
/// <param name="Duration">All of it, without the silence around it.</param>
public sealed record StageDeparture(ICanvasImage Window, Rect Place, StageStyle Style, StageFrame Frame, double Seconds, double Duration)
{
    /// <summary>The same clock in 0…1.</summary>
    public double Part => StagePace.Part(Seconds, Duration);
}
