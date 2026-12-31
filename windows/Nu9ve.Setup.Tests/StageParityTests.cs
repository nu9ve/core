using Nu9ve.Stage;
using Nu9ve.Shell;
using Nu9ve.WinUI.Setup;
using Xunit;

namespace Nu9ve.Setup.Tests;

public class StageParityTests
{
    [Theory]
    [InlineData(null, false, "Instalar", "Install")]
    [InlineData("1.9.0.0", false, "Actualizar", "Update")]
    [InlineData("1.10.0.0", true, "Abrir", "Open")]
    [InlineData("1.10.0.1", true, "Abrir la que tengo", "Open the one I have")]
    [InlineData("?", false, "Instalar", "Install")]
    public void The_package_and_installed_versions_decide_what_the_button_does(string? installed, bool opens, string es, string en)
    {
        var package = new PackageIdentity("app", "1.10.0.0", "publisher", "x64", 100);
        var action = new StageWelcome(package.Upgrade(installed), StageLanguage.Es);
        Assert.Equal(opens, action.Opens);
        Assert.Equal(es, action.Button);
        Assert.Equal(en, (action with { Language = StageLanguage.En }).Button);
        if (opens) Assert.Equal("Abrir", action.Verb);
    }

    [Fact]
    public void A_themed_label_cannot_replace_the_action_or_change_its_language()
    {
        var es = new StageWelcome(PackageUpgrade.New, StageLanguage.Es);
        var en = es with { Language = StageLanguage.En };
        Assert.Equal("Abrir", es.Open("App", null));
        Assert.Equal("Open", en.Open("App", "Abrir"));
        Assert.Equal("Abrir App", es.Open("App", "Abrir App"));
        Assert.Equal("Open App", en.Open("App", "Go!"));
    }

    [Fact]
    public void Only_an_opted_in_motor_uses_eased_progress_even_during_a_silent_install()
    {
        var old = new StageRecord(0, 0, 2, 4, x => x);
        var record = old with { FollowsProgress = true };
        var frame = new StageFrame { Step = StageStep.Installing, Drive = 0.15, Progress = 0.5 };
        Assert.Equal(0.15, old.Motor(frame, true));
        Assert.Equal(0.5, record.Motor(frame, false));
        frame.Step = StageStep.Done;
        frame.Progress = 1;
        Assert.Equal(1, record.Motor(frame, true));
        Assert.Equal(0, record.Motor(frame, false));
    }

    [Fact]
    public void The_same_package_can_still_have_a_former_copy_to_remove()
    {
        var page = new StageWelcome(PackageUpgrade.Same, StageLanguage.Es, 1);
        Assert.False(page.Opens);
        Assert.Equal("Instalar", page.Button);
        Assert.Equal("Install", (page with { Language = StageLanguage.En }).Button);
        Assert.True((page with { Upgrade = PackageUpgrade.Older }).Opens);
    }

    [Fact]
    public void Switching_during_install_keeps_diagnostics_and_never_promises_a_real_launch_in_a_demo()
    {
        var page = new StageWelcome(PackageUpgrade.New, StageLanguage.En);
        var es = new InstallerVoice("App");
        var en = es with { Language = StageLanguage.En };
        Assert.Equal(InstallerTexts.Installed(en) + " warning", page.Message(en, InstallerExit.Installed, InstallerTexts.Installed(es) + " warning", false));
        Assert.Equal("error", page.Message(en, InstallerExit.Failed, "error", false));
        Assert.Contains("Nothing was installed", page.Message(en, InstallerExit.Installed, "", true));
        Assert.Equal(InstallerTexts.CancelledIn(en), page.Message(en, InstallerExit.Cancelled, "", false));
    }

    [Fact]
    public void A_translation_must_match_the_requested_language_package_and_ordered_choices()
    {
        bool Accepts(StageLanguage language, string app, params string[] ids) =>
            StageWelcome.Accepts(StageLanguage.En, language, "app", app, ["a", "b"], ids);
        Assert.True(Accepts(StageLanguage.En, "app", "a", "b"));
        Assert.False(Accepts(StageLanguage.Es, "app", "a", "b"));
        Assert.False(Accepts(StageLanguage.En, "other", "a", "b"));
        Assert.False(Accepts(StageLanguage.En, "app", "b", "a"));
        Assert.False(Accepts(StageLanguage.En, "app", "a"));
    }
}
