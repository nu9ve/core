using System.Runtime.InteropServices;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.Foundation;
using Windows.UI;

namespace Nu9ve.Stage;

/// <summary>
/// Where a hand presses a scene (<see cref="StageScene.Pads"/>): rectangles nobody sees, over the drawing and under the page.
/// An ornament, as <see cref="StageHand"/>: Narrator skips it and nothing depends on it.
/// </summary>
sealed partial class StagePads : Canvas
{
    double unit = 1;

    /// <summary>Where, in units of the drawing.</summary>
    public event Action<double, double>? Pressed;

    public StagePads()
    {
        ProtectedCursor = InputSystemCursor.Create(InputSystemCursorShape.Hand);
        AutomationProperties.SetAccessibilityView(this, AccessibilityView.Raw);
        PointerPressed += (_, e) =>
        {
            var point = e.GetCurrentPoint(this);
            if (!point.Properties.IsLeftButtonPressed && !point.IsInContact) return;
            Pressed?.Invoke(point.Position.X / unit, point.Position.Y / unit);
            e.Handled = true;
        };
    }

    /// <param name="one">One unit of the drawing, in DIPs.</param>
    public void Place(Rect[] pads, double one)
    {
        unit = one;
        Children.Clear();
        foreach (var pad in pads)
        {
            var part = new Rectangle { Width = pad.Width * unit, Height = pad.Height * unit, Fill = new SolidColorBrush(Color.FromArgb(0, 0, 0, 0)) };
            SetLeft(part, pad.X * unit);
            SetTop(part, pad.Y * unit);
            Children.Add(part);
        }
    }

    /// <summary>
    /// Where the mouse is over <paramref name="window"/>, in pixels of its client area; null when another window is there. XAML
    /// does not tell it over what drags the window.
    /// </summary>
    public static (int X, int Y)? Mouse(nint window)
    {
        if (!GetCursorPos(out var at) || GetAncestor(WindowFromPoint(at), 2) != window || !ScreenToClient(window, ref at)) return null;
        return (at.X, at.Y);
    }

    [StructLayout(LayoutKind.Sequential)] struct Spot { public int X, Y; }

    [LibraryImport("user32.dll")] [return: MarshalAs(UnmanagedType.Bool)] private static partial bool GetCursorPos(out Spot at);
    [LibraryImport("user32.dll")] private static partial nint WindowFromPoint(Spot at);
    [LibraryImport("user32.dll")] private static partial nint GetAncestor(nint window, uint which);
    [LibraryImport("user32.dll")] [return: MarshalAs(UnmanagedType.Bool)] private static partial bool ScreenToClient(nint window, ref Spot at);
}
