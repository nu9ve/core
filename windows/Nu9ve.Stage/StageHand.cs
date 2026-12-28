using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace Nu9ve.Stage;

/// <summary>
/// Where a hand touches the record of a scene: a ring nobody sees, over the drawing and under the page. It says where the
/// hand is around the centre; <see cref="StagePlatter"/> knows what that means. An ornament: Narrator skips it and
/// nothing depends on it.
/// </summary>
sealed partial class StageHand : Canvas
{
    readonly Microsoft.UI.Xaml.Shapes.Path ring = new() { Fill = new SolidColorBrush(Color.FromArgb(0, 0, 0, 0)) };
    double x, y;
    uint? hand;

    public event Action? Taken, Moved, Left;

    /// <summary>Where the hand is around the centre, in turns.</summary>
    public double Angle { get; private set; }

    public StageHand()
    {
        ProtectedCursor = InputSystemCursor.Create(InputSystemCursorShape.Hand);
        AutomationProperties.SetAccessibilityView(this, AccessibilityView.Raw);
        Children.Add(ring);
        ring.PointerPressed += (_, e) =>
        {
            var point = e.GetCurrentPoint(this);
            if (hand is not null || !(point.Properties.IsLeftButtonPressed || point.IsInContact) || !ring.CapturePointer(e.Pointer)) return;
            hand = e.Pointer.PointerId;
            Look(point);
            Taken?.Invoke();
            e.Handled = true;
        };
        ring.PointerMoved += (_, e) =>
        {
            if (e.Pointer.PointerId != hand) return;
            // Every position since the last frame: a fast scratch goes back and forth inside one.
            foreach (var point in e.GetIntermediatePoints(this).Reverse()) { Look(point); Moved?.Invoke(); }
            e.Handled = true;
        };
        ring.PointerReleased += (_, e) => { if (e.Pointer.PointerId == hand) { ring.ReleasePointerCapture(e.Pointer); Leave(); } };
        ring.PointerCaptureLost += (_, e) => { if (e.Pointer.PointerId == hand) Leave(); };
    }

    void Leave()
    {
        if (hand is null) return;
        hand = null;
        Left?.Invoke();
    }

    void Look(PointerPoint point) => Angle = Math.Atan2(point.Position.Y - y, point.Position.X - x) / Math.Tau + 0.5;

    /// <param name="unit">One unit of the drawing, in DIPs.</param>
    public void Place(StageRecord? record, double unit)
    {
        Visibility = record is null ? Visibility.Collapsed : Visibility.Visible;
        if (record is null) { Leave(); return; }
        (x, y) = (record.X * unit, record.Y * unit);
        EllipseGeometry Circle(double radius) => new() { Center = new(x, y), RadiusX = radius * unit, RadiusY = radius * unit };
        ring.Data = new GeometryGroup { FillRule = FillRule.EvenOdd, Children = { Circle(record.Outer), Circle(record.Inner) } };
    }
}
