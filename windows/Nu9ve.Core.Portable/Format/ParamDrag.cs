namespace Nu9ve.Format;

// nu9ve-controls-v1 §3.2 · par de Nu9veFormat ParamDrag.swift (nu9ve/core), con los mismos vectores.
/// <summary>
/// A drag of one value in progress. The control says how much of its travel the pointer moved since the last time (1 is
/// the whole track) and whether Alt is down; the drag gives the value. A fine movement goes a tenth as far and reaches
/// between the steps, unless the value has <c>WholeSteps</c>; a normal one lands on them. Going past an end is remembered, so the thumb waits there until the
/// pointer comes back.
/// </summary>
public sealed class ParamDrag
{
    /// <summary>What a fine movement covers of a normal one.</summary>
    public const double FineRatio = 0.1;

    ParamDrag(ParamSpec spec, double position) => (Spec, Position) = (spec, position);

    /// <summary>Starts where the value is: the thumb was taken.</summary>
    public static ParamDrag From(ParamSpec spec, double value) => new(spec, spec.PositionOf(value));

    /// <summary>Starts at a point of the travel: the track was pressed away from the thumb.</summary>
    public static ParamDrag At(ParamSpec spec, double position) => new(spec, double.IsFinite(position) ? Math.Clamp(position, 0, 1) : 0);

    public ParamSpec Spec { get; }

    /// <summary>Where the drag is on the travel; outside 0…1 past an end.</summary>
    public double Position { get; private set; }

    /// <summary>The value now, on a step.</summary>
    public double Value => Spec.Snapped(Spec.ValueAt(Position));

    /// <summary>Moves and gives the new value.</summary>
    public double Move(double travel, bool fine = false)
    {
        if (double.IsFinite(travel)) Position += travel * (fine ? FineRatio : 1);
        return fine && !Spec.StaysOnSteps ? Spec.ValueAt(Position) : Value;
    }
}
