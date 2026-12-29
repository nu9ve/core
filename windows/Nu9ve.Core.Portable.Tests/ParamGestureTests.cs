using Nu9ve.Format;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>nu9ve-controls-v1 §3.2: what each gesture does to a value, and that each one opens and closes once (ParamGestureTests.swift).</summary>
public class ParamGestureTests
{
    static readonly ParamSpec Gain = new("gain", "Ganancia", -24, 24, 0.5, 0, 0, Unit: "dB", FractionDigits: 1);

    static (ParamGesture Gesture, List<string> Log) Desk(double value)
    {
        var (gesture, log) = (new ParamGesture(Gain), new List<string>());
        gesture.Show(value);
        gesture.Moved += next => log.Add(next.ToString("0.###", System.Globalization.CultureInfo.InvariantCulture));
        gesture.Editing += open => log.Add(open ? "open" : "close");
        return (gesture, log);
    }

    [Fact]
    public void ADragIsOneGestureHoweverManyMovements()
    {
        var (gesture, log) = Desk(0);
        gesture.DragTo(0.6, fine: false);
        gesture.DragTo(0.7, fine: false);
        gesture.DragTo(0.7, fine: false);
        gesture.Finish();
        gesture.Finish();
        Assert.Equal(["open", "5", "9.5", "close"], log);
    }

    [Fact]
    public void AltCoversATenthAndStartsFromTheThumb()
    {
        var (gesture, _) = Desk(0);
        gesture.DragTo(0.52, fine: true);
        Assert.Equal(0.096, gesture.Value, 9);
        gesture.DragTo(0.62, fine: true);
        Assert.Equal(0.576, gesture.Value, 9);
        gesture.Finish();
        // Away from the thumb, the track was pressed: the value goes there first.
        gesture.DragTo(0.9, fine: true);
        Assert.Equal(19, gesture.Value, 9);
    }

    [Fact]
    public void AGestureThatChangesNothingSaysNothing()
    {
        var (gesture, log) = Desk(0);
        gesture.Reset();
        gesture.Set(0);
        gesture.DragTo(0.5, fine: false);
        gesture.Finish();
        Assert.Empty(log);
        var (top, said) = Desk(24);
        top.Step(ParamStep.Normal, 1);
        top.ToMaximum();
        top.Finish();
        Assert.Empty(said);
    }

    [Fact]
    public void ARunOfKeysIsOneGestureAndResetIsItsOwn()
    {
        var (gesture, log) = Desk(6);
        gesture.Step(ParamStep.Normal, 1);
        gesture.Step(ParamStep.Large, 1);
        gesture.Reset();
        Assert.Equal(["open", "6.5", "8.5", "close", "open", "0", "close"], log);
        gesture.Set(-99);
        Assert.Equal(-24, gesture.Value);
    }

    [Fact]
    public void TheAppDoesNotMoveWhatThePersonHolds()
    {
        var (gesture, log) = Desk(0);
        gesture.DragTo(0.75, fine: false);
        Assert.False(gesture.Show(3));
        Assert.Equal(12, gesture.Value);
        gesture.Finish();
        Assert.True(gesture.Show(3));
        Assert.Equal(["open", "12", "close"], log);
    }

    [Fact]
    public void APageThatScrollsNeverChangesAValue()
    {
        var turn = new WheelTurn();
        // The page was already moving when the control came under the pointer: it stays the page's until it stops.
        Assert.False(turn.Takes(10, null));
        Assert.False(turn.Takes(10.1, 10.05));
        Assert.False(turn.Takes(10.3, 10.05));
        // The pointer arrived a moment ago.
        Assert.False(turn.Takes(11, 10.9));
        // It rested on it; the turn is the control's to its end.
        Assert.True(turn.Takes(12, 11.5));
        Assert.True(turn.Takes(12.2, 11.5));
    }

    [Fact]
    public void StepsOfTheWheel()
    {
        var turn = new WheelTurn();
        Assert.Equal([1, -1, 0, 1, 0], new double[] { 120, -120, 70, 70, double.NaN }.Select(turn.Steps));
    }
}
