using System.Globalization;

namespace Nu9ve.Shell;

/// <summary>What an app was opened with. The words are the app's; how they are read is the same in all.</summary>
public static class LaunchArguments
{
    /// <summary>The value after <paramref name="name"/> (<c>--page settings</c>); null when it is not there or nothing follows it.</summary>
    public static string? Value(IReadOnlyList<string> args, string name)
    {
        for (var i = 0; i + 1 < args.Count; i++) if (args[i] == name) return args[i + 1];
        return null;
    }
}

/// <summary>The dates and numbers of an app that only speaks Spanish.</summary>
public static class SpanishCulture
{
    /// <summary>The one used where the person's region has no Spanish of its own.</summary>
    public const string Fallback = "es-MX";

    /// <summary>
    /// <paramref name="current"/> when it is already Spanish; otherwise Spanish with the person's <paramref name="region"/>
    /// (<c>es-US</c> on an English Windows of the United States), or <see cref="Fallback"/> where nobody defined one.
    /// </summary>
    /// <param name="region">Two letters, as <see cref="RegionInfo.TwoLetterISORegionName"/>.</param>
    public static CultureInfo For(CultureInfo current, string region)
    {
        if (current.TwoLetterISOLanguageName == "es") return current;
        // Without predefinedOnly, .NET makes up es-JP instead of saying that there is none.
        try { return CultureInfo.GetCultureInfo("es-" + region, predefinedOnly: true); }
        catch (CultureNotFoundException) { return CultureInfo.GetCultureInfo(Fallback); }
    }
}
