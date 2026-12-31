using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Nu9ve.Format;
using Nu9ve.Theme;
using Nu9ve.WinUI.Controls;
using Windows.System;
using DispatcherQueuePriority = Microsoft.UI.Dispatching.DispatcherQueuePriority;

namespace Nu9ve.WinUI.Appearance;

// nu9ve-theme-v1 §4 · par de AppearanceSettingsView (swift/Sources/Nu9veAppearanceUI). Divergencia Windows: el color se
// aplica al soltar, con muestra en vivo, porque cambiarlo guarda y repinta todas las ventanas.
/// <summary>
/// Ajustes → Apariencia, the same in every app, without a scroll viewer or a window: skin, period, color, mode, contrast,
/// texture, typography, sounds, icon, the app's options and Restablecer, each only if the app offers it
/// (<see cref="AppearanceOptions"/>). It reads and writes <see cref="ThemeService"/>, and draws itself again when the theme
/// changes, with the focus where it was.
/// </summary>
/// <remarks>
/// <see cref="ThemePreferences.Roles"/> does not draw Contraste: an app offers it only if the roles it gives to
/// <see cref="ThemeService.Install"/> do. The app applies the icon (<see cref="AppIcon.Apply"/>) when the theme changes.
/// </remarks>
public sealed partial class NuAppearancePage : UserControl
{
    readonly AppearanceOptions options;
    readonly StackPanel column = new() { Spacing = 16 };
    /// <summary>What can hold the focus, by a name that survives a redraw.</summary>
    readonly Dictionary<string, FrameworkElement> places = [];
    ColorDraft draft;
    bool moving, waiting, rebuild;
    ThemePreferences? drawn;
    Action? refreshColor;
    int cardsIndex = -1;

    public NuAppearancePage(AppearanceOptions options)
    {
        this.options = options;
        IsTabStop = false;
        HorizontalContentAlignment = HorizontalAlignment.Stretch;
        Content = column;
        draft = ColorDraft.Of(Preferences.Seed);
        Loaded += (_, _) => { ThemeService.Current.Changed += OnTheme; Draw(); };
        Unloaded += (_, _) => ThemeService.Current.Changed -= OnTheme;
    }

    /// <summary>The sections of this page, for an app that shows Apariencia in several tabs. Null: all of them.</summary>
    public IReadOnlyCollection<AppearanceSection>? Only { get; init; }

    /// <summary>The image of each icon; without one its card shows the name.</summary>
    public Func<AppIconStyle, ImageSource?>? IconImage { get; init; }

    /// <summary>The rows of «Sonidos». It is called again every time the page is drawn, like <see cref="AppSection"/>.</summary>
    public Func<UIElement>? SoundsSection { get; init; }

    /// <summary>The app's domain options, with their own titles.</summary>
    public Func<UIElement>? AppSection { get; init; }

    /// <summary>The bar on the card of one of the app's own skins. Null from it: the one of the skin it borrows from.</summary>
    public Func<AppearanceSkin, ThemeRoles, UIElement?>? SkinStrip { get; init; }

    static ThemePreferences Preferences => ThemeService.Current.Preferences;

    static void Change(ThemePreferences next)
    {
        if (next != Preferences) ThemeService.Current.Update(next);
    }

    void OnTheme(bool structural)
    {
        rebuild |= structural;
        // After the control that changed it is done with its event, and never under a hand that moves a slider.
        if (waiting) return;
        waiting = true;
        DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Normal, () =>
        {
            waiting = false;
            if (moving || !IsLoaded) return;
            // Keep active controls and app-owned sections alive for a color-only edit.
            if (!rebuild && drawn is { } last && last.Base != Preferences.Base && (last with { Base = Preferences.Base }) == Preferences)
            {
                drawn = Preferences;
                draft = draft.Following(Preferences.Seed);
                refreshColor?.Invoke();
                if (places.TryGetValue("reset", out var item) && item is NuButton reset) reset.IsEnabled = Preferences != options.Defaults;
                if (cardsIndex >= 0) column.Children[cardsIndex] = Section(AppearanceSection.Skin);
                return;
            }
            Draw();
        });
    }

    // ----- Drawing -----

    void Draw()
    {
        waiting = false;
        var back = Focused();
        drawn = Preferences;
        rebuild = false;
        refreshColor = null;
        cardsIndex = -1;
        draft = draft.Following(Preferences.Seed);
        places.Clear();
        column.Children.Clear();
        foreach (var section in options.Sections(Preferences, SoundsSection is not null, AppSection is not null))
        {
            if (!(Only?.Contains(section) ?? true)) continue;
            if (section == AppearanceSection.Skin) cardsIndex = column.Children.Count;
            column.Children.Add(Section(section));
        }
        if (back is { } place) Focus(place);
    }

    UIElement Section(AppearanceSection section) => section switch
    {
        AppearanceSection.Skin => Titled(section, Skins()),
        AppearanceSection.Era => Titled(section,
            Segments("era", NuText.Section(section), [("original", NuText.EraTitle(ThemeEra.Original), null), ("tinted", NuText.EraTitle(ThemeEra.Tinted), null)],
                Preferences.Era.Id(), id => Preferences with { Era = ThemeEraInfo.FromId(id) ?? Preferences.Era }),
            Note(NuText.EraNote(Preferences.Era))),
        AppearanceSection.Color => Titled(section, Colors()),
        AppearanceSection.Mode => Titled(section, Mode()),
        AppearanceSection.Contrast => Titled(section,
            Segments("contrast", NuText.Section(section), [.. options.Contrasts.Select(each => (each.ToString(), NuText.ContrastTitle(each), (string?)null))],
                Preferences.Contrast.ToString(), id => Preferences with { Contrast = Enum.Parse<ThemeContrast>(id) })),
        AppearanceSection.Texture => Titled(section,
            Segments("texture", NuText.Section(section), [.. options.Textures.Select(id => (id, NuText.TextureTitle(id), (string?)null))],
                Preferences.Texture, id => Preferences with { Texture = id })),
        AppearanceSection.Typography => Titled(section,
            Segments("typography", NuText.Section(section), [.. options.Typographies.Select(id => (id, NuText.TypographyTitle(id), (string?)null))],
                Preferences.Typography, id => Preferences with { Typography = id })),
        AppearanceSection.Sounds => Titled(section, SoundsSection!()),
        AppearanceSection.Icon => Titled(section, Icons()),
        AppearanceSection.App => AppSection!(),
        _ => Reset(),
    };

    StackPanel Titled(AppearanceSection section, params UIElement?[] content) =>
        UI.Column(8, [UI.Text(NuText.Section(section), TextRole.Heading), options.Notes.TryGetValue(section, out var note) ? Note(note) : null, .. content]);

    static TextBlock Note(string text) => UI.Text(text, TextRole.Muted, 12);

    T Place<T>(string id, T element) where T : FrameworkElement
    {
        AutomationProperties.SetAutomationId(element, "appearance." + id);
        places[id] = element;
        return element;
    }

    NuSegments Segments(string id, string title, (string, string, string?)[] choices, string selected, Func<string, ThemePreferences> choose)
    {
        var segments = new NuSegments(title, choices, selected);
        segments.Chosen += (_, chosen) => Change(choose(chosen));
        return Place(id, segments);
    }

    // ----- Skin -----

    UIElement Skins()
    {
        if (!options.GroupsSkins) return Cards(options.Skins);
        var groups = UI.Column(10);
        foreach (var (part, skins) in options.SkinGroups) groups.Children.Add(UI.Column(6, UI.Text(NuText.PartTitle(part), TextRole.Label), Cards(skins)));
        return groups;
    }

    /// <summary>Each card as the window would be with that skin and everything else as it is now.</summary>
    NuWrap Cards(IReadOnlyList<AppearanceSkin> skins)
    {
        var cards = NuWrap.Of(10);
        foreach (var skin in skins)
        {
            var roles = ThemeService.Current.RolesFor(skin.On(Preferences));
            cards.Children.Add(Place("skin." + skin.Id, NuSkinCard.Create(skin.Name, skin.Summary, roles, skin.Id == Preferences.SkinId,
                () => Change(skin.On(Preferences)), skin.IsOwn ? SkinStrip?.Invoke(skin, roles) : null)));
        }
        return cards;
    }

    // ----- Color and mode -----

    UIElement Colors()
    {
        var theme = ThemeService.Current;
        var presets = NuWrap.Of(6);
        var refresh = new List<Action>();
        foreach (var preset in options.Presets)
        {
            var swatch = new Border
            {
                Width = 16, Height = 16, CornerRadius = new CornerRadius(Math.Min(4, theme.Roles.Skin.ControlRadius())), Background = ThemeService.NewBrush(preset.Preset.Color),
                BorderBrush = theme.Brush("line"), BorderThickness = new Thickness(1),
            };
            var chosen = Preferences.Seed.ToHex() == preset.Preset.Color.ToHex();
            var chip = new NuToggle { Content = UI.Row(6, swatch, new TextBlock { Text = preset.Title }), IsChecked = chosen };
            refresh.Add(() => chip.IsChecked = Preferences.Seed.ToHex() == preset.Preset.Color.ToHex());
            chip.Click += (_, _) =>
            {
                chip.IsChecked = true;
                Change(Preferences with { Base = preset.Preset.Color.ToHex() });
            };
            AutomationProperties.SetName(chip, preset.Label ?? preset.Title);
            ToolTipService.SetToolTip(chip, $"{preset.Label ?? preset.Title} · {preset.Preset.Hex}");
            presets.Children.Add(Place("color." + preset.Preset.Id, chip));
        }

        var sample = new Border
        {
            Width = 32, Height = 24, CornerRadius = new CornerRadius(theme.Roles.Skin.ControlRadius()), Background = ThemeService.NewBrush(draft.Color),
            BorderBrush = theme.Brush("line"), BorderThickness = new Thickness(1),
        };
        var shown = Preferences.Seed.ToHex();
        var hex = new TextBox { Text = shown, Width = 110, MaxLength = 7, FontFamily = new FontFamily("Cascadia Mono, Consolas"), IsSpellCheckEnabled = false };
        AutomationProperties.SetName(hex, NuText.HexColor);
        void Live()
        {
            sample.Background = ThemeService.NewBrush(draft.Color);
            hex.Text = shown = draft.Color.ToHex();
        }
        void Take()
        {
            if (hex.Text == shown) return;
            if (ThemeColor.FromHex(hex.Text.Trim()) is { } color) Change(Preferences with { Base = color.ToHex() });
            hex.Text = shown = Preferences.Seed.ToHex();
        }
        hex.KeyDown += (_, e) =>
        {
            if (e.Key != VirtualKey.Enter) return;
            e.Handled = true;
            Take();
        };
        hex.LostFocus += (_, _) => Take();

        var start = ColorDraft.Of(options.Defaults.Seed);
        NuSliderRow Channel(string id, string label, double scale, double minimum, string unit, Func<ColorDraft, double> get, Func<ColorDraft, double, ColorDraft> set)
        {
            var row = new NuSliderRow(new ParamSpec(id, label, minimum * scale, scale, 1, get(start) * scale, Unit: unit)) { Value = get(draft) * scale };
            refresh.Add(() => row.Value = get(draft) * scale);
            row.Moved += (_, value) => { draft = set(draft, value / scale); Live(); };
            row.Editing += (_, open) =>
            {
                moving = open;
                if (open) return;
                Change(Preferences with { Base = draft.Color.ToHex() });
                // What changed meanwhile (the system's mode) was left for now.
                if (rebuild || drawn != Preferences) OnTheme(false);
            };
            return Place(id, row);
        }
        refreshColor = () =>
        {
            Live();
            foreach (var update in refresh) update();
        };
        var label = UI.Text("Hex", TextRole.Muted, 13);
        label.Width = 104;
        AutomationProperties.SetAccessibilityView(label, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
        return UI.Column(8, presets,
            Channel("hue", NuText.Hue, 360, 0, "°", d => d.Hue, (d, v) => d with { Hue = v }),
            Channel("saturation", NuText.Saturation, 100, 0, "%", d => d.Saturation, (d, v) => d with { Saturation = v }),
            Channel("brightness", NuText.Brightness, 100, ColorDraft.MinimumValue, "%", d => d.Value, (d, v) => d with { Value = v }),
            UI.Row(8, label, Place("hex", hex), sample),
            theme.HighContrast ? Note(NuText.HighContrastNote) : null);
    }

    UIElement Mode()
    {
        var forced = options.ForcedDark(Preferences);
        var modes = Segments("mode", NuText.Section(AppearanceSection.Mode),
            [.. options.Modes.Select(each => (each.ToString(), NuText.ModeTitle(each), (string?)(each switch { ThemeMode.Light => "\uE706", ThemeMode.Dark => "\uE708", _ => "\uE7F4" })))],
            Preferences.Mode.ToString(), id => Preferences with { Mode = Enum.Parse<ThemeMode>(id) });
        modes.IsEnabled = forced is null;
        return UI.Column(8, modes, forced is { } dark ? Note(NuText.ForcedMode(options.SkinOf(Preferences)?.Name ?? "", dark)) : null);
    }

    // ----- Icon and Restablecer -----

    UIElement Icons()
    {
        var icons = NuWrap.Of(12);
        foreach (var style in Enum.GetValues<AppIconStyle>())
        {
            if (!options.Icons.TryGetValue(style, out var name)) continue;
            var image = IconImage?.Invoke(style) is { } source ? new Image { Width = 56, Height = 56, Source = source } : null;
            var label = UI.Text(name, TextRole.Body, 12);
            label.HorizontalAlignment = HorizontalAlignment.Center;
            var card = new NuToggle { Card = true, Content = UI.Column(4, image, label), IsChecked = Preferences.Icon == style, Padding = new Thickness(6) };
            card.Click += (_, _) => { card.IsChecked = true; Change(Preferences with { Icon = style }); };
            AutomationProperties.SetName(card, $"{style.Title()}, {name}");
            icons.Children.Add(Place("icon." + style.Id(), card));
        }
        return icons;
    }

    NuButton Reset()
    {
        var reset = Place("reset", UI.Button(NuText.ResetAppearance, () => Change(options.Defaults)));
        reset.IsEnabled = Preferences != options.Defaults;
        reset.HorizontalAlignment = HorizontalAlignment.Left;
        return reset;
    }

    // ----- The focus over a redraw -----

    /// <summary>The place that has the focus, the control inside it and how it got it; null when the focus is elsewhere.</summary>
    (string Place, Type Kind, string Id, FocusState State)? Focused()
    {
        if (XamlRoot is null || FocusManager.GetFocusedElement(XamlRoot) is not Control control) return null;
        for (DependencyObject? at = control; at is not null && at != this; at = VisualTreeHelper.GetParent(at))
            foreach (var (id, element) in places)
                if (ReferenceEquals(element, at)) return (id, control.GetType(), AutomationProperties.GetAutomationId(control), control.FocusState);
        return null;
    }

    void Focus((string Place, Type Kind, string Id, FocusState State) back)
    {
        if (!places.TryGetValue(back.Place, out var element)) return;
        // The new controls have no parts to focus until they are laid out.
        UpdateLayout();
        if (Find(element) is { } control) control.Focus(back.State == FocusState.Unfocused ? FocusState.Programmatic : back.State);

        Control? Find(DependencyObject at)
        {
            if (at is Control here && here.GetType() == back.Kind && AutomationProperties.GetAutomationId(here) == back.Id) return here;
            for (var i = 0; i < VisualTreeHelper.GetChildrenCount(at); i++)
                if (Find(VisualTreeHelper.GetChild(at, i)) is { } found) return found;
            return null;
        }
    }
}
