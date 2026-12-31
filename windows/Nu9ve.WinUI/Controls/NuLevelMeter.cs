using System.Diagnostics;
using System.Numerics;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Hosting;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Nu9ve.Format;
using Windows.Foundation;
using Path = Microsoft.UI.Xaml.Shapes.Path;
using DispatcherQueueTimer = Microsoft.UI.Dispatching.DispatcherQueueTimer;

namespace Nu9ve.WinUI.Controls;

// nu9ve-controls-v1 §2 y §4 · par de Nu9veLevelMeter (swift/Sources/Nu9vePeriod). Los números y los cortes de cada skin
// están en Nu9ve.Format.LevelScale y LevelMeterLook, con pruebas. `UI.Meter` sigue siendo la barra de uso.

/// <summary>
/// A level meter in dBFS drawn by its skin: the level in <c>accent</c>, <c>warning</c> over the scale's warm and
/// <c>danger</c> over its hot, on a <c>line</c> track, with an optional held peak. No animation, since the person judges it.
/// The app gives it the levels it already has, from the window's thread; a level only arranges this control again. It takes
/// the length it is given and <see cref="Thickness"/> across.
/// </summary>
public sealed partial class NuLevelMeter : Panel
{
    // From the back to the front.
    readonly Rectangle back = new(), track = new(), normal = new(), warm = new(), hot = new();
    // The cuts between blocks, in the color of the back: over the lit bar and under the marks.
    readonly Path cuts = new();
    readonly Rectangle zero = new() { Opacity = 0.5 }, mark = new();
    readonly Border edge = new(), edgeFar = new();
    readonly LevelHold hold = new();
    DispatcherQueueTimer? fade;
    LevelMeterLook look = LevelMeterLook.For(ThemeService.Current.Roles.Skin, 6);
    LevelScale scale = LevelScale.Default;
    double? level, peak;
    bool holdsPeak;
    Orientation orientation = Orientation.Horizontal;
    double thickness = 6;

    public NuLevelMeter() : this(null) { }

    /// <param name="label">What it measures, for Narrator; null: «Nivel».</param>
    public NuLevelMeter(string? label)
    {
        IsHitTestVisible = false;
        foreach (UIElement part in new UIElement[] { back, track, normal, warm, hot, cuts, zero, mark, edge, edgeFar }) Children.Add(part);
        foreach (var part in Children) AutomationProperties.SetAccessibilityView(part, AccessibilityView.Raw);
        AutomationProperties.SetName(this, label ?? NuText.Level);
        Refresh();
        SizeChanged += (_, _) => Cut();
        Loaded += (_, _) => { ThemeService.Current.Changed += OnTheme; Refresh(); };
        Unloaded += (_, _) =>
        {
            ThemeService.Current.Changed -= OnTheme;
            fade?.Stop();
            hold.Clear();
        };
    }

    /// <summary>In dBFS; null draws the empty track of a channel that is off.</summary>
    public double? Level
    {
        get => level;
        set
        {
            var rises = holdsPeak && value is { } now && hold.Feed(now, Stopwatch.GetElapsedTime(0));
            if (rises) Fade();
            if (level == value && !rises) return;
            level = value;
            InvalidateArrange();
        }
    }

    /// <summary>The app's own peak mark, in dBFS.</summary>
    public double? Peak
    {
        get => peak;
        set { if (peak == value) return; peak = value; InvalidateArrange(); }
    }

    /// <summary>The meter keeps the peak itself: the highest of the last 1.5 s. It goes before <see cref="Peak"/>.</summary>
    public bool HoldsPeak
    {
        get => holdsPeak;
        set
        {
            if (holdsPeak == value) return;
            holdsPeak = value;
            fade?.Stop();
            hold.Clear();
            InvalidateArrange();
        }
    }

    /// <summary>Its ends and its zones; <c>Scale</c> is already of every element of WinUI.</summary>
    public LevelScale LevelScale
    {
        get => scale;
        set { scale = value; InvalidateArrange(); }
    }

    /// <summary>Vertical fills from the bottom.</summary>
    public Orientation Orientation
    {
        get => orientation;
        set { orientation = value; InvalidateMeasure(); InvalidateArrange(); Cut(); }
    }

    public double Thickness
    {
        get => thickness;
        set { thickness = value; Refresh(); }
    }

    // Without another level the mark goes away at once, without a fall.
    void Fade()
    {
        if (fade is null)
        {
            if (DispatcherQueue is not { } queue) return;
            fade = queue.CreateTimer();
            fade.IsRepeating = false;
            fade.Interval = LevelHold.Lasts;
            fade.Tick += (_, _) => { hold.Clear(); InvalidateArrange(); };
        }
        fade.Stop();
        fade.Start();
    }

    void OnTheme(bool _) => Refresh();

    void Refresh()
    {
        var theme = ThemeService.Current;
        look = LevelMeterLook.For(theme.Roles.Skin, thickness);
        // In high contrast `line` is the color of the text: as a track it would read as lit, so it goes around.
        if (theme.HighContrast) look = look with { Radius = 0, Inset = 1, Edge = LevelMeterEdge.Line, Track = false };
        back.Fill = cuts.Fill = theme.Brush(look.OnCanvas ? "canvas" : "surface");
        var colors = LevelMeterColors.For(theme.Roles);
        track.Fill = look.Track ? ThemeService.NewBrush(colors.Track) : null;
        normal.Fill = theme.HighContrast ? theme.Brush("accent") : ThemeService.NewBrush(colors.Normal);
        warm.Fill = theme.HighContrast ? theme.Brush("warning") : ThemeService.NewBrush(colors.Warm);
        hot.Fill = theme.HighContrast ? theme.Brush("danger") : ThemeService.NewBrush(colors.Hot);
        zero.Fill = theme.Brush("ink");
        var sunken = look.Edge == LevelMeterEdge.Sunken;
        edge.BorderBrush = look.Edge == LevelMeterEdge.None ? null : theme.Brush(look.Edge == LevelMeterEdge.Ink ? "ink" : "line");
        edge.BorderThickness = sunken ? new Thickness(1, 1, 0, 0) : new Thickness(look.Edge == LevelMeterEdge.None ? 0 : 1);
        edge.CornerRadius = new CornerRadius(look.Radius);
        edgeFar.BorderBrush = sunken ? theme.Brush("raised") : null;
        edgeFar.BorderThickness = sunken ? new Thickness(0, 0, 1, 1) : new Thickness(0);
        InvalidateMeasure();
        InvalidateArrange();
        Cut();
    }

    double LengthIn(Size size) => Math.Max(0, (orientation == Orientation.Horizontal ? size.Width : size.Height) - look.Inset * 2);

    Rect Place(LevelSpan span, Size size)
    {
        var inset = look.Inset;
        return orientation == Orientation.Horizontal
            ? new(inset + span.From, inset, span.Length, Math.Max(0, size.Height - inset * 2))
            : new(inset, Math.Max(0, size.Height - inset - span.To), Math.Max(0, size.Width - inset * 2), span.Length);
    }

    /// <summary>What only depends on the size and the skin: the cuts and the rounded corners.</summary>
    void Cut()
    {
        var size = new Size(ActualWidth, ActualHeight);
        var shapes = new GeometryGroup();
        foreach (var gap in look.Gaps(LengthIn(size))) shapes.Children.Add(new RectangleGeometry { Rect = Place(gap, size) });
        cuts.Data = shapes;
        var visual = ElementCompositionPreview.GetElementVisual(this);
        var radius = new Vector2((float)NuSurface.FittedRadius(look.Radius, size));
        visual.Clip = radius.X > 0
            ? visual.Compositor.CreateRectangleClip(0, 0, (float)size.Width, (float)size.Height, radius, radius, radius, radius)
            : null;
    }

    protected override Size MeasureOverride(Size available)
    {
        foreach (var part in Children) part.Measure(available);
        return orientation == Orientation.Horizontal ? new(0, thickness) : new(thickness, 0);
    }

    protected override Size ArrangeOverride(Size final)
    {
        var whole = new Rect(0, 0, final.Width, final.Height);
        foreach (var part in new UIElement[] { back, cuts, edge, edgeFar }) part.Arrange(whole);
        var length = LengthIn(final);
        track.Arrange(Place(new(0, length), final));
        var lit = LevelMeterLook.Lit(scale, level, length);
        normal.Arrange(Place(lit.Normal, final));
        warm.Arrange(Place(lit.Warm, final));
        hot.Arrange(Place(lit.Hot, final));
        zero.Arrange(Place(LevelMeterLook.Zero(scale, length) ?? default, final));
        double? top = holdsPeak ? hold.Peak : peak;
        mark.Fill = ThemeService.Current.Brush(scale.Zone(top ?? double.NegativeInfinity) switch
        {
            LevelZone.Hot => "danger",
            LevelZone.Warm => "warning",
            _ => "ink",
        });
        mark.Arrange(Place(LevelMeterLook.Mark(scale, top, length) ?? default, final));
        return final;
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new Peer(this);

    /// <summary>A bar whose value is read when it is asked: a level changes too often to announce it.</summary>
    sealed partial class Peer(NuLevelMeter owner) : FrameworkElementAutomationPeer(owner), IValueProvider
    {
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.ProgressBar;
        protected override string GetClassNameCore() => nameof(NuLevelMeter);
        protected override object GetPatternCore(PatternInterface pattern) => pattern == PatternInterface.Value ? this : base.GetPatternCore(pattern);
        protected override bool IsControlElementCore() => true;
        protected override bool IsContentElementCore() => true;
        public bool IsReadOnly => true;
        public string Value => owner.scale.Spoken(owner.level, NuText.English);
        public void SetValue(string value) => throw new InvalidOperationException();
    }
}
