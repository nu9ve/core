using System.Diagnostics;
using System.Numerics;
using Microsoft.Graphics.Canvas;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Text;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Nu9ve.Shell;
using Nu9ve.WinUI.Setup;
using Windows.Foundation;
using Windows.UI;
using Windows.UI.ViewManagement;

namespace Nu9ve.Stage;

/// <summary>
/// A Setup that is its app's object (windows-app-v1 §9 «Instalador con identidad»): a window with the outline of a
/// drawing that lives, with music, effects and native controls on it. It stays an honest installer: it says what, where
/// and which version before anything happens, shows the real percentage, cancels, explains failures in words, works with
/// the keyboard and Narrator, uses the system's colors in high contrast, and without a package is a labelled
/// demonstration that writes nothing.
/// </summary>
public sealed partial class StageWindow : Window
{
    StageSpec spec;
    readonly InstallerArguments arguments;
    readonly PackageIdentity? package;
    InstalledPackage[] replaced = [];
    /// <summary>The package this Setup carries inside, when that is the one to install, and taking it out: why it cannot be used, or null.</summary>
    readonly SetupPayload? carried;
    Task<string?> ready = Task.FromResult<string?>(null);
    string? problem;
    readonly StageSound sound = new();
    readonly StageView view;
    readonly Grid root = new() { Background = null };
    readonly Canvas desk = new();
    readonly Border page = new();
    readonly StageHand platter = new();
    readonly StagePads pads = new();
    readonly StackPanel buttons = new() { Orientation = Orientation.Horizontal };
    readonly ScaleTransform fit = new();
    readonly TextBlock status = new() { Width = 1, Height = 1, Opacity = 0, IsHitTestVisible = false };
    readonly UISettings system = new();
    readonly AccessibilitySettings access = new();
    readonly Dictionary<string, StageScene> scenes = [];
    CancellationTokenSource? installing;
    StageStyle style;
    Action again;
    double shaped;
    Button? corner;
    bool muted, changing, painted;
    DispatcherQueueTimer? looking;
    StageWait? wait;
    string? failure;
    /// <summary>Opening the app; leaving into it, with its entrance still sounding.</summary>
    bool opening, leaving;
    /// <summary>Since <see cref="DepartAsync"/> began.</summary>
    readonly Stopwatch departing = new();
    /// <summary>The app is in place and its install still rises on screen (<see cref="StagePace.Least"/>).</summary>
    bool settling;
    /// <summary>The PC already has this version, or a newer one: nothing to install, only to open it (<see cref="PackageUpgrades.Settled"/>).</summary>
    StageWelcome action;
    bool preparing;
    Button? languageButton;
    Action? progressWords;
    /// <summary>The shortcut on the desktop: it is offered, and the person ticked it.</summary>
    bool offered, desktop;
    /// <summary>On the welcome page, or on the wait in its place; asking what stands in the way; closed.</summary>
    bool home, asking, closed;

    /// <param name="muted">Start without sound: the person's choice, or a script that only looks at the window.</param>
    /// <param name="carried">The package of <paramref name="arguments"/>, when it is still inside the Setup.</param>
    public StageWindow(StageSpec spec, InstallerArguments arguments, string? problem, bool muted = false, SetupPayload? carried = null)
    {
        (this.spec, this.arguments, this.carried) = (spec = spec.Spoken(), arguments, carried);
        if (spec.Language is { } language) root.Language = language.Culture().Name;
        package = problem is null && arguments.Package is { } path ? carried is null ? PackageIdentity.Read(path) : carried.Identity() : null;
        this.problem = problem ?? (arguments.Package is { } given ? PackageIdentity.Refusal(package, given, spec.Identity, spec.Voice.AppName, spec.Speaks) : null);
        this.muted = muted || StageSound.ScreenReader;
        style = spec.Styles.FirstOrDefault(s => s.Id == (arguments.Skin ?? spec.First)) ?? spec.Styles[0];
        action = new(PackageUpgrade.New, spec.Speaks);
        again = Welcome;
        view = new(spec.Width, spec.Height, sound) { Moves = system.AnimationsEnabled };
        ShapedWindow.Borderless(this);
        ClearBackdrop.Apply(this);

        (desk.Width, desk.Height) = (spec.Width, spec.Height);
        desk.HorizontalAlignment = HorizontalAlignment.Left;
        desk.VerticalAlignment = VerticalAlignment.Top;
        desk.RenderTransform = fit;
        // A picture of the desk (DepartAsync) is cut to what it holds: this makes it the whole drawing. Clicks do not see it.
        desk.Children.Add(new Microsoft.UI.Xaml.Shapes.Rectangle { Width = spec.Width, Height = spec.Height, Fill = new SolidColorBrush(Microsoft.UI.Colors.Transparent), IsHitTestVisible = false });
        (page.Width, page.Height) = (spec.Page.Width, spec.Page.Height);
        Canvas.SetLeft(page, spec.Page.X);
        Canvas.SetTop(page, spec.Page.Y);
        Canvas.SetLeft(buttons, spec.Buttons.X);
        Canvas.SetTop(buttons, spec.Buttons.Y);
        view.Panel.HorizontalAlignment = HorizontalAlignment.Left;
        view.Panel.VerticalAlignment = VerticalAlignment.Top;
        AutomationProperties.SetAccessibilityView(view.Panel, AccessibilityView.Raw);
        AutomationProperties.SetLiveSetting(status, AutomationLiveSetting.Assertive);
        desk.Children.Add(page);
        desk.Children.Add(buttons);
        root.Children.Add(view.Panel);
        root.Children.Add(platter);
        root.Children.Add(pads);
        root.Children.Add(desk);
        root.Children.Add(status);
        root.Opacity = 0;
        root.KeyDown += (_, e) =>
        {
            if (e.Key != global::Windows.System.VirtualKey.Escape) return;
            e.Handled = true;
            Leave();
        };
        Content = root;
        Names();
        root.Loaded += async (_, _) => await OpenAsync();
        platter.Taken += () => view.Platter.Grab(platter.Angle);
        platter.Moved += () => view.Platter.Drag(platter.Angle);
        platter.Left += () => view.Platter.Release();
        pads.Pressed += view.Press;
        var handle = WinRT.Interop.WindowNative.GetWindowHandle(this);
        view.Pointer = () => shaped > 0 && StagePads.Mouse(handle) is { } at ? (at.X / (Unit * shaped), at.Y / (Unit * shaped)) : null;
        view.Hand = () => pads.Hand;
        view.Frame.Sounds = (name, gain) => { if (style.Track is { } track) sound.Effect(track, name, null, gain); };
        VisibilityChanged += (_, e) => Awake(e.Visible);
        AppWindow.Closing += (_, e) => { if (installing is not null) { e.Cancel = true; installing.Cancel(); } };
        view.Lost += () => _ = LoadAsync();
        // AccessibilitySettings.HighContrastChanged wants a CoreWindow; the colors change with it.
        system.ColorValuesChanged += (_, _) => DispatcherQueue.TryEnqueue(() => { if (Contrast != painted) Repaint(); });
        Closed += (_, _) =>
        {
            closed = true;
            looking?.Stop();
            installing?.Cancel();
            view.Dispose();
            sound.Dispose();
            foreach (var scene in scenes.Values) scene.Dispose();
        };
    }

    /// <summary>The drawing, for a test that it paints and what it costs.</summary>
    public StageView View => view;

    public StageSound Sound => sound;

    /// <summary>The installer's own words, in its language.</summary>
    string L(string es, string en) => spec.Speaks.Say(es, en);

    // ---------- Shape, art and life ----------

    async Task OpenAsync()
    {
        Shape(first: true);
        root.XamlRoot.Changed += async (_, _) =>
        {
            if (root.XamlRoot.RasterizationScale == shaped) return;
            Shape(first: false);
            await LoadAsync();
        };
        if (spec.Before is not null) action = InitialAction(out _, out _);
        var asked = AskAsync();
        await SceneAsync(style);
        wait = await asked;
        if (closed) return;
        Show();
        Repaint();
        if (spec.Before is not null && arguments.Package is not null)
        {
            looking = DispatcherQueue.CreateTimer();
            looking.Interval = TimeSpan.FromSeconds(1);
            looking.Tick += async (_, _) => await LookAsync();
            looking.Start();
        }
        view.Run(true);
        Enter();
        _ = ReadyAsync();
        if (!muted) await sound.TurnAsync(true);
        if (style.Track is { } track) await sound.PlayAsync(track);
        // The other styles, ready for the change to be a blow and not a wait.
        foreach (var other in spec.Styles.Where(s => s != style).ToArray())
        {
            await SceneAsync(other);
            if (other.Track is { } next) await sound.Prepare(next);
        }
    }

    /// <summary>
    /// Takes out the package the Setup carries while the person reads the first page: the antivirus may need up to a
    /// minute for it, and by the time they press the button it is usually done.
    /// </summary>
    async Task ReadyAsync()
    {
        if (carried is null || problem is not null || preparing || action.Opens) return;
        preparing = true;
        ready = Task.Run(carried.Prepare);
        if (await ready is not { } broken || closed) return;
        problem = broken;
        if (home && !changing) Welcome();
    }

    double Unit => fit.ScaleX;

    void Shape(bool first)
    {
        shaped = root.XamlRoot.RasterizationScale;
        // On a low screen the whole object gets smaller, never cut.
        var area = DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Primary).WorkArea;
        var unit = Math.Min(1, Math.Min((area.Height - 8) / shaped / spec.Height, (area.Width - 8) / shaped / spec.Width));
        fit.ScaleX = fit.ScaleY = unit;
        var outline = spec.Outline.Select(p => new OutlinePoint(p.X * unit, p.Y * unit)).ToArray();
        var drag = spec.Drag.Select(r => (r.X * unit, r.Y * unit, r.Width * unit, r.Height * unit)).ToArray();
        if (first) ShapedWindow.Apply(this, spec.Width * unit, spec.Height * unit, shaped, outline, drag);
        else ShapedWindow.Reshape(this, spec.Width * unit, spec.Height * unit, shaped, outline, drag);
        view.Resize(unit, shaped);
        platter.Place(view.Moves ? view.Record : null, unit);
        pads.Place(view.Moves ? view.Pads : [], unit);
    }

    async Task SceneAsync(StageStyle one)
    {
        if (scenes.ContainsKey(one.Id)) return;
        var scene = one.Scene();
        await scene.LoadAsync(CanvasDevice.GetSharedDevice(), Unit * shaped);
        if (!scenes.TryAdd(one.Id, scene)) scene.Dispose();
    }

    /// <summary>The art again, for another scale or another device.</summary>
    async Task LoadAsync()
    {
        foreach (var scene in scenes.Values) await scene.LoadAsync(CanvasDevice.GetSharedDevice(), Unit * shaped);
        view.Resize(Unit, shaped);
        Show();
    }

    void Show()
    {
        view.Show(scenes[style.Id]);
        platter.Place(view.Moves ? view.Record : null, Unit);
        pads.Place(view.Moves ? view.Pads : [], Unit);
    }

    void Awake(bool seen)
    {
        if (leaving) return;
        view.Run(seen);
        _ = sound.TurnAsync(seen && !muted);
    }

    void Names()
    {
        Title = action.Verb + $" {style.AppName}" + (arguments.Demo ? L(" (demostración)", " (demonstration)") : "");
        AutomationProperties.SetName(root, Title);
        if (File.Exists(style.Icon)) AppWindow.SetIcon(style.Icon);
    }

    void Enter()
    {
        if (!view.Moves) { root.Opacity = 1; return; }
        root.CenterPoint = new((float)(spec.Width * Unit / 2), (float)(spec.Height * Unit * 0.6), 0);
        root.Scale = new(0.94f);
        root.Translation = new(0, 26, 0);
        root.ScaleTransition = new Vector3Transition { Duration = TimeSpan.FromMilliseconds(420) };
        root.TranslationTransition = new Vector3Transition { Duration = TimeSpan.FromMilliseconds(420) };
        root.OpacityTransition = new ScalarTransition { Duration = TimeSpan.FromMilliseconds(260) };
        DispatcherQueue.TryEnqueue(() => { root.Scale = Vector3.One; root.Translation = Vector3.Zero; root.Opacity = 1; });
    }

    async void Change(StageStyle next)
    {
        if (changing || installing is not null || leaving || opening) return;
        if (next == style) { again(); return; }
        changing = true;
        Effect("shift");
        sound.Stop();
        await SceneAsync(next);
        if (view.Moves)
        {
            page.OpacityTransition = new ScalarTransition { Duration = TimeSpan.FromMilliseconds(180) };
            page.Opacity = 0;
            root.Scale = new(0.975f);
            await Task.Delay(400);
            root.Scale = Vector3.One;
        }
        style = next;
        Show();
        view.Platter.Start();
        view.Flash(0.55);
        Names();
        Repaint();
        page.Opacity = 1;
        changing = false;
        if (style.Track is { } track) await sound.PlayAsync(track);
    }

    bool Effect(string name, int? variant = null) => style.Track is { } track && sound.Effect(track, name, variant);

    void Leave()
    {
        if (leaving) return;
        if (installing is not null) installing.Cancel();
        else Close();
    }

    /// <summary>
    /// Without an animated departure the window hides at once and the entrance ends of its own accord.
    /// </summary>
    async Task EnterAppAsync()
    {
        if (leaving || closed) return;
        leaving = true;
        sound.Stop();
        if (Effect("open"))
        {
            view.Run(false);
            AppWindow.Hide();
            await sound.DrainAsync(TimeSpan.FromSeconds(4));
        }
        if (!closed) Close();
    }

    /// <summary>
    /// Starts <c>open</c> and the gesture of <see cref="StageSpec.Departure"/> with it. False when there is none, or nothing
    /// to hear or to move: then nothing has changed.
    /// </summary>
    async Task<bool> DepartAsync()
    {
        if (spec.Departure is not { } how || !view.Moves || !system.AnimationsEnabled || Contrast || muted) return false;
        var picture = new RenderTargetBitmap();
        global::Windows.Storage.Streams.IBuffer pixels;
        try
        {
            await picture.RenderAsync(desk);
            pixels = await picture.GetPixelsAsync();
        }
        catch (Exception error) when (error is System.Runtime.InteropServices.COMException or ArgumentException) { return false; }
        if (closed || leaving || muted || Contrast || !system.AnimationsEnabled || picture.PixelWidth == 0 || !Effect("open")) return false;
        leaving = true;
        departing.Restart();
        sound.Stop();
        view.Depart(how, style, pixels, picture.PixelWidth, picture.PixelHeight);
        view.Paint();
        Answers(false);
        return true;
    }

    /// <summary>The app is open: the window closes when its entrance ends, and before if the audio device stalled.</summary>
    async Task GoneAsync()
    {
        while (!closed && view.Departing && sound.Entrance is not null && departing.Elapsed < TimeSpan.FromSeconds(4)) await Task.Delay(25);
        if (closed) return;
        view.Run(false);
        AppWindow.Hide();
        await sound.DrainAsync(TimeSpan.FromSeconds(4) - departing.Elapsed);
        if (!closed) Close();
    }

    /// <summary>The app did not open: the window is here again, as it was.</summary>
    void Return()
    {
        leaving = false;
        view.Stay();
        Answers(true);
        if (style.Track is { } track) _ = sound.PlayAsync(track);
    }

    /// <summary>Whether the window answers. When it does not, it is only a drawing over the app that opens, and lets clicks through.</summary>
    void Answers(bool on)
    {
        desk.Visibility = platter.Visibility = pads.Visibility = on ? Visibility.Visible : Visibility.Collapsed;
        ShapedWindow.Ghost(this, !on);
    }

    // ---------- Controls ----------

    bool Contrast => access.HighContrast;

    static Color Of(uint color, double alpha = 1) => Color.FromArgb((byte)(255 * alpha), (byte)(color >> 16), (byte)(color >> 8), (byte)color);

    static SolidColorBrush Ink(uint color, double alpha = 1) => new(Of(color, alpha));

    void Repaint()
    {
        painted = Contrast;
        var dark = Luminance(style.Look.Paper) < 0.3;
        root.RequestedTheme = Contrast ? ElementTheme.Default : dark ? ElementTheme.Dark : ElementTheme.Light;
        // In high contrast the page is a sheet of the system over the drawing: every color of a control is Windows'.
        page.Background = Contrast ? (Brush)Application.Current.Resources["SystemControlBackgroundAltHighBrush"] : null;
        page.Padding = new Thickness(Contrast ? 8 : 0);
        Buttons();
        if (progressWords is not null) progressWords();
        else if (installing is null && !settling) again();
    }

    static double Luminance(uint color)
    {
        static double Linear(uint value) { var x = (value & 255) / 255.0; return x <= 0.04045 ? x / 12.92 : Math.Pow((x + 0.055) / 1.055, 2.4); }
        return 0.2126 * Linear(color >> 16) + 0.7152 * Linear(color >> 8) + 0.0722 * Linear(color);
    }

    // Translate the page in place. Never restart the scene, track, installer, timer or an outstanding operation.
    void SwitchLanguage()
    {
        if (changing || opening || leaving || closed || (installing is not null && progressWords is null)) return;
        var next = spec.Translate(spec.Speaks == StageLanguage.Es ? StageLanguage.En : StageLanguage.Es);
        if (ReferenceEquals(next, spec)) return;
        spec = next;
        style = spec.Styles.First(s => s.Id == style.Id);
        action = action with { Language = spec.Speaks };
        root.Language = spec.Speaks.Culture().Name;
        Names();
        Repaint();
        languageButton?.Focus(FocusState.Programmatic);
    }

    void Buttons()
    {
        buttons.Children.Clear();
        var mute = muted ? L("Activar el sonido", "Turn the sound on") : L("Silenciar", "Mute");
        buttons.Children.Add(Small(muted ? "\uE74F" : "\uE767", mute, () =>
        {
            muted = !muted;
            view.Platter.Start();
            _ = sound.TurnAsync(!muted);
            Buttons();
            ((Control)buttons.Children[0]).Focus(FocusState.Programmatic);
        }));
        buttons.Children.Add(Small("\uE921", L("Minimizar", "Minimize"), () => ShapedWindow.Minimize(this)));
        buttons.Children.Add(Small("\uE8BB", L("Cerrar", "Close"), Leave, close: true));
        if (spec.LanguagePicker is { } picker)
        {
            if (languageButton is not null) desk.Children.Remove(languageButton);
            languageButton = Small("", L("Cambiar a inglés", "Switch to Spanish"), SwitchLanguage);
            languageButton.Content = L("EN", "ES");
            Canvas.SetLeft(languageButton, picker.At.X);
            Canvas.SetTop(languageButton, picker.At.Y);
            desk.Children.Add(languageButton);
        }
    }

    Button Small(string glyph, string name, Action action, bool close = false)
    {
        var button = new Button
        {
            Content = new FontIcon { Glyph = glyph, FontSize = glyph is "\uE921" or "\uE8BB" ? 10 : 14 },
            Width = 38, Height = 32, Padding = new Thickness(0), BorderThickness = new Thickness(0), CornerRadius = new CornerRadius(4),
        };
        if (!Contrast)
        {
            var ink = style.Look.Buttons ?? style.Look.Ink;
            Tint(button, "Button", 0, 0, ink, ink, close ? 0xC42B1C : ink, close ? 1 : 0.14, close ? 0xFFFFFF : ink);
            button.Background = Ink(0, 0);
        }
        AutomationProperties.SetName(button, name);
        ToolTipService.SetToolTip(button, name);
        button.Click += (_, _) => { if (!leaving) action(); };
        return button;
    }

    /// <summary>The colors of a control in each of its states, by the names its Windows template reads.</summary>
    static void Tint(Control control, string prefix, uint back, double backAlpha, uint ink, uint line, uint over, double overAlpha, uint? inkOver = null)
    {
        void Set(string key, Brush brush) => control.Resources[prefix + key] = brush;
        Set("Background", Ink(back, backAlpha));
        Set("BackgroundPointerOver", Ink(over, overAlpha));
        Set("BackgroundPressed", Ink(over, overAlpha * 0.75));
        Set("Foreground", Ink(ink));
        Set("ForegroundPointerOver", Ink(inkOver ?? ink));
        Set("ForegroundPressed", Ink(inkOver ?? ink, 0.85));
        Set("BorderBrush", Ink(line));
        Set("BorderBrushPointerOver", Ink(line));
        Set("BorderBrushPressed", Ink(line));
        control.Foreground = Ink(ink);
        control.BorderBrush = Ink(line);
    }

    TextBlock Text(string text, double? size = null, bool strong = false) => new()
    {
        Text = text, TextWrapping = TextWrapping.Wrap, FontSize = size ?? style.Look.BodySize, FontFamily = new(style.Look.BodyFont),
        FontWeight = strong ? FontWeights.SemiBold : FontWeights.Normal, Foreground = Contrast ? null : Ink(style.Look.Ink),
        TextAlignment = spec.Centered ? TextAlignment.Center : TextAlignment.Left,
    };

    TextBlock Heading(string text, double? size = null)
    {
        var block = Text(text, size ?? style.Look.TitleSize);
        block.FontFamily = new(style.Look.TitleFont);
        block.FontWeight = new(style.Look.TitleWeight);
        block.LineStackingStrategy = LineStackingStrategy.BlockLineHeight;
        block.LineHeight = Math.Round(block.FontSize * 1.16);
        AutomationProperties.SetHeadingLevel(block, AutomationHeadingLevel.Level1);
        return block;
    }

    /// <summary>A button of the page. It sinks when pressed and says it is there when the pointer arrives.</summary>
    Button Act(string text, Action action, bool main = false, string? key = null)
    {
        var look = style.Look;
        var button = new Button
        {
            Content = text, MinHeight = 42, MinWidth = 96, Padding = new Thickness(18, 0, 18, 1), CornerRadius = new CornerRadius(look.Radius),
            FontFamily = new(look.BodyFont), FontSize = look.BodySize + 1, FontWeight = FontWeights.SemiBold, BorderThickness = new Thickness(main ? 1 : 1.5),
        };
        if (key is not null) button.AccessKey = key;
        if (!Contrast)
        {
            if (main)
            {
                Tint(button, "Button", look.Go.Top, 1, look.Go.Text, look.Go.Bottom, look.Go.Top, 1);
                Brush Fade(double light) => new LinearGradientBrush
                {
                    StartPoint = new(0, 0), EndPoint = new(0, 1),
                    GradientStops = { new GradientStop { Color = Lit(look.Go.Top, light), Offset = 0 }, new GradientStop { Color = Lit(look.Go.Bottom, light), Offset = 1 } },
                };
                (button.Resources["ButtonBackground"], button.Resources["ButtonBackgroundPointerOver"], button.Resources["ButtonBackgroundPressed"]) = (Fade(0), Fade(0.14), Fade(-0.12));
                button.Background = Fade(0);
                button.Shadow = new ThemeShadow();
                button.Translation = new(0, 0, 14);
            }
            else
            {
                Tint(button, "Button", look.Ink, 0.03, look.Ink, look.Line, look.Ink, 0.12);
                button.Background = Ink(look.Ink, 0.03);
            }
        }
        Alive(button);
        button.Click += (_, _) => { if (!leaving) action(); };
        return button;
    }

    static Color Lit(uint color, double light)
    {
        byte One(uint value) => (byte)Math.Clamp((value & 255) + 255 * light, 0, 255);
        return Color.FromArgb(255, One(color >> 16), One(color >> 8), One(color));
    }

    void Alive(FrameworkElement element, UIElement? picture = null)
    {
        element.PointerEntered += (_, _) => { Effect("hover"); if (picture is not null && view.Moves) picture.Scale = new(1.12f); };
        element.PointerExited += (_, _) => { if (picture is not null) picture.Scale = Vector3.One; };
        if (!view.Moves) return;
        element.TranslationTransition = new Vector3Transition { Duration = TimeSpan.FromMilliseconds(90) };
        var rest = element.Translation;
        element.AddHandler(UIElement.PointerPressedEvent, new Microsoft.UI.Xaml.Input.PointerEventHandler((_, _) => element.Translation = rest + new Vector3(0, 2, 0)), true);
        element.AddHandler(UIElement.PointerReleasedEvent, new Microsoft.UI.Xaml.Input.PointerEventHandler((_, _) => element.Translation = rest), true);
        element.PointerCaptureLost += (_, _) => element.Translation = rest;
    }

    ToggleButton Choice(StageStyle one)
    {
        var look = style.Look;
        var picture = new Image { Source = new BitmapImage(new Uri(one.Picture)), Width = 34, Height = 34, CenterPoint = new(17, 17, 0), ScaleTransition = new Vector3Transition { Duration = TimeSpan.FromMilliseconds(160) } };
        AutomationProperties.SetAccessibilityView(picture, AccessibilityView.Raw);
        var label = Text(one.Label, look.BodySize + 0.5, strong: true);
        label.VerticalAlignment = VerticalAlignment.Center;
        label.ClearValue(TextBlock.ForegroundProperty);
        var on = one == style;
        var button = new ToggleButton
        {
            IsChecked = on, HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Left, MinHeight = 50,
            Padding = new Thickness(10, 6, 10, 6), CornerRadius = new CornerRadius(look.Radius), BorderThickness = new Thickness(on ? 2 : 1.5),
            Content = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10, Children = { picture, label } },
        };
        if (!Contrast)
        {
            Tint(button, "ToggleButton", look.Ink, 0.03, look.Ink, look.Line, look.Ink, 0.1);
            foreach (var state in new[] { "Checked", "CheckedPointerOver", "CheckedPressed" })
            {
                button.Resources["ToggleButtonBackground" + state] = Ink(look.Selected);
                button.Resources["ToggleButtonForeground" + state] = Ink(look.Ink);
                button.Resources["ToggleButtonBorderBrush" + state] = Ink(look.Accent);
            }
        }
        AutomationProperties.SetName(button, one.Label);
        Alive(button, picture);
        button.Click += (_, _) =>
        {
            if (one == style) { button.IsChecked = true; Effect("select"); return; }
            Change(one);
        };
        return button;
    }

    void Page(UIElement[] content, UIElement? left, params Button[] acts)
    {
        var grid = new Grid { RowSpacing = 8 };
        grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        var column = new StackPanel();
        foreach (var element in content) column.Children.Add(element);
        // Text enlarged in Windows may not fit the drawing: the page scrolls and the buttons stay.
        grid.Children.Add(new ScrollViewer { Content = column, VerticalScrollBarVisibility = ScrollBarVisibility.Auto, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled });
        var foot = new Grid();
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10, HorizontalAlignment = spec.Centered ? HorizontalAlignment.Center : HorizontalAlignment.Right };
        if (left is not null) (spec.Centered ? row : (Panel)foot).Children.Add(left);
        if (corner is not null) desk.Children.Remove(corner);
        corner = null;
        if (spec.Main is { } place && !Contrast)
        {
            corner = acts[^1];
            Corner(corner, place);
            desk.Children.Add(corner);
        }
        foreach (var act in acts) if (act != corner) row.Children.Add(act);
        foot.Children.Add(row);
        // Room for the shadow of the main button.
        foot.Padding = new Thickness(0, 0, 2, 4);
        Grid.SetRow(foot, 1);
        grid.Children.Add(foot);
        page.Child = grid;
        acts[^1].Loaded += (_, _) => acts[^1].Focus(FocusState.Programmatic);
    }

    /// <summary>The main button in its own place of the drawing: the glyph over the word.</summary>
    void Corner(Button button, Rect place)
    {
        var word = (string)button.Content;
        var glyph = view.Frame.Step == StageStep.Installing ? "\uE71A" : word == L("Cerrar", "Close") ? "\uE73E" : "\uE768";
        AutomationProperties.SetName(button, word);
        button.Content = new StackPanel
        {
            Spacing = 6,
            Children =
            {
                new FontIcon { Glyph = glyph, FontSize = 40 },
                new TextBlock { Text = word, TextWrapping = TextWrapping.Wrap, TextAlignment = TextAlignment.Center, HorizontalAlignment = HorizontalAlignment.Center },
            },
        };
        (button.Width, button.Height, button.Padding) = (place.Width, place.Height, new Thickness(6));
        Canvas.SetLeft(button, place.X);
        Canvas.SetTop(button, place.Y);
    }

    /// <summary>Says <paramref name="text"/> through Narrator without moving the focus.</summary>
    void Say(string text)
    {
        status.Text = text;
        FrameworkElementAutomationPeer.FromElement(status)?.RaiseAutomationEvent(AutomationEvents.LiveRegionChanged);
    }

    // ---------- Pages ----------

    StageWelcome InitialAction(out string? installed, out InstalledPackage[] former)
    {
        installed = package is null || problem is not null ? null : PackageInstaller.InstalledVersion(spec.Identity, package.Publisher);
        var upgrade = package?.Upgrade(installed) ?? PackageUpgrade.New;
        former = package is null || problem is not null || upgrade == PackageUpgrade.Older ? [] : StageSetup.Replaced(package, spec);
        return new(upgrade, spec.Speaks, former.Length);
    }

    void Welcome()
    {
        again = Welcome;
        (view.Frame.Step, view.Progress) = (StageStep.Welcome, 0);
        sound.Energy = 0;
        home = true;
        if (problem is not null) { Refused(); return; }
        action = InitialAction(out var installed, out replaced);
        Names();
        var upgrade = action.Upgrade;
        offered = StageShortcut.Offers(spec.Shortcut, upgrade, replaced.Length);
        // What stands in the way of installing does not matter when there is nothing to install.
        if (wait is not null && !action.Opens) { Waiting(wait); return; }
        var version = package is null ? L("Demostración: no instala nada", "Demonstration: it installs nothing") : upgrade switch
        {
            PackageUpgrade.Newer => L($"{package.Version}, la nueva; tienes la {installed}", $"{package.Version}, the new one; you have {installed}"),
            PackageUpgrade.Same when replaced is [var one, ..] => L($"{package.Version}, la que ya tienes; quita tu {one.Label} {one.Version}", $"{package.Version}, the one you have; it removes your {one.Label} {one.Version}"),
            PackageUpgrade.Same => L($"{package.Version}, la que ya tienes: Windows no la repite", $"{package.Version}, the one you have: Windows does not repeat it"),
            PackageUpgrade.Older => L($"{package.Version}, más vieja que tu {installed}: Windows no la instala", $"{package.Version}, older than your {installed}: Windows does not install it"),
            _ when replaced is [var one, ..] => L($"{package.Version}, la nueva; quita tu {one.Label} {one.Version}", $"{package.Version}, the new one; it removes your {one.Label} {one.Version}"),
            _ => $"{package.Version}, {package.SizeIn(spec.Speaks)}",
        };
        var title = Heading(action.Opens ? L($"Ya tienes {style.AppName}", $"You already have {style.AppName}") : $"{action.Verb} {style.AppName}");
        if (!spec.Centered) title.Margin = new Thickness(0, 0, 120, 0);
        var what = Text(spec.What);
        what.Margin = new Thickness(0, 5, 0, 7);
        var facts = new StackPanel { Spacing = 3 };
        foreach (var (label, text) in (action.Opens ? Array.Empty<(string, string)>() : spec.Facts).Prepend((VersionLabel, version))) facts.Children.Add(Fact(label, text));
        var ask = spec.Question ?? L("¿Cómo quieres que arranque?", "How should it start?");
        var question = Text(ask, strong: true);
        question.Margin = new Thickness(0, 9, 0, 5);
        var choices = new Grid { ColumnSpacing = 10 };
        foreach (var (one, i) in spec.Styles.Select((s, i) => (s, i)))
        {
            choices.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            var choice = Choice(one);
            Grid.SetColumn(choice, i);
            choices.Children.Add(choice);
        }
        AutomationProperties.SetName(choices, ask);
        var details = Act(L("Detalles", "Details"), () => { }, key: "D");
        details.MinWidth = 0;
        details.Flyout = Details();
        details.HorizontalAlignment = HorizontalAlignment.Left;
        details.Click += (_, _) => Effect("select");
        if (action.Opens)
        {
            // Nothing starts from here, so there is no style to choose either.
            Page([title, what, facts], details, Act(L("Ahora no", "Not now"), Leave, key: "C"),
                Act(action.Button, () => _ = StartAsync(), main: true, key: L("A", "O")));
            Say($"{title.Text}. {version}");
            return;
        }
        Page([title, what, facts, question, choices, .. offered ? [Shortcut()] : Array.Empty<UIElement>()], details, Act(L("Ahora no", "Not now"), Leave, key: "C"),
            Act(arguments.Demo ? L("Ver la demostración", "See the demonstration") : action.Button, () => _ = InstallAsync(), main: true, key: upgrade == PackageUpgrade.Newer ? L("A", "U") : "I"));
        Say($"{Title}. {version}");
    }

    string VersionLabel => L("Versión", "Version");

    /// <summary>Off until the person ticks it. A demonstration shows it and creates nothing.</summary>
    CheckBox Shortcut()
    {
        var look = style.Look;
        var words = Text(L("Crear un acceso directo en el escritorio", "Create a desktop shortcut"));
        words.ClearValue(TextBlock.ForegroundProperty);
        var box = new CheckBox
        {
            Content = words, IsChecked = desktop, AccessKey = L("E", "S"), Margin = new Thickness(0, 6, 0, 0), MinWidth = 0,
            HorizontalAlignment = spec.Centered ? HorizontalAlignment.Center : HorizontalAlignment.Left,
        };
        if (!Contrast)
        {
            foreach (var state in new[] { "", "PointerOver", "Pressed", "Disabled" })
            {
                box.Resources["CheckBoxForegroundUnchecked" + state] = box.Resources["CheckBoxForegroundChecked" + state] = Ink(look.Ink);
                box.Resources["CheckBoxCheckBackgroundStrokeUnchecked" + state] = Ink(look.Ink, 0.7);
                box.Resources["CheckBoxCheckBackgroundFillChecked" + state] = box.Resources["CheckBoxCheckBackgroundStrokeChecked" + state] = Ink(look.Accent);
                box.Resources["CheckBoxCheckGlyphForegroundChecked" + state] = Ink(look.Paper);
            }
        }
        AutomationProperties.SetName(box, words.Text);
        box.Click += (_, _) => { desktop = box.IsChecked == true; Effect("select"); };
        return box;
    }

    FrameworkElement Fact(string label, string text)
    {
        if (spec.Centered) return Text(package is null && label == VersionLabel ? text : $"{label}: {text}");
        var row = new Grid { ColumnSpacing = 12 };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(84) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        row.Children.Add(Text(label, strong: true));
        var value = Text(text);
        Grid.SetColumn(value, 1);
        row.Children.Add(value);
        return row;
    }

    Flyout Details()
    {
        var column = new StackPanel { Spacing = 10, Width = 380 };
        var rows = spec.Details.ToList();
        if (package is not null) rows.Insert(0, (L("Paquete", "Package"), $"{package.Name}, {package.Architecture}, {package.SizeIn(spec.Speaks)}, {L("firmado por", "signed by")} {package.Publisher}."));
        if (replaced.Length > 0)
        {
            var gone = string.Join(L(" y ", " and "), replaced.Select(p => $"{p.Label} {p.Version}"));
            rows.Insert(1, (L("Qué quita", "What it removes"), L($"Al terminar, {gone}. Tus datos se quedan. Los permisos y el inicio con Windows que le habías dado se eligen otra vez.",
                $"At the end, {gone}. Your data stays. The permissions and the start with Windows you had given it are chosen again.")));
        }
        foreach (var (label, text) in rows)
        {
            var one = new StackPanel { Spacing = 1 };
            one.Children.Add(new TextBlock { Text = label, FontWeight = FontWeights.SemiBold });
            one.Children.Add(new TextBlock { Text = text, TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true });
            column.Children.Add(one);
        }
        return new Flyout { Content = new ScrollViewer { Content = column, MaxHeight = 420 }, Placement = FlyoutPlacementMode.Top, ShouldConstrainToRootBounds = false };
    }

    // ---------- What stands in the way ----------

    bool Asks => !action.Opens && spec.Before is not null && problem is null && arguments.Package is not null;

    Task<StageWait?> AskAsync() => Asks ? Task.Run(() => spec.Before!(arguments.Package!)) : Task.FromResult<StageWait?>(null);

    async Task LookAsync()
    {
        if (!home || asking || changing || !Asks || installing is not null || leaving) return;
        asking = true;
        var found = await AskAsync();
        asking = false;
        // Meanwhile it could have started to install: then Windows says.
        if (home && !closed && !changing && installing is null && !leaving) Turn(found);
    }

    void Turn(StageWait? found)
    {
        if (found == wait) return;
        if (found?.Title != wait?.Title) failure = null;
        wait = found;
        if (!action.Opens) Welcome();
    }

    void Waiting(StageWait one)
    {
        List<UIElement> content = [Heading(one.Title), Text(one.Text)];
        if (failure is not null) content.Add(Text(failure, strong: true));
        foreach (var line in content.Skip(1)) ((FrameworkElement)line).Margin = new Thickness(0, 8, 0, 0);
        var leave = Act(L("Ahora no", "Not now"), Leave, key: "C");
        if (one.Act is { } act) Page([.. content], null, leave, Act(act.Label, () => _ = SolveAsync(act), main: true));
        else Page([.. content], null, leave);
        Say($"{one.Title}. {failure ?? one.Text}");
    }

    async Task SolveAsync(StageWaitAct act)
    {
        if (asking || !home || installing is not null) return;
        asking = true;
        failure = null;
        Effect("select");
        again = () => Page([Heading(act.Title), Text(act.Text)], null, Act(L("Ahora no", "Not now"), Leave, key: "C"));
        again();
        Say($"{act.Title}. {act.Text}");
        failure = await Task.Run(act.Run);
        var found = await AskAsync();
        asking = false;
        if (closed) return;
        // Solved, or another thing stands in the way now: why this one failed is no longer news.
        if (found?.Act?.Label != act.Label) failure = null;
        wait = found;
        Welcome();
    }

    void Refused()
    {
        var title = L("No puedo empezar", "I cannot start");
        Page([Heading(title), Text(problem!)], null, Act(L("Cerrar", "Close"), Close, main: true));
        Say($"{title}. {problem}");
    }

    async Task InstallAsync()
    {
        if (installing is not null || settling || action.Opens || leaving || changing || closed) return;
        // Show a changed action or cleanup before taking it, even if another installer just finished.
        if (InitialAction(out _, out var former) != action || !former.SequenceEqual(replaced)) { Welcome(); return; }
        _ = ReadyAsync();
        using var source = installing = new CancellationTokenSource();
        // Something could have opened since the last look.
        if (await AskAsync() is { } found)
        {
            installing = null;
            if (!closed) (wait, failure) = (found, null);
            if (!closed) Welcome();
            return;
        }
        if (closed) return;
        if (source.IsCancellationRequested)
        {
            installing = null;
            Welcome();
            return;
        }
        home = false;
        (view.Frame.Step, view.Progress) = (StageStep.Installing, 0);
        view.Platter.Start();
        sound.Energy = 1;
        Effect("start");
        var checking = false;
        string Note() => settling ? L("Termino.", "Finishing.")
            : source.IsCancellationRequested ? L("Cancelando. Windows deshace lo que llevaba.", "Cancelling. Windows undoes what it had done.")
            : checking ? L("Reviso el paquete antes de instalarlo. Puede tardar hasta un minuto.", "I check the package before installing it. It may take up to a minute.")
            : arguments.Demo ? L("Demostración: no se escribe nada en tu equipo.", "Demonstration: nothing is written on your PC.")
            : L("Si cancelas, Windows deshace lo que llevaba.", "If you cancel, Windows undoes what it had done.");
        (TextBlock Percent, ProgressBar Bar, TextBlock Note, Button Cancel) ProgressPage()
        {
            var now = (int)Math.Round(view.Progress * 100);
            var number = Heading($"{now} %", 60);
            var text = Text(Note());
            text.Margin = new Thickness(0, 6, 0, 0);
            var button = Act(L("Cancelar", "Cancel"), source.Cancel, key: "C");
            button.IsEnabled = !settling && !source.IsCancellationRequested;
            var meter = new ProgressBar { Maximum = 100, Value = now, Height = 6, Margin = new Thickness(0, 8, 0, 10) };
            if (!Contrast) (meter.Foreground, meter.Background) = (Ink(style.Look.Accent), Ink(style.Look.Ink, 0.16));
            AutomationProperties.SetName(meter, L("Avance", "Progress"));
            var title = $"{L("Instalando", "Installing")} {style.AppName}";
            Page([Heading(title), number, meter, Text(spec.Doing), text], null, button);
            Say($"{title}.");
            return (number, meter, text, button);
        }
        var (percent, bar, note, cancel) = ProgressPage();
        progressWords = () => (percent, bar, note, cancel) = ProgressPage();
        var (tick, quarter) = (0, 0);
        // Windows may take less than a second: the scene rises with the music, in eight beats, and never ahead of Windows.
        var (real, away, least, begun) = (0.0, false, StagePace.Least(view.Moves, style.Track?.Beat), Stopwatch.StartNew());
        void Rise()
        {
            if (away || closed || source.IsCancellationRequested) return;
            view.Progress = StagePace.Shown(real, begun.Elapsed.TotalSeconds, least);
            var now = (int)Math.Round(view.Progress * 100);
            percent.Text = $"{now} %";
            bar.Value = now;
            if (now / 10 > tick && now < 100) { tick = now / 10; Effect("tick", tick); }
            if (now / 25 > quarter && now < 100) { quarter = now / 25; Say($"{quarter * 25} {L("por ciento", "percent")}"); }
        }
        var rising = DispatcherQueue.CreateTimer();
        rising.Interval = TimeSpan.FromMilliseconds(30);
        rising.Tick += (_, _) => Rise();
        rising.Start();
        var progress = new Progress<double>(value => { real = Math.Max(real, value); Rise(); });
        using var told = source.Token.Register(() => DispatcherQueue.TryEnqueue(() => { cancel.IsEnabled = false; note.Text = L("Cancelando. Windows deshace lo que llevaba.", "Cancelling. Windows undoes what it had done."); }));
        InstallResult result;
        if (arguments.Package is null)
        {
            try
            {
                for (var i = 1; i <= 90; i++) { await Task.Delay(100, source.Token); ((IProgress<double>)progress).Report(i / 90.0); }
                result = new(InstallerExit.Installed, "");
            }
            catch (OperationCanceledException) { result = new(InstallerExit.Cancelled, ""); }
        }
        else
        {
            if (!ready.IsCompleted)
            {
                checking = true;
                note.Text = Note();
                Say(note.Text);
                await Task.WhenAny(ready, Task.Delay(Timeout.Infinite, source.Token));
                checking = false;
                note.Text = Note();
            }
            if (source.IsCancellationRequested) result = new(InstallerExit.Cancelled, InstallerTexts.CancelledIn(spec.Voice));
            else if (await ready is { } broken) result = new(InstallerExit.Failed, broken);
            else result = await PackageInstaller.InstallAsync(arguments.Package, spec.Voice, progress, source.Token);
        }
        var message = result.Message;
        (StageWait? Left, string? Why) rest = default;
        if (result.Code == InstallerExit.Installed && arguments.Package is not null)
        {
            // Windows is done: nothing to cancel any more, and closing leaves the app installed.
            (installing, settling, real) = (null, true, 1);
            (cancel.IsEnabled, note.Text) = (false, L("Termino.", "Finishing."));
            if (offered && desktop && await PackageInstaller.ShortcutAsync(spec.Identity, package!.Publisher, StageShortcut.FileName(spec.Shortcut!.Name ?? spec.Voice.AppName), spec.Speaks) is { } none)
                message += $" {none}";
            if (spec.After is { } after) rest = await Task.Run(() => StageWait.Settle(after, act => DispatcherQueue.TryEnqueue(() => { (away, settling) = (true, false); if (!closed) Working(act); })));
            try { spec.Keep?.Invoke(style); }
            catch (Exception error) when (error is IOException or UnauthorizedAccessException) { message += L(" No pude guardar el estilo: elígelo en Ajustes.", " I could not keep the style: choose it in Settings."); }
            while (!away && !closed && begun.Elapsed.TotalSeconds < least) await Task.Delay(30);
        }
        progressWords = null;
        rising.Stop();
        // A percentage that Windows sent may still be on its way.
        away = true;
        (installing, settling) = (null, false);
        if (!closed) Finish(result with { Message = message }, rest.Left, rest.Why);
    }

    Task<StageWait?> LeftAsync() => spec.After is { } after ? Task.Run(after) : Task.FromResult<StageWait?>(null);

    void Working(StageWaitAct act)
    {
        progressWords = null;
        again = () => Page([Heading(act.Title), Text(act.Text)], null, Act(L("Cerrar", "Close"), Close));
        again();
        Say($"{act.Title}. {act.Text}");
    }

    /// <summary>Does what the last page offered, says why it could not, and offers what is still left.</summary>
    async Task ClearAsync(InstallResult result, StageWaitAct act)
    {
        if (opening || leaving || closed) return;
        opening = true;
        Effect("select");
        Working(act);
        var why = await Task.Run(act.Run);
        var left = await LeftAsync();
        opening = false;
        if (!closed) Finish(result, left, left is null ? null : why);
    }

    /// <param name="left">What is still offered after installing (<see cref="StageSpec.After"/>).</param>
    /// <param name="why">Why its act could not do it.</param>
    void Finish(InstallResult result, StageWait? left = null, string? why = null)
    {
        again = () => Finish(result, left, why);
        home = false;
        var ok = result.Code == InstallerExit.Installed;
        if (view.Frame.Step == StageStep.Installing)
        {
            Effect(ok ? "done" : "back");
            if (ok) view.Burst();
            view.Platter.Start();
        }
        (view.Frame.Step, view.Progress) = ok ? (StageStep.Done, 1) : (StageStep.Welcome, 0);
        sound.Energy = ok ? 1 : 0;
        var title = ok ? $"{style.AppName} {style.Ready ?? L("está listo", "is ready")}" : result.Code == InstallerExit.Cancelled ? L("Cancelado", "Cancelled") : L("No se pudo instalar", "It could not be installed");
        var message = result.DeploymentDetail is { } detail ? InstallerTexts.Explain(result.HResult, detail, spec.Voice)
            : action.Message(spec.Voice, result.Code, result.Message, arguments.Package is null);
        var body = new List<UIElement> { Heading(title), Text(message) };
        if (left is not null) body.Add(Text($"{left.Title}. {left.Text}"));
        if (why is not null) body.Add(Text(why, strong: true));
        if (ok && left is null && spec.Keep is not null) body.Add(Text(
            (arguments.Demo ? L($"Abriría con el estilo {style.Label}.", $"It would open in the {style.Label} style.") : L($"Abre con el estilo {style.Label}.", $"It opens in the {style.Label} style."))
            + " " + (spec.Later ?? L("Lo cambias cuando quieras en Ajustes.", "Change it any time in Settings."))));
        foreach (var line in body.Skip(1)) ((FrameworkElement)line).Margin = new Thickness(0, 8, 0, 0);
        Say(left is null ? $"{title}. {message}" : $"{title}. {why ?? $"{message} {left.Title}. {left.Text}"}");
        if (!ok && arguments.Package is { } path && InstallerTexts.Untrusted(result.HResult) && InstallerTexts.CertificateBeside(path, spec.Voice) is { } certificate)
        {
            var trust = Text(L($"Puedo agregar {Path.GetFileName(certificate)}, el certificado de desarrollo que viene junto al paquete, a las personas de confianza de este equipo. Es el único paso que necesita administrador: Windows te lo pregunta.",
                $"I can add {Path.GetFileName(certificate)}, the development certificate that comes with the package, to the trusted people of this PC. It is the only step that needs an administrator: Windows asks you."));
            trust.Margin = new Thickness(0, 8, 0, 0);
            Page([.. body, trust], null, Act(L("Cerrar", "Close"), Close), Act(L("Confiar e instalar", "Trust and install"), () => _ = TrustAsync(certificate), main: true));
        }
        else if (ok && arguments.Package is not null)
        {
            var open = Act(action.Open(style.AppName, style.Open), () => _ = StartAsync(), main: true);
            if (left?.Act is { } act) Page([.. body], null, Act(L("Cerrar", "Close"), Close), Act(act.Label, () => _ = ClearAsync(result, act)), open);
            else Page([.. body], null, Act(L("Cerrar", "Close"), Close), open);
        }
        else
        {
            var last = ok ? Act(action.Open(style.AppName, style.Open), () => _ = StartAsync(), main: true)
                : Act(L("Cerrar", "Close"), Close, main: true);
            Page([.. body], null, Act(L("Volver", "Back"), () => { Effect("select"); Welcome(); }), last);
        }
    }

    async Task TrustAsync(string certificate)
    {
        if (await PackageInstaller.TrustAsync(certificate)) await InstallAsync();
        else Finish(new(InstallerExit.Failed, L("No se agregó el certificado: Windows no dio el permiso de administrador. No cambió nada; puedes intentarlo otra vez.",
            "The certificate was not added: Windows did not give administrator permission. Nothing changed; you can try again.")));
    }

    async Task StartAsync()
    {
        if (opening || leaving || closed) return;
        if (home && action.Opens && InitialAction(out _, out _) != action) { Welcome(); return; }
        opening = true;
        var departs = await DepartAsync();
        // Closed meanwhile: the person no longer wants it.
        if (closed) return;
        if (!departs) Effect("select");
        // A demonstration previews the same departure without ever invoking the launcher.
        var opened = arguments.Package is null || await PackageInstaller.OpenAsync(spec.Identity, package?.Publisher);
        opening = false;
        if (closed) return;
        if (opened && departs) await GoneAsync();
        else if (opened) await EnterAppAsync();
        else
        {
            if (departs) Return();
            var why = L($"No pude abrir {spec.Voice.AppName} desde aquí. Está en Inicio.", $"I could not open {spec.Voice.AppName} from here. It is in Start.");
            Unopened(why, again);
            Say(why);
        }
    }

    /// <summary>The app did not open: said on a page of its own, since the button that offered it did nothing the person can see.</summary>
    /// <param name="back">The page that offered to open it.</param>
    void Unopened(string why, Action back)
    {
        again = () => Unopened(why, back);
        home = false;
        Page([Heading(L("No se abrió", "It did not open")), Text(why)], null, Act(L("Volver", "Back"), () => { Effect("select"); back(); }), Act(L("Cerrar", "Close"), Close, main: true));
    }
}
