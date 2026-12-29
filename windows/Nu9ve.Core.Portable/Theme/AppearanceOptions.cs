namespace Nu9ve.Theme;

// nu9ve-theme-v1 §4 · par de Nu9veTheme AppearanceOptions.swift (nu9ve/core): lo que una app ofrece en Apariencia y qué
// secciones salen. La vista es Nu9ve.WinUI/Appearance.

/// <summary>A skin as Apariencia lists it: one of the catalog or one of the app's own.</summary>
/// <param name="Id">What the record saves as <c>skin</c>.</param>
/// <param name="Metrics">The catalog skin, or the one an app's own skin borrows its measures from.</param>
/// <param name="IsOwn">One of the app's own skins (<see cref="ThemePreferences.AppSkin"/>).</param>
/// <param name="FixedDark">The mode one of the app's own skins fixes; a catalog skin knows its own.</param>
public sealed record AppearanceSkin(string Id, string Name, string Summary, ThemeSkinPart Part, ThemeSkin Metrics, bool IsOwn = true, bool? FixedDark = null)
{
    /// <summary>
    /// A catalog skin. Its part is <see cref="ThemeSkinPart.Common"/> for the three commons and
    /// <see cref="ThemeSkinPart.Extra"/> for the others; an app whose original or contrast is in the catalog says so.
    /// </summary>
    public static AppearanceSkin Catalog(ThemeSkin skin, ThemeSkinPart? part = null, string? name = null, string? summary = null, bool english = false) =>
        new(skin.Id(), name ?? skin.Name(english), summary ?? Describe(skin, english),
            part ?? (skin.IsCommon() ? ThemeSkinPart.Common : ThemeSkinPart.Extra), skin, IsOwn: false);

    static string Describe(ThemeSkin skin, bool english) => skin switch
    {
        ThemeSkin.ClassicMac => english ? "One bit, stripes in the bar and the ring of the default button." : "Un bit, rayas en la barra y el anillo del botón por defecto.",
        ThemeSkin.Win9x => english ? "Bevels, a gradient title bar and Tahoma." : "Biseles, barra de título con degradado y Tahoma.",
        ThemeSkin.Terminal => english ? "Phosphor on black, monospaced type and monitor lines." : "Fósforo sobre negro, letra monoespaciada y líneas de monitor.",
        ThemeSkin.Gothic => english ? "Deep black, with a double frame." : "Negro profundo, con marco doble.",
        _ => english ? "Native and calm. The everyday one." : "Nativo y tranquilo. El de todos los días.",
    };

    /// <summary>Whether «Época» shows with it.</summary>
    public bool HasEra => !IsOwn && Metrics.HasEra();

    /// <summary>The mode it fixes with that era, or null when it follows the person's.</summary>
    public bool? ForcedDark(ThemeEra era) => IsOwn ? FixedDark : Metrics.ForcedDark(era);

    /// <summary>The choice with this skin and everything else as it is.</summary>
    public ThemePreferences On(ThemePreferences preferences) => IsOwn ? preferences.WithAppSkin(Id, Metrics) : preferences.WithSkin(Metrics);
}

/// <summary>A color of the app's (§7) as Apariencia shows it.</summary>
/// <param name="Title">The name on its button.</param>
/// <param name="Label">A longer name for the tooltip and Narrator; null: the title.</param>
public sealed record AppearancePreset(ThemePreset Preset, string Title, string? Label = null);

/// <summary>The parts of Apariencia, in the contract's order (§4; Sonidos goes after Tipografía, nu9ve-sound-v1 §7).</summary>
public enum AppearanceSection { Skin, Era, Color, Mode, Contrast, Texture, Typography, Sounds, Icon, App, Reset }

/// <summary>
/// What an app offers. A list left empty hides its section: an app never shows an option it does not draw, and the
/// record keeps it (§4). Textures and typographies go by their saved ids, as in <see cref="ThemePreferences"/>.
/// </summary>
public sealed record AppearanceOptions(ThemePreferences Defaults, IReadOnlyList<AppearanceSkin> Skins, IReadOnlyList<AppearancePreset> Presets)
{
    public IReadOnlyList<ThemeMode> Modes { get; init; } = [ThemeMode.Light, ThemeMode.Dark, ThemeMode.System];
    public IReadOnlyList<ThemeContrast> Contrasts { get; init; } = [];
    public IReadOnlyList<string> Textures { get; init; } = [];
    public IReadOnlyList<string> Typographies { get; init; } = [];

    /// <summary>The names of the two icons; empty hides «Ícono».</summary>
    public IReadOnlyDictionary<AppIconStyle, string> Icons { get; init; } = new Dictionary<AppIconStyle, string>();

    /// <summary>The skins grouped by part, each with its title. False: one grid in the order of <see cref="Skins"/>.</summary>
    public bool GroupsSkins { get; init; }

    /// <summary>What the app says under a section's title.</summary>
    public IReadOnlyDictionary<AppearanceSection, string> Notes { get; init; } = new Dictionary<AppearanceSection, string>();

    /// <summary>The ids of the app's own skins, for <see cref="ThemePreferences.Parse"/>.</summary>
    public IReadOnlyCollection<string> OwnSkins => [.. Skins.Where(skin => skin.IsOwn).Select(skin => skin.Id)];

    /// <summary>The chosen skin; null when the record has one the app does not offer.</summary>
    public AppearanceSkin? SkinOf(ThemePreferences preferences) => Skins.FirstOrDefault(skin => skin.Id == preferences.SkinId);

    /// <summary>The mode the chosen skin fixes, if it does: «Modo» is then off and says why.</summary>
    public bool? ForcedDark(ThemePreferences preferences) => SkinOf(preferences)?.ForcedDark(preferences.Era);

    /// <summary>The sections to show, in order. <paramref name="sounds"/> and <paramref name="app"/>: whether the app gives them.</summary>
    public IReadOnlyList<AppearanceSection> Sections(ThemePreferences preferences, bool sounds = false, bool app = false) =>
        [.. Enum.GetValues<AppearanceSection>().Where(section => section switch
        {
            AppearanceSection.Skin => Skins.Count > 1,
            AppearanceSection.Era => SkinOf(preferences)?.HasEra ?? false,
            AppearanceSection.Mode => Modes.Count > 1,
            AppearanceSection.Contrast => Contrasts.Count > 1,
            AppearanceSection.Texture => Textures.Count > 1,
            AppearanceSection.Typography => Typographies.Count > 1,
            AppearanceSection.Sounds => sounds,
            AppearanceSection.Icon => Icons.Count > 1,
            AppearanceSection.App => app,
            _ => true,
        })];

    /// <summary>The parts that have a skin, in the order they are listed: the original, the commons, the contrast, the extras.</summary>
    public IReadOnlyList<(ThemeSkinPart Part, IReadOnlyList<AppearanceSkin> Skins)> SkinGroups =>
        [.. new[] { ThemeSkinPart.Original, ThemeSkinPart.Common, ThemeSkinPart.Contrast, ThemeSkinPart.Extra }
            .Select(part => (part, (IReadOnlyList<AppearanceSkin>)[.. Skins.Where(skin => skin.Part == part)])).Where(group => group.Item2.Count > 0)];
}

/// <summary>
/// The color while its three sliders move. The record keeps #RRGGBB, which forgets the hue of a gray and rounds the rest,
/// so the sliders keep their own position and follow the record only when another color arrives.
/// </summary>
/// <param name="Hue">0…1.</param>
/// <param name="Saturation">0…1.</param>
/// <param name="Value"><see cref="MinimumValue"/>…1.</param>
public readonly record struct ColorDraft(double Hue, double Saturation, double Value)
{
    /// <summary>Never down to black, which has no hue to work the rest out from.</summary>
    public const double MinimumValue = 0.15;

    public static ColorDraft Of(ThemeColor color)
    {
        var (hue, saturation, value) = color.Hsv;
        return new(hue, saturation, Math.Max(MinimumValue, value));
    }

    public ThemeColor Color => ThemeColor.FromHsv(Hue, Saturation, Value);

    /// <summary>Another color was chosen elsewhere (a preset, the hex, Restablecer). The one these sliders gave changes nothing.</summary>
    public ColorDraft Following(ThemeColor color)
    {
        if (color.ToHex() == Color.ToHex()) return this;
        var next = Of(color);
        // A gray keeps the hue the person had.
        return next.Saturation == 0 ? next with { Hue = Hue } : next;
    }
}
