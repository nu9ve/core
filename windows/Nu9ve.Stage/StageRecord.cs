namespace Nu9ve.Stage;

/// <summary>
/// The part of a scene that turns like a record and a hand can grab: a ring of the drawing around (<paramref name="X"/>,
/// <paramref name="Y"/>), from <paramref name="Inner"/> to <paramref name="Outer"/>. A scene gives it in
/// <see cref="StageScene.Record"/> and paints from <see cref="StageFrame.Turn"/>.
/// </summary>
/// <param name="Speed">Turns per second of its motor for the selected input.</param>
/// <param name="Full">Turns per second at which a hand hears the music at its own speed: 33⅓ rpm.</param>
public sealed record StageRecord(double X, double Y, double Inner, double Outer, Func<double, double> Speed, double Full = 100 / 180.0)
{
    /// <summary>Use the eased installation fraction directly instead of the scene’s slower drive.</summary>
    public bool FollowsProgress { get; init; }

    internal double Motor(StageFrame frame, bool sound) => sound || frame.Step == StageStep.Installing
        ? Speed(FollowsProgress ? frame.Progress : frame.Drive) : 0;
}

/// <summary>
/// A record on its motor, and the hand on it: a touch stops it or starts it, holding it brakes it and dragging it moves
/// it, with the music at the speed of the hand. It only plays: nothing of an install depends on it. Pure:
/// Nu9ve.Setup.Tests proves it without a window.
/// </summary>
public sealed class StagePlatter
{
    /// <summary>A touch shorter than this, that moved less than <see cref="Still"/> turns, stops or starts the record.</summary>
    const double Touch = 0.3, Still = 0.012;
    /// <summary>How fast the music can go under a hand, forwards and back.</summary>
    const double Fastest = 4;

    double at, moved, travelled, seconds;

    /// <summary>Where the record is, in turns, 0…1.</summary>
    public double Turn { get; private set; }

    /// <summary>Turns per second, back in negative.</summary>
    public double Speed { get; private set; }

    /// <summary>The speed of the music: 1 its own, 0 stopped, back in negative.</summary>
    public double Rate { get; private set; } = 1;

    /// <summary>A hand is on it.</summary>
    public bool Held { get; private set; }

    /// <summary>The person stopped it; a touch, or <see cref="Start"/>, lets it go on.</summary>
    public bool Stopped { get; private set; }

    public void Start() => Stopped = false;

    /// <param name="angle">Where the hand is around the centre, in turns; any whole number of turns is the same place.</param>
    public void Grab(double angle) => (Held, at, moved, travelled, seconds) = (true, angle, 0, 0, 0);

    public void Drag(double angle)
    {
        if (!Held) return;
        // The short way around: a hand does not cross half a turn between two events.
        var step = angle - at;
        step -= Math.Round(step);
        at = angle;
        moved += step;
        travelled += Math.Abs(step);
    }

    /// <summary>The hand leaves. True when it was only a touch, which stops the record or starts it.</summary>
    public bool Release()
    {
        if (!Held) return false;
        Held = false;
        Turn = Wrap(Turn + moved);
        moved = 0;
        if (seconds > Touch || travelled > Still) return false;
        Stopped = !Stopped;
        return true;
    }

    /// <summary>One frame of <paramref name="delta"/> seconds.</summary>
    /// <param name="motor">Turns per second of the motor now, 0 when it is off.</param>
    /// <param name="full">The turns per second at which a hand hears the music at its own speed.</param>
    public void Tick(double delta, double motor, double full)
    {
        if (delta <= 0) return;
        if (Held)
        {
            seconds += delta;
            Speed = StagePace.Ease(Speed, moved / delta, delta, 0.025);
            Rate = Math.Clamp(StagePace.Ease(Rate, moved / delta / full, delta, 0.025), -Fastest, Fastest);
            Turn = Wrap(Turn + moved);
            moved = 0;
            return;
        }
        // The motor takes it back from the speed the hand left it with. Stopping is slower than starting, as with a brake.
        var goal = Stopped ? 0 : motor;
        Speed = StagePace.Ease(Speed, goal, delta, goal == 0 ? 0.35 : 0.25);
        Rate = StagePace.Ease(Rate, Stopped ? 0 : 1, delta, Stopped ? 0.3 : 0.2);
        if (Math.Abs(Rate - 1) < 0.002) Rate = 1;
        if (Math.Abs(Rate) < 0.002) Rate = 0;
        Turn = Wrap(Turn + Speed * delta);
    }

    static double Wrap(double turn) => turn - Math.Floor(turn);
}
