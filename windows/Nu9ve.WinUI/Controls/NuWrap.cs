using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Foundation;

namespace Nu9ve.WinUI.Controls;

/// <summary>A row that goes on to the next line when it does not fit, each child at its own width (WinUI's wrap grids give every cell the first one's).</summary>
public sealed partial class NuWrap : Panel
{
    public double Spacing { get; set; } = 6;

    /// <summary>A wrap of these, leaving out the nulls.</summary>
    public static NuWrap Of(double spacing, params UIElement?[] children)
    {
        var wrap = new NuWrap { Spacing = spacing };
        foreach (var child in children) if (child is not null) wrap.Children.Add(child);
        return wrap;
    }

    protected override Size MeasureOverride(Size available)
    {
        foreach (var child in Children) child.Measure(new Size(available.Width, double.PositiveInfinity));
        return Lay(available.Width, null);
    }

    protected override Size ArrangeOverride(Size final)
    {
        Lay(final.Width, (child, place) => child.Arrange(place));
        return final;
    }

    Size Lay(double width, Action<UIElement, Rect>? put)
    {
        double x = 0, y = 0, line = 0, widest = 0;
        foreach (var child in Children)
        {
            var size = child.DesiredSize;
            if (size.Width == 0 && size.Height == 0) continue;
            // Half a DIP of slack: the arranged width can come rounded down from the measured one.
            if (x > 0 && x + size.Width > width + 0.5) (x, y, line) = (0, y + line + Spacing, 0);
            put?.Invoke(child, new Rect(x, y, size.Width, size.Height));
            widest = Math.Max(widest, x + size.Width);
            x += size.Width + Spacing;
            line = Math.Max(line, size.Height);
        }
        return new Size(widest, y + line);
    }
}
