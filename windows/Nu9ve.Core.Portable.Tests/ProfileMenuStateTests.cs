using Nu9ve.Profiles;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>What the profile menu shows, with the cases of Nu9veProfilesUITests (Swift).</summary>
public class ProfileMenuStateTests
{
    static readonly ProfileChoice Eva = new("e64", "Eva", "person"), Crew = new("crew", "Equipo", "team"), Papa = new("papa", "Papá", "viewer");

    [Fact]
    public void TheKindIsAlsoSpoken()
    {
        Assert.Equal("Eva", Eva.Spoken(true));
        Assert.Equal("Equipo, team", Crew.Spoken(true));
        Assert.Equal("Equipo, equipo", Crew.Spoken(false));
        Assert.Equal("Papá, espectador", Papa.Spoken(false));
        Assert.Equal("Papá, viewer", Papa.Spoken(true));
    }

    [Fact]
    public void TheOpenOneAndTheOthers()
    {
        var state = new ProfileMenuState([Eva, Crew], "crew", [Papa, Eva]);
        Assert.Equal(Crew, state.Current);
        // Those already in the list are left out.
        Assert.Equal([Papa], state.Others);
        Assert.True(state.CanSwitch);
        Assert.Null(new ProfileMenuState([Eva], "other").Current);
    }

    [Fact]
    public void TheListHidesOnlyWhenThereIsNothingToChoose()
    {
        Assert.False(new ProfileMenuState([Eva], "e64").ListsProfiles(hidingSingle: true));
        Assert.True(new ProfileMenuState([Eva], "e64").ListsProfiles(hidingSingle: false));
        Assert.True(new ProfileMenuState([Eva], null).ListsProfiles(hidingSingle: true));
        Assert.True(new ProfileMenuState([Eva, Crew], "e64").ListsProfiles(hidingSingle: true));
        Assert.False(new ProfileMenuState([], null).ListsProfiles(hidingSingle: false));
    }

    [Fact]
    public void AProblemOrABlockerStopsSwitching()
    {
        Assert.False(new ProfileMenuState([Eva], "e64", blocker: "Grabando").CanSwitch);
        Assert.False(new ProfileMenuState([], null, problem: "Sin archivo").CanSwitch);
    }

    [Theory]
    [InlineData("élan", "É")]
    [InlineData("  ana", "A")]
    [InlineData("", "?")]
    [InlineData("👩‍🎤 banda", "👩‍🎤")]
    public void Initials(string name, string initial) => Assert.Equal(initial, new ProfileChoice("x", name, "person").Initial);

    [Fact]
    public void EachKindHasItsGlyph()
    {
        Assert.Equal(3, new[] { Eva, Crew, Papa }.Select(profile => profile.Glyph).Distinct().Count());
        Assert.Equal(Eva.Glyph, (Eva with { Kind = "robot" }).Glyph);
    }
}
