using Nu9ve.Theme;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>nu9ve-theme-v1 §4: the sections of Apariencia, with the cases of AppearanceOptionsTests.swift.</summary>
public class AppearanceOptionsTests
{
    static readonly ThemePreferences Defaults = ThemePreferences.For("#3366CC", ThemeSkin.Glass, "paper");

    static readonly AppearanceOptions Options = new(Defaults,
        [
            new("paper", "Papel", "El original.", ThemeSkinPart.Original, ThemeSkin.Glass),
            AppearanceSkin.Catalog(ThemeSkin.Glass, ThemeSkinPart.Contrast), AppearanceSkin.Catalog(ThemeSkin.ClassicMac), AppearanceSkin.Catalog(ThemeSkin.Terminal),
            new("ink", "Tinta", "Siempre oscuro.", ThemeSkinPart.Extra, ThemeSkin.Glass, FixedDark: true),
        ],
        [new(new("blue", "#3366CC"), "Azul")]);

    static ThemePreferences Record(string skin, ThemeEra era = ThemeEra.Tinted) => Options.Skins.First(each => each.Id == skin).On(Defaults) with { Era = era };

    [Fact]
    public void OnlyWhatTheAppOffersShowsInTheContractsOrder()
    {
        Assert.Equal([AppearanceSection.Skin, AppearanceSection.Color, AppearanceSection.Mode, AppearanceSection.Reset], Options.Sections(Record("paper")));
        var all = Options with
        {
            Contrasts = Enum.GetValues<ThemeContrast>(), Textures = ["auto", "flat"], Typographies = ["auto", "mono"],
            Icons = new Dictionary<AppIconStyle, string> { [AppIconStyle.Bender] = "Uno", [AppIconStyle.Original] = "Dos" },
        };
        Assert.Equal(Enum.GetValues<AppearanceSection>(), all.Sections(Record("classicMac"), sounds: true, app: true));
        // One choice is not a choice.
        var one = Options with { Skins = [Options.Skins[0]], Modes = [ThemeMode.Dark], Contrasts = [ThemeContrast.Neutral] };
        Assert.Equal([AppearanceSection.Color, AppearanceSection.Reset], one.Sections(Record("paper")));
    }

    [Fact]
    public void ASkinSaysTheModeItFixes()
    {
        Assert.False(Options.ForcedDark(Record("classicMac", ThemeEra.Original)));
        Assert.Null(Options.ForcedDark(Record("classicMac")));
        Assert.True(Options.ForcedDark(Record("terminal")));
        Assert.True(Options.ForcedDark(Record("ink")));
        Assert.Null(Options.ForcedDark(Record("paper")));
        Assert.Null(Options.ForcedDark(Defaults.WithSkin(ThemeSkin.Gothic)));
        Assert.DoesNotContain(AppearanceSection.Era, Options.Sections(Record("terminal")));
    }

    [Fact]
    public void TheSkinsAreGroupedByPart()
    {
        var groups = Options.SkinGroups;
        Assert.Equal([ThemeSkinPart.Original, ThemeSkinPart.Common, ThemeSkinPart.Contrast, ThemeSkinPart.Extra], groups.Select(group => group.Part));
        Assert.Equal(["paper", "classicMac+terminal", "glass", "ink"], groups.Select(group => string.Join("+", group.Skins.Select(skin => skin.Id))));
        Assert.Equal(["paper", "ink"], Options.OwnSkins);
    }

    [Fact]
    public void ChoosingASkinKeepsTheRestAndComesBackFromTheRecord()
    {
        var mine = Defaults with { Mode = ThemeMode.Dark, Texture = "flat", Icon = AppIconStyle.Original };
        foreach (var skin in Options.Skins)
        {
            var chosen = skin.On(mine);
            Assert.Equal(skin.Id, chosen.SkinId);
            Assert.Equal((mine.Base, mine.Mode, mine.Texture, mine.Icon), (chosen.Base, chosen.Mode, chosen.Texture, chosen.Icon));
            Assert.Equal(skin, Options.SkinOf(ThemePreferences.Parse(chosen.ToJson(), Defaults, Options.OwnSkins)));
        }
    }

    [Fact]
    public void TheSlidersKeepTheirPlace()
    {
        var mine = ColorDraft.Of(ThemeColor.Hex("#3366CC")) with { Hue = 0.1234567 };
        // What they gave comes back rounded to #RRGGBB and moves nothing.
        Assert.Equal(mine, mine.Following(ThemeColor.Hex(mine.Color.ToHex())));
        // A gray has no hue: the person's stays.
        var gray = mine.Following(new ThemeColor(0.5, 0.5, 0.5));
        Assert.Equal((0.1234567, 0.0), (gray.Hue, gray.Saturation));
        Assert.Equal(ColorDraft.Of(ThemeColor.Hex("#FF0000")), gray.Following(ThemeColor.Hex("#FF0000")));
        Assert.Equal(ColorDraft.MinimumValue, ColorDraft.Of(ThemeColor.Black).Value);
    }
}
