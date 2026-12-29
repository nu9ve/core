using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Nu9ve.Theme;
using Nu9ve.WinUI.Controls;

namespace Nu9ve.WinUI.Appearance;

/// <summary>
/// The card of a skin (nu9ve-theme-v1 §4, par de <c>SkinCard</c> en Swift): painted with its own palette, not the one on
/// screen, with its bar on top, its name in its own type and a sample of the accent. With Windows' high contrast it uses
/// the system's colors, like everything else.
/// </summary>
public static class NuSkinCard
{
    /// <param name="roles">What the window would have with this skin (<see cref="ThemeService.RolesFor"/>).</param>
    /// <param name="strip">The bar of one of the app's own skins; null: the one of the skin it borrows its measures from.</param>
    public static NuToggle Create(string name, string summary, ThemeRoles roles, bool selected, Action choose, UIElement? strip = null, double width = 196)
    {
        var theme = ThemeService.Current;
        var skin = roles.Skin;
        Brush Paint(string role, ThemeColor color, double opacity = 1) => theme.HighContrast ? theme.Brush(role) : ThemeService.NewBrush(color, opacity);
        Border Sample(ThemeColor fill, string role, ThemeColor ink, string inkRole) => new()
        {
            Padding = new Thickness(7, 1, 7, 2), CornerRadius = new CornerRadius(Math.Min(9, skin.ControlRadius())), Background = Paint(role, fill),
            Child = new TextBlock { Text = "Aa", FontSize = 11, FontWeight = FontWeights.SemiBold, Foreground = Paint(inkRole, ink) },
        };
        var bar = new Border
        {
            Height = 18, Background = Paint("surface", roles.Surface), Child = strip ?? Strip(skin, roles, Paint("line", roles.Line, roles.LineOpacity), theme.HighContrast),
            BorderBrush = Paint("line", roles.Line, roles.LineOpacity), BorderThickness = new Thickness(0, 0, 0, 1),
        };
        var preview = new Border
        {
            Background = Paint("canvas", roles.Canvas), CornerRadius = new CornerRadius(skin.PanelRadius()),
            BorderBrush = Paint("line", roles.Line, roles.LineOpacity), BorderThickness = new Thickness(skin.LineWidth()),
            Child = UI.Column(0, bar, new StackPanel
            {
                Padding = new Thickness(10, 8, 10, 10), Spacing = 4,
                Children =
                {
                    new TextBlock { Text = name, FontFamily = new FontFamily(skin.DisplayFamily()), FontSize = 16, TextTrimming = TextTrimming.CharacterEllipsis, Foreground = Paint("ink", roles.Ink) },
                    // Three lines for every card, so a row of them is even; at large text sizes it grows.
                    new TextBlock { Text = summary, FontSize = 11, TextWrapping = TextWrapping.Wrap, MinHeight = 46, Foreground = Paint("muted", roles.Muted) },
                    UI.Row(6, Sample(roles.Accent, "accent", roles.OnAccent, "onAccent"), Sample(roles.AccentSoft, "accentSoft", roles.Ink, "ink")),
                },
            }),
        };
        var card = new NuToggle
        {
            Card = true, Content = preview, IsChecked = selected, Width = width, Padding = new Thickness(4),
            HorizontalContentAlignment = HorizontalAlignment.Stretch, VerticalContentAlignment = VerticalAlignment.Stretch,
        };
        AutomationProperties.SetName(card, name);
        AutomationProperties.SetHelpText(card, summary);
        ToolTipService.SetToolTip(card, summary);
        card.Click += (_, _) =>
        {
            // A click on the chosen one unchecks it: it stays chosen.
            card.IsChecked = true;
            if (!selected) choose();
        };
        return card;
    }

    static UIElement? Strip(ThemeSkin skin, ThemeRoles roles, Brush line, bool highContrast)
    {
        if (highContrast) return null;
        switch (skin)
        {
            case ThemeSkin.Win9x:
                var (start, end) = roles.Win9xCaption();
                return new Rectangle
                {
                    Fill = new LinearGradientBrush
                    {
                        StartPoint = new(0, 0.5), EndPoint = new(1, 0.5),
                        GradientStops = { new GradientStop { Color = ThemeService.Color(start) }, new GradientStop { Color = ThemeService.Color(end), Offset = 1 } },
                    },
                };
            case ThemeSkin.ClassicMac:
                var stripes = new StackPanel { Spacing = 1, Margin = new Thickness(4, 0, 4, 0), VerticalAlignment = VerticalAlignment.Center };
                for (var i = 0; i < 6; i++) stripes.Children.Add(new Rectangle { Height = 1, Fill = line });
                return stripes;
            default: return null;
        }
    }
}
