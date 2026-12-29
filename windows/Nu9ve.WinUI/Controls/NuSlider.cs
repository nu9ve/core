using System.Diagnostics;
using System.Globalization;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Input;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Nu9ve.Format;
using Nu9ve.Theme;
using Windows.System;
using Windows.UI.Core;
using DispatcherQueueTimer = Microsoft.UI.Dispatching.DispatcherQueueTimer;
using DispatcherQueuePriority = Microsoft.UI.Dispatching.DispatcherQueuePriority;

namespace Nu9ve.WinUI.Controls;

// nu9ve-controls-v1 §3 · par de Nu9veSlider, Nu9veNumberField y Nu9veSliderRow (swift/Sources/Nu9veControls).
// Divergencia Windows: el deslizador es el del sistema (Narrador, alto contraste y dedo vienen con él) y las reglas se le
// ponen encima; por eso su relleno sale siempre del mínimo y no de `ParamSpec.Origin`.

/// <summary>Shared by the controls of a number: the modifiers now and the figure in the person's language.</summary>
static class ParamInput
{
    public static bool Down(VirtualKey key) => InputKeyboardSource.GetKeyStateForCurrentThread(key).HasFlag(CoreVirtualKeyStates.Down);

    public static bool Fine => Down(VirtualKey.Menu);

    public static ParamStep Kind(ParamStep otherwise) => Fine ? ParamStep.Fine : Down(VirtualKey.Shift) ? ParamStep.Large : otherwise;

    public static string Text(ParamSpec spec, double value) => spec.Text(value, CultureInfo.CurrentUICulture.NumberFormat.NumberDecimalSeparator);
}

/// <summary>
/// The slider of a declared value: the system's <see cref="Slider"/> with the rules of nu9ve-controls-v1 §3.2. Drag, Alt to
/// refine, the arrows with the focus (Alt fine, Shift large, Page Up and Page Down), Home or a double click to reset, End
/// for the maximum, «Restablecer a …» in the context menu, and the wheel once the pointer has rested on it.
/// <see cref="Moved"/> is live; <see cref="Editing"/> says true before a gesture's first change and false after its last:
/// save there, and make there the one undo entry. Setting <see cref="Value"/> raises neither.
/// </summary>
public sealed partial class NuSlider : UserControl
{
    readonly ParamGesture gesture;
    readonly Slider slider;
    readonly WheelTurn turn = new();
    readonly DispatcherQueueTimer wheelEnd;
    bool filling, pressed;
    double? over;

    public NuSlider(ParamSpec spec)
    {
        gesture = new ParamGesture(spec);
        IsTabStop = false;
        HorizontalContentAlignment = HorizontalAlignment.Stretch;
        var linear = spec.Scale == ValueScale.Linear;
        slider = new Slider
        {
            // Narrator reads the range: the value's own when it is even, the travel when it is a ratio.
            Minimum = linear ? spec.Min : 0, Maximum = linear ? spec.Max : 1,
            // Smooth: the steps are the gesture's, not the system's.
            StepFrequency = (linear ? spec.Max - spec.Min : 1) / 10_000,
            SmallChange = spec.Step, LargeChange = spec.Step * spec.LargeSteps,
            IsThumbToolTipEnabled = false, HorizontalAlignment = HorizontalAlignment.Stretch, VerticalAlignment = VerticalAlignment.Center,
        };
        AutomationProperties.SetName(slider, spec.Label);
        gesture.Moved += value => { Fill(); Moved?.Invoke(this, value); };
        gesture.Editing += open => Editing?.Invoke(this, open);

        slider.ValueChanged += (_, e) =>
        {
            if (filling) return;
            gesture.DragTo((e.NewValue - slider.Minimum) / (slider.Maximum - slider.Minimum), ParamInput.Fine);
            // The value lands on a step, so the thumb may be elsewhere than the system left it.
            Fill();
            // The press can arrive after its first change; without one, it was Narrator, and the gesture ends here.
            if (!pressed) DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () => { if (!pressed) Finish(); });
        };
        // The slider marks its own pointer events as handled: only this way are they heard.
        slider.AddHandler(PointerPressedEvent, new PointerEventHandler((_, _) => pressed = true), true);
        slider.AddHandler(PointerReleasedEvent, new PointerEventHandler((_, _) => LetGo()), true);
        slider.AddHandler(PointerCaptureLostEvent, new PointerEventHandler((_, _) => LetGo()), true);
        slider.AddHandler(PointerCanceledEvent, new PointerEventHandler((_, _) => LetGo()), true);
        slider.AddHandler(DoubleTappedEvent, new DoubleTappedEventHandler((_, e) => { e.Handled = true; Reset(); }), true);
        slider.PreviewKeyDown += OnKey;
        slider.KeyUp += (_, _) => { if (!pressed) Finish(); };
        slider.LostFocus += (_, _) => { if (!pressed) Finish(); };
        IsEnabledChanged += (_, _) => { if (!IsEnabled) LetGo(); };

        PointerEntered += (_, _) => over = Now;
        PointerExited += (_, _) => over = null;
        slider.AddHandler(PointerWheelChangedEvent, new PointerEventHandler(OnWheel), true);
        wheelEnd = DispatcherQueue.CreateTimer();
        wheelEnd.Interval = TimeSpan.FromSeconds(WheelTurn.Pause);
        wheelEnd.IsRepeating = false;
        wheelEnd.Tick += (_, _) => { if (!pressed) Finish(); };
        Unloaded += (_, _) => { wheelEnd.Stop(); LetGo(); };

        var reset = new MenuFlyoutItem();
        reset.Click += (_, _) => Reset();
        var menu = new MenuFlyout { Items = { reset } };
        menu.Opening += (_, _) =>
        {
            reset.Text = NuText.ResetTo(ParamInput.Text(spec, spec.DefaultValue));
            reset.IsEnabled = !spec.IsDefault(Value);
        };
        ContextFlyout = menu;
        Content = slider;
        Fill();
    }

    static double Now => Stopwatch.GetTimestamp() / (double)Stopwatch.Frequency;

    public ParamSpec Spec => gesture.Spec;

    /// <summary>The value. Setting it raises nothing, and waits while the person moves it.</summary>
    public double Value
    {
        get => gesture.Value;
        set { if (gesture.Show(value)) Fill(); }
    }

    /// <summary>What the person changed, live.</summary>
    public event EventHandler<double>? Moved;

    /// <summary>A gesture begins (true) or ended (false).</summary>
    public event EventHandler<bool>? Editing;

    /// <summary>Back to the default; a gesture of its own.</summary>
    public void Reset() => gesture.Reset();

    void LetGo()
    {
        pressed = false;
        Finish();
    }

    void Finish()
    {
        gesture.Finish();
        Fill();
    }

    void Fill()
    {
        filling = true;
        slider.Value = Spec.Scale == ValueScale.Linear ? Value : Spec.PositionOf(Value);
        filling = false;
        var words = ParamInput.Text(Spec, Value);
        if (AutomationProperties.GetItemStatus(slider) != words) AutomationProperties.SetItemStatus(slider, words);
    }

    void OnKey(object sender, KeyRoutedEventArgs e)
    {
        if (ParamInput.Down(VirtualKey.Control)) return;
        (ParamStep Kind, int Count)? step = e.Key switch
        {
            VirtualKey.Right or VirtualKey.Up => (ParamInput.Kind(ParamStep.Normal), 1),
            VirtualKey.Left or VirtualKey.Down => (ParamInput.Kind(ParamStep.Normal), -1),
            VirtualKey.PageUp => (ParamInput.Kind(ParamStep.Large), 1),
            VirtualKey.PageDown => (ParamInput.Kind(ParamStep.Large), -1),
            _ => null,
        };
        if (step is { } move) gesture.Step(move.Kind, move.Count);
        else if (e.Key == VirtualKey.Home) gesture.Reset();
        else if (e.Key == VirtualKey.End) gesture.ToMaximum();
        else return;
        e.Handled = true;
    }

    void OnWheel(object sender, PointerRoutedEventArgs e)
    {
        var point = e.GetCurrentPoint(this).Properties;
        if (pressed || !IsEnabled || e.KeyModifiers.HasFlag(VirtualKeyModifiers.Control) || !turn.Takes(Now, over)) return;
        // Rested on it, the turn is the slider's: the page stays.
        e.Handled = true;
        gesture.Step(ParamInput.Fine ? ParamStep.Fine : ParamStep.Normal, turn.Steps(point.MouseWheelDelta));
        wheelEnd.Start();
    }
}

/// <summary>
/// The figure of a declared value, that can be typed: monospaced, with its unit, in <c>muted</c> at the default and in
/// <c>ink</c> once it changed. Enter or leaving it takes what was typed (<see cref="ParamSpec.Parsed"/>); what is not a
/// number is dropped, and so does Esc. Up and Down step the value (Alt fine, Shift large).
/// </summary>
public sealed partial class NuNumberField : UserControl
{
    readonly ParamGesture gesture;
    readonly TextBox box;
    /// <summary>The text the field was given; left as it was, it changes nothing.</summary>
    string shown = "";

    public NuNumberField(ParamSpec spec)
    {
        gesture = new ParamGesture(spec);
        IsTabStop = false;
        HorizontalContentAlignment = HorizontalAlignment.Stretch;
        box = new TextBox
        {
            FontSize = 12, FontFamily = new FontFamily("Cascadia Mono, Consolas"), TextAlignment = TextAlignment.Right, MinWidth = 0, MinHeight = 24,
            Padding = new Thickness(4, 2, 4, 2), BorderThickness = new Thickness(0), Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
            // Wrapping takes away the clear button, which would cover the figure.
            TextWrapping = TextWrapping.Wrap,
        };
        AutomationProperties.SetName(box, NuText.ValueOf(spec.Label));
        gesture.Moved += value => Moved?.Invoke(this, value);
        gesture.Editing += open => Editing?.Invoke(this, open);
        box.GotFocus += (_, _) => box.SelectAll();
        box.LostFocus += (_, _) => Take();
        box.PreviewKeyDown += OnKey;
        box.KeyUp += (_, _) => gesture.Finish();
        Content = box;
        Fill();
    }

    public ParamSpec Spec => gesture.Spec;

    /// <summary>The value. Setting it raises nothing, and leaves the text alone while someone types.</summary>
    public double Value
    {
        get => gesture.Value;
        set
        {
            if (gesture.Show(value) && (box.FocusState == FocusState.Unfocused || box.Text == shown)) Fill();
        }
    }

    /// <summary>What the person changed.</summary>
    public event EventHandler<double>? Moved;

    /// <summary>A gesture begins (true) or ended (false).</summary>
    public event EventHandler<bool>? Editing;

    void OnKey(object sender, KeyRoutedEventArgs e)
    {
        switch (e.Key)
        {
            case VirtualKey.Enter:
                Take();
                box.SelectAll();
                break;
            case VirtualKey.Escape when box.Text != shown:
                Fill();
                box.SelectAll();
                break;
            case VirtualKey.Up or VirtualKey.Down when !ParamInput.Down(VirtualKey.Control):
                gesture.Step(ParamInput.Kind(ParamStep.Normal), e.Key == VirtualKey.Up ? 1 : -1);
                Fill();
                break;
            default: return;
        }
        e.Handled = true;
    }

    void Take()
    {
        gesture.Finish();
        if (box.Text != shown && Spec.Parsed(box.Text) is { } next) gesture.Set(next);
        Fill();
    }

    void Fill()
    {
        box.Text = shown = ParamInput.Text(Spec, Value);
        box.Foreground = ThemeService.Current.Brush(Spec.IsDefault(Value) ? "muted" : "ink");
    }
}

/// <summary>A value on one line: its name (a double click resets), the slider and the figure to type.</summary>
public sealed partial class NuSliderRow : UserControl
{
    readonly NuSlider slider;
    readonly NuNumberField box;
    readonly TextBlock name;

    /// <param name="labelWidth">The column of the names, the same in every row of a group; 0 hides the name.</param>
    /// <param name="fieldWidth">The column of the figures.</param>
    public NuSliderRow(ParamSpec spec, double labelWidth = 110, double fieldWidth = 82)
    {
        IsTabStop = false;
        HorizontalContentAlignment = HorizontalAlignment.Stretch;
        slider = new NuSlider(spec);
        box = new NuNumberField(spec) { VerticalAlignment = VerticalAlignment.Center };
        name = UI.Text(spec.Label, TextRole.Muted, 13);
        name.VerticalAlignment = VerticalAlignment.Center;
        name.DoubleTapped += (_, e) => { e.Handled = true; if (IsEnabled) slider.Reset(); };
        AutomationProperties.SetAccessibilityView(name, AccessibilityView.Raw);
        slider.Moved += (_, value) => { box.Value = value; Moved?.Invoke(this, value); };
        box.Moved += (_, value) => { slider.Value = value; Moved?.Invoke(this, value); };
        slider.Editing += (_, open) => Editing?.Invoke(this, open);
        box.Editing += (_, open) => Editing?.Invoke(this, open);
        IsEnabledChanged += (_, _) => name.Opacity = IsEnabled ? 1 : 0.45;
        if (labelWidth <= 0) name.Visibility = Visibility.Collapsed;
        Content = UI.Columns((name, new GridLength(Math.Max(0, labelWidth))), (slider, new GridLength(1, GridUnitType.Star)), (box, new GridLength(fieldWidth)));
    }

    public ParamSpec Spec => slider.Spec;

    /// <summary>The value. Setting it raises nothing.</summary>
    public double Value
    {
        get => slider.Value;
        set { slider.Value = value; box.Value = value; }
    }

    /// <summary>What the person changed, live.</summary>
    public event EventHandler<double>? Moved;

    /// <summary>A gesture begins (true) or ended (false).</summary>
    public event EventHandler<bool>? Editing;
}

/// <summary>
/// One of a few named options, drawn by the skin (par de <c>Nu9veSegments</c>): one tab stop, and the arrows between
/// options. Choosing raises <see cref="Chosen"/>; setting <see cref="SelectedId"/> does not.
/// </summary>
public sealed partial class NuSegments : UserControl
{
    readonly NuWrap row = new() { Spacing = 4 };
    string? selected;

    /// <param name="title">What Narrator calls the group.</param>
    /// <param name="options">Each option: its id, its name and a Segoe Fluent Icons glyph, if it has one.</param>
    public NuSegments(string title, IReadOnlyList<(string Id, string Title, string? Glyph)> options, string? selected = null)
    {
        IsTabStop = false;
        row.TabFocusNavigation = KeyboardNavigationMode.Once;
        row.XYFocusKeyboardNavigation = XYFocusKeyboardNavigationMode.Enabled;
        AutomationProperties.SetName(this, title);
        foreach (var (id, name, glyph) in options)
        {
            var toggle = UI.Toggle(name, false, () => Choose(id), glyph);
            toggle.Tag = id;
            AutomationProperties.SetAutomationId(toggle, id);
            AutomationProperties.SetPositionInSet(toggle, row.Children.Count + 1);
            AutomationProperties.SetSizeOfSet(toggle, options.Count);
            row.Children.Add(toggle);
        }
        Content = row;
        SelectedId = selected;
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new FrameworkElementAutomationPeer(this);

    public string? SelectedId
    {
        get => selected;
        set { selected = value; Mark(); }
    }

    /// <summary>The person chose another option.</summary>
    public event EventHandler<string>? Chosen;

    void Choose(string id)
    {
        var changed = id != selected;
        selected = id;
        // A click on the chosen one unchecks it: it stays chosen.
        Mark();
        if (changed) Chosen?.Invoke(this, id);
    }

    void Mark()
    {
        foreach (var toggle in row.Children.OfType<NuToggle>()) toggle.IsChecked = (string)toggle.Tag == selected;
    }
}
