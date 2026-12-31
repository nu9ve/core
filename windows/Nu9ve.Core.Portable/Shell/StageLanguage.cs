using System.Globalization;

namespace Nu9ve.Stage;

// Par de StageLanguage (swift/Sources/Nu9veStage/StageLanguage.swift). Vive aquí, y no en Nu9ve.Stage, porque también lo
// usan las reglas del instalador que no tienen ventana.

/// <summary>
/// The language of the installer's own words. The app says which (<c>StageSpec.Language</c>) and gives its words in the
/// same one. Spanish unless it asks.
/// </summary>
public enum StageLanguage { Es, En }

public static class StageLanguages
{
    /// <summary>The language of the installer for a person who reads <paramref name="shown"/>: Spanish unless it is English.</summary>
    public static StageLanguage Of(CultureInfo shown) => shown.TwoLetterISOLanguageName == "en" ? StageLanguage.En : StageLanguage.Es;

    /// <summary>The one of this person's Windows. Ask before the installer starts.</summary>
    public static StageLanguage Shown => Of(CultureInfo.CurrentUICulture);

    public static string Say(this StageLanguage language, string es, string en) => language == StageLanguage.En ? en : es;

    /// <summary>How it writes numbers and dates.</summary>
    public static CultureInfo Culture(this StageLanguage language) => CultureInfo.GetCultureInfo(language.Say("es-MX", "en-US"));
}
