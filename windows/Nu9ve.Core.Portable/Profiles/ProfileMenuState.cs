using System.Globalization;

namespace Nu9ve.Profiles;

// nu9ve-profile-v1 §2, §6 · par de Nu9veProfilesUI ProfileMenuState.swift (nu9ve/core). La vista es
// Nu9ve.WinUI/Profiles/NuProfileMenu.cs. Divergencia Windows: aquí no se lee profiles.json; la app da los perfiles que
// le dio su motor, ya en su orden.

/// <summary>One profile as the picker shows it.</summary>
/// <param name="Kind"><c>person</c>, <c>team</c> or <c>viewer</c>; another value is shown as a person.</param>
public sealed record ProfileChoice(string Id, string DisplayName, string Kind)
{
    /// <summary>The accessible name includes information conveyed by the glyph alone.</summary>
    public string Spoken(bool english) => Kind switch
    {
        "team" => english ? $"{DisplayName}, team" : $"{DisplayName}, equipo",
        "viewer" => english ? $"{DisplayName}, viewer" : $"{DisplayName}, espectador",
        _ => DisplayName,
    };

    /// <summary>The Segoe Fluent Icons glyph of its kind.</summary>
    public string Glyph => Kind switch
    {
        "team" => "\uE716",   // People
        "viewer" => "\uE890", // View
        _ => "\uE77B",        // Contact
    };

    /// <summary>The first character of the name, upper-cased and whole (an emoji, a letter with its accent); «?» for an empty name.</summary>
    public string Initial => DisplayName.Trim() is { Length: > 0 } name ? StringInfo.GetNextTextElement(name).ToUpperInvariant() : "?";
}

/// <summary>
/// What the profile menu shows, without views: the app's profiles in their order, which one is open, the other profiles of
/// this computer and why switching is not possible now. The app builds it from what its engine read; the core never reads,
/// writes or switches anything.
/// </summary>
public sealed record ProfileMenuState
{
    /// <param name="profiles">The app's profiles, in the order given (§6: the default one first).</param>
    /// <param name="currentId">The open profile's id, or null when the app works without one.</param>
    /// <param name="others">Profiles of this computer the app does not use yet. Those already in <paramref name="profiles"/> are left out.</param>
    /// <param name="problem">Why there are no profiles here, already in the person's language. Shown first.</param>
    /// <param name="blocker">Why switching is not possible right now, already in the person's language. Shown last.</param>
    public ProfileMenuState(IEnumerable<ProfileChoice> profiles, string? currentId, IEnumerable<ProfileChoice>? others = null,
        string? problem = null, string? blocker = null)
    {
        Profiles = [.. profiles];
        CurrentId = currentId;
        var mine = Profiles.Select(profile => profile.Id).ToHashSet();
        Others = [.. (others ?? []).Where(other => !mine.Contains(other.Id))];
        Problem = problem;
        Blocker = blocker;
    }

    public IReadOnlyList<ProfileChoice> Profiles { get; }
    public string? CurrentId { get; }
    public IReadOnlyList<ProfileChoice> Others { get; }
    public string? Problem { get; }
    public string? Blocker { get; }

    /// <summary>The open profile, if it is one of the app's.</summary>
    public ProfileChoice? Current => Profiles.FirstOrDefault(profile => profile.Id == CurrentId);

    /// <summary>Switching, adopting and creating are possible: there is no problem and nothing blocks.</summary>
    public bool CanSwitch => Problem is null && Blocker is null;

    /// <summary>Whether the list is worth showing: with <paramref name="hidingSingle"/>, only when there is a choice (more than one, or none open).</summary>
    public bool ListsProfiles(bool hidingSingle) => Profiles.Count > 0 && (!hidingSingle || Profiles.Count > 1 || Current is null);
}
