using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Nu9ve.Profiles;
using Nu9ve.WinUI.Controls;

namespace Nu9ve.WinUI.Profiles;

// nu9ve-profile-v1 §6 · par de ProfileMenu, ProfileMenuItems y ProfileMenuLabel (swift/Sources/Nu9veProfilesUI).
/// <summary>
/// The profile picker of a title bar or a page: a round chip with the open profile and, with <see cref="ShowsName"/>, its
/// name, over the menu of <see cref="Fill"/>. Every action is the app's: this only calls it, and one left null hides its
/// item. The app sets <see cref="State"/> when its engine says something changed; the menu is made each time it opens.
/// </summary>
public sealed partial class NuProfileMenu : UserControl
{
    readonly NuButton button = new() { Padding = new Thickness(8, 4, 8, 4) };
    readonly Action<string> switchTo;
    ProfileMenuState state;

    /// <param name="switchTo">Open another of the app's profiles (its id). Not called for the open one.</param>
    public NuProfileMenu(ProfileMenuState state, Action<string> switchTo)
    {
        (this.state, this.switchTo) = (state, switchTo);
        IsTabStop = false;
        var menu = new MenuFlyout();
        menu.Opening += (_, _) =>
        {
            menu.Items.Clear();
            Fill(menu.Items, this.state, this.switchTo, Adopt, Create, Manage, HidingSingle, Extra?.Invoke());
        };
        button.Flyout = menu;
        Content = button;
        Loaded += (_, _) => { ThemeService.Current.Changed += OnTheme; Refresh(); };
        Unloaded += (_, _) => ThemeService.Current.Changed -= OnTheme;
        Refresh();
    }

    public ProfileMenuState State { get => state; set { state = value; Refresh(); } }

    /// <summary>The name beside the chip; without it, the tooltip and Narrator say it.</summary>
    public bool ShowsName { get => showsName; set { showsName = value; Refresh(); } }
    bool showsName = true;

    /// <summary>Leave the list out when there is nothing to choose (one profile, and it is open).</summary>
    public bool HidingSingle { get; set; }

    /// <summary>Use in this app a profile another app made (its id). Null hides «Otros perfiles de este equipo».</summary>
    public Action<string>? Adopt { get; set; }

    /// <summary>«Nuevo perfil…»; the app shows its own dialog.</summary>
    public Action? Create { get; set; }

    /// <summary>«Gestionar perfiles…»; the app shows its own list, settings or editor.</summary>
    public Action? Manage { get; set; }

    /// <summary>Items of the app's own, after «Gestionar perfiles…». Called each time the menu opens.</summary>
    public Func<IEnumerable<MenuFlyoutItemBase>>? Extra { get; set; }

    void OnTheme(bool _) => Refresh();

    void Refresh()
    {
        var current = state.Current;
        var name = showsName ? new TextBlock { Text = current?.DisplayName ?? NuText.NoProfile, MaxWidth = 180, TextTrimming = TextTrimming.CharacterEllipsis } : null;
        button.Content = UI.Row(6, Chip(current), name);
        var words = current is null ? NuText.ChooseProfile : NuText.ProfileNamed(current.Spoken(NuText.English));
        AutomationProperties.SetName(button, words);
        ToolTipService.SetToolTip(button, words);
    }

    /// <summary>A profile in a circle of the accent: the initial of a person, the glyph of a team or a viewer; «?» without one.</summary>
    public static Border Chip(ProfileChoice? profile, double size = 18)
    {
        var theme = ThemeService.Current;
        // The letter grows with Windows' text size, and the circle with it.
        size = Math.Round(size * Math.Max(1, new Windows.UI.ViewManagement.UISettings().TextScaleFactor));
        UIElement mark = profile is { Kind: "team" or "viewer" }
            ? UI.Icon(profile.Glyph, 11, "onAccent")
            : new TextBlock
            {
                Text = profile?.Initial ?? "?", FontSize = 11, FontWeight = FontWeights.SemiBold, FontFamily = theme.UiFont, Foreground = theme.Brush("onAccent"),
                HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center,
            };
        AutomationProperties.SetAccessibilityView(mark, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
        return new Border { Width = size, Height = size, CornerRadius = new CornerRadius(size / 2), Background = theme.Brush("accent"), Child = mark };
    }

    /// <summary>
    /// The items of the picker, for a menu of the app's own too: why there are no profiles, the app's profiles with the open
    /// one checked, «Otros perfiles de este equipo», «Nuevo perfil…», «Gestionar perfiles…», what the app adds, and why
    /// switching is off.
    /// </summary>
    public static void Fill(ICollection<MenuFlyoutItemBase> items, ProfileMenuState state, Action<string> switchTo, Action<string>? adopt = null,
        Action? create = null, Action? manage = null, bool hidingSingle = false, IEnumerable<MenuFlyoutItemBase>? extra = null)
    {
        void Say(string? reason)
        {
            if (reason is not null) items.Add(new MenuFlyoutItem { Text = reason, IsEnabled = false });
        }
        MenuFlyoutItem Item(string text, Action act, bool enabled = true, string? glyph = null)
        {
            var item = new MenuFlyoutItem { Text = text, IsEnabled = enabled, Icon = glyph is null ? null : UI.Icon(glyph) };
            item.Click += (_, _) => act();
            return item;
        }

        Say(state.Problem);
        var lists = state.ListsProfiles(hidingSingle);
        if (lists)
            foreach (var profile in state.Profiles)
            {
                var open = profile.Id == state.CurrentId;
                var item = new ToggleMenuFlyoutItem { Text = profile.DisplayName, IsChecked = open, IsEnabled = state.CanSwitch, Icon = UI.Icon(profile.Glyph) };
                AutomationProperties.SetName(item, profile.Spoken(NuText.English));
                item.Click += (_, _) => { if (!open) switchTo(profile.Id); };
                items.Add(item);
            }
        var adopts = adopt is not null && state.Others.Count > 0;
        if (adopts)
        {
            var others = new MenuFlyoutSubItem { Text = NuText.OtherProfiles, IsEnabled = state.CanSwitch };
            foreach (var other in state.Others)
            {
                var item = Item(other.DisplayName, () => adopt!(other.Id), glyph: other.Glyph);
                AutomationProperties.SetName(item, other.Spoken(NuText.English));
                others.Items.Add(item);
            }
            items.Add(others);
        }
        if (lists || adopts) items.Add(new MenuFlyoutSeparator());
        if (create is not null) items.Add(Item(NuText.NewProfile, create, state.CanSwitch));
        if (manage is not null) items.Add(Item(NuText.ManageProfiles, manage));
        foreach (var item in extra ?? []) items.Add(item);
        Say(state.Blocker);
    }
}
