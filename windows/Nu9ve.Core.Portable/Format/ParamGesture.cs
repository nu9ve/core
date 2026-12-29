namespace Nu9ve.Format;

// nu9ve-controls-v1 §3.2 · par de Nu9veControls ParamGesture.swift y WheelTurn (nu9ve/core), con las mismas pruebas.
/// <summary>
/// One handling for every control of a number, without interface: the control tells it what the person did. A gesture (a
/// drag, a run of keys or of the wheel, a value typed) opens once and closes once, so the app makes one undo entry of it.
/// <see cref="Editing"/> says true before the first change of a gesture and false after the last; one that changes
/// nothing says neither.
/// </summary>
public sealed class ParamGesture
{
    ParamDrag? drag;
    double last;

    public ParamGesture(ParamSpec spec) => (Spec, Value) = (spec, spec.DefaultValue);

    public ParamSpec Spec { get; }

    /// <summary>What the control shows. Setting it from outside raises nothing: <see cref="Moved"/> is only the person's.</summary>
    public double Value { get; private set; }

    /// <summary>The person changed the value.</summary>
    public event Action<double>? Moved;

    /// <summary>A gesture that changes something begins (true) or ended (false).</summary>
    public event Action<bool>? Editing;

    /// <summary>A gesture that already changed something is under way.</summary>
    public bool IsOpen { get; private set; }

    /// <summary>The value from the app. Ignored while a gesture is under way: the person's hand wins.</summary>
    public bool Show(double value)
    {
        var next = Spec.Clamped(value);
        if (IsOpen || next.Equals(Value)) return false;
        Value = next;
        return true;
    }

    /// <summary>
    /// The pointer has the thumb at <paramref name="position"/> of the travel (0…1), as a system slider says it. The first
    /// time takes the value there; after it, only what moved counts, so <paramref name="fine"/> covers a tenth of it. A fine
    /// drag that starts on the thumb starts from its value.
    /// </summary>
    public void DragTo(double position, bool fine)
    {
        if (!double.IsFinite(position)) return;
        if (drag is null)
        {
            var from = Spec.PositionOf(Value);
            if (fine && Math.Abs(position - from) < 0.05)
            {
                drag = ParamDrag.From(Spec, Value);
                Put(drag.Move(position - from, fine));
            }
            else
            {
                drag = ParamDrag.At(Spec, position);
                Put(drag.Value);
            }
        }
        else Put(drag.Move(position - last, fine));
        last = position;
    }

    /// <summary>Steps with the keys or the wheel; the gesture stays open until <see cref="Finish"/>.</summary>
    public void Step(ParamStep kind, int count)
    {
        if (count != 0) Put(Spec.Stepped(Value, kind, count));
    }

    /// <summary>To the end of the range (End).</summary>
    public void ToMaximum() => Put(Spec.Max);

    /// <summary>Back to the default, as a gesture of its own.</summary>
    public void Reset() => Set(Spec.DefaultValue);

    /// <summary>A value typed or said by Narrator, as a gesture of its own.</summary>
    public void Set(double value)
    {
        Finish();
        Put(Spec.Clamped(value));
        Finish();
    }

    /// <summary>The person let go.</summary>
    public void Finish()
    {
        drag = null;
        if (!IsOpen) return;
        IsOpen = false;
        Editing?.Invoke(false);
    }

    void Put(double next)
    {
        if (next.Equals(Value)) return;
        if (!IsOpen)
        {
            IsOpen = true;
            Editing?.Invoke(true);
        }
        Value = next;
        Moved?.Invoke(next);
    }
}

/// <summary>
/// Whose a turn of the wheel is, and how many steps it makes. Without this a page that scrolls would change every value that
/// passes under the pointer: a control only takes a turn that starts after the pointer rested on it. Times in seconds.
/// </summary>
public sealed class WheelTurn
{
    /// <summary>How long the pointer has to be over the control before the turn.</summary>
    public const double Rest = 0.35;
    /// <summary>Without events this long, the next one starts another turn.</summary>
    public const double Pause = 0.25;
    /// <summary>What one notch of a wheel reports; a precise touchpad reports less.</summary>
    public const double Notch = 120;

    double last = double.NegativeInfinity, travel;
    bool mine;

    /// <summary>Whether this event, at <paramref name="now"/>, is the control's. <paramref name="over"/>: since when the pointer is on it.</summary>
    public bool Takes(double now, double? over)
    {
        if (now - last > Pause) (mine, travel) = (over is { } since && now - since >= Rest, 0);
        last = now;
        return mine;
    }

    /// <summary>The whole steps of a movement; what is left waits for the next one.</summary>
    public int Steps(double delta)
    {
        if (!double.IsFinite(delta)) return 0;
        travel += delta / Notch;
        var whole = Math.Truncate(travel);
        travel -= whole;
        return (int)Math.Clamp(whole, -100, 100);
    }
}
