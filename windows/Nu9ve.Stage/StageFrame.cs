namespace Nu9ve.Stage;

/// <summary>What a scene paints from, in each frame.</summary>
public sealed class StageFrame
{
    /// <summary>Seconds since the scene opened; still when the person turned Windows' animations off.</summary>
    public double Time { get; internal set; }

    /// <summary>Seconds since the previous frame, 0 when still.</summary>
    public double Delta { get; internal set; }

    /// <summary>The install's real fraction, eased between two reports.</summary>
    public double Progress { get; internal set; }

    public StageStep Step { get; internal set; }

    /// <summary>
    /// How awake the scene is, 0…1: near 0 while it waits, up with <see cref="Progress"/>, 1 when it ends. A scene paces
    /// what turns or flies with it, so it opens calm and arrives full.
    /// </summary>
    public double Drive { get; internal set; }

    /// <summary>
    /// Where the scene's <see cref="StageScene.Record"/> is, in turns 0…1: with its motor, or under the person's hand. Its
    /// motor is off while the Setup is silent, except when it installs.
    /// </summary>
    public double Turn { get; internal set; }

    /// <summary>
    /// Where the mouse is over the drawing, in its units, also over what drags the window; null when it is elsewhere or the
    /// person turned Windows' animations off. A scene answers to it as a game: nothing of an install depends on it.
    /// </summary>
    public (double X, double Y)? Pointer { get; internal set; }

    /// <summary>Where the person pressed one of <c>StageScene.Pads</c>, in this frame only.</summary>
    public (double X, double Y)? Press { get; internal set; }

    /// <summary>
    /// The hand that pressed is still down: <see cref="Pointer"/> follows it, also outside the window, until it lets go. A
    /// press shorter than a frame has <see cref="Press"/> and never this.
    /// </summary>
    public bool Held { get; internal set; }

    /// <summary>What the scene wants to sound in answer to a hand: effects of the style's track, by name.</summary>
    internal Action<string, double>? Sounds { get; set; }

    /// <param name="effect">One of the style's track, as <c>tick3</c>; with variants (<c>tick</c>), one at random.</param>
    /// <param name="gain">How loud, 1 as it is.</param>
    public void Sound(string effect, double gain = 1) => Sounds?.Invoke(effect, gain);

    /// <summary>0…1 at a beat of the music, falling after it.</summary>
    public double Beat { get; internal set; }

    /// <summary>The loudness now, 0…1.</summary>
    public double Level { get; internal set; }

    /// <summary>The spectrum in 16 bands of half an octave or more, low to high, 0…1.</summary>
    public double[] Bands { get; } = new double[16];
}

public enum StageStep { Welcome, Installing, Done }
