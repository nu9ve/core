using System.Text.Json.Nodes;
using Nu9ve.Account;
using Nu9ve.Testing;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>The account's store and client against <see cref="FakeAccount"/>, with the cases of Swift's SuiteAccountStoreTests: no browser, module or network.</summary>
public class SuiteAccountTests
{
    static SuiteAccountStore Store(FakeAccount fake, bool space = true) => new(new AccountClient(fake), space, TimeSpan.FromMilliseconds(5));

    static async Task<SuiteAccountStore> SignedIn(FakeAccount fake, bool space = true)
    {
        var s = Store(fake, space);
        await s.RefreshAsync();
        Assert.Equal(AccountPhase.SignedIn, s.Phase);
        return s;
    }

    static readonly AccountTexts Words = new();

    [Fact]
    public async Task ALoginWaitsForTheBrowserAndComesBackWithDevicesAndSpace()
    {
        var fake = new FakeAccount();
        var s = Store(fake);
        Assert.True(s.IsAvailable);
        await s.RefreshAsync();
        Assert.Equal(AccountPhase.SignedOut, s.Phase);

        await s.LoginAsync("PC de prueba", openBrowser: false);
        Assert.Equal(AccountPhase.Waiting, s.Phase);
        Assert.StartsWith("http://localhost:8790/auth", s.Login!.Address!.AbsoluteUri);
        Assert.True(s.IsWaiting);
        Assert.False(s.Busy);
        var sent = Assert.Single(fake.ParamsOf("cloud_login"));
        Assert.Equal("""{"open_browser":false,"device_name":"PC de prueba"}""", sent.ToJsonString());

        fake.FinishLogin();
        await s.LoginFinishedAsync();
        Assert.Equal(AccountPhase.SignedIn, s.Phase);
        Assert.Null(s.Notice);
        Assert.Null(s.Login);
        Assert.False(s.IsWaiting);
        Assert.Equal(FakeAccount.Principal, s.State!.Principal);
        Assert.Equal(FakeAccount.ThisMachine, s.ThisMachine!.KeyThumbprint);
        Assert.Single(s.Devices);
        Assert.NotNull(s.Space);
    }

    [Fact]
    public async Task CancellingTheLoginStopsWaitingHereAndInTheAgent()
    {
        var fake = new FakeAccount();
        var s = Store(fake);
        await s.LoginAsync();
        await s.CancelLoginAsync();
        Assert.False(s.IsWaiting);
        Assert.Equal(AccountPhase.SignedOut, s.Phase);
        Assert.Single(fake.ParamsOf("cloud_login_cancel"));
        await s.LoginFinishedAsync();
    }

    [Fact]
    public async Task AFailedLoginShowsItsMessage()
    {
        var fake = new FakeAccount();
        var s = Store(fake);
        await s.LoginAsync();
        fake.FailLogin(message: "No dio su consentimiento.");
        await s.LoginFinishedAsync();
        Assert.Equal(AccountPhase.SignedOut, s.Phase);
        Assert.Equal(new AccountNotice(AccountNoticeKind.LoginFailed, "No dio su consentimiento."), s.Notice);
        Assert.Equal("No se pudo entrar: No dio su consentimiento.", Words.Notice(s.Notice!));
    }

    [Fact]
    public async Task ALoginLeftWaitingIsPickedUpWhenThePageOpensAgain()
    {
        var fake = new FakeAccount();
        await new AccountClient(fake).LoginAsync();
        var s = Store(fake);
        await s.RefreshAsync();
        Assert.Equal(AccountPhase.Waiting, s.Phase);
        fake.FinishLogin();
        await s.LoginFinishedAsync();
        Assert.Equal(AccountPhase.SignedIn, s.Phase);
    }

    [Theory]
    [InlineData("file:///C:/Windows/System32/calc.exe")]
    [InlineData("ms-settings:privacy")]
    [InlineData("not a url")]
    public async Task ALoginAddressThatIsNotAWebPageIsRefused(string url)
    {
        var link = new OneAnswer(new JsonObject { ["state"] = "waiting", ["url"] = url, ["since"] = "2026-12-14T12:00:00Z" });
        var e = await Assert.ThrowsAsync<AccountException>(() => new AccountClient(link).LoginAsync());
        Assert.Equal("invalid_response", e.Code);
    }

    [Fact]
    public async Task AMachineRevokedElsewhereAsksToLogInAnew()
    {
        var fake = new FakeAccount(loggedIn: true);
        var s = await SignedIn(fake);
        fake.RevokeThisMachineElsewhere();
        await s.RefreshAsync();
        Assert.Equal(AccountPhase.SignedOut, s.Phase);
        Assert.Equal(AccountNoticeKind.Revoked, s.Notice!.Kind);
        Assert.Empty(s.Devices);
        await s.LoginAsync();
        Assert.True((bool)fake.ParamsOf("cloud_login")[0]["restart"]!, "revoked: a new login, not the old one");
        await s.CancelLoginAsync();
    }

    [Fact]
    public async Task ErrorsOfTheAccountBecomeOneNotice()
    {
        var fake = new FakeAccount(loggedIn: true);
        fake.Fail("cloud_devices", "cloud_unreachable", "Sin red.");
        var s = await SignedIn(fake);
        Assert.Equal(AccountNoticeKind.Offline, s.Notice!.Kind);
        fake.Fail("cloud_devices", null);
        await s.RefreshAsync();
        Assert.Null(s.Notice);
        Assert.Equal(2, s.Devices.Count);

        fake.Fail("cloud_device_rename", "cloud_error", "El nombre ya existe.");
        await s.RenameAsync(s.Devices[0], "Repetido");
        Assert.Equal("El nombre ya existe.", Words.Notice(s.Notice!));
        Assert.Equal(AccountPhase.SignedIn, s.Phase);

        fake.Fail("cloud_device_rename", "device_revoked", "La cuenta revocó esta máquina.");
        await s.RenameAsync(s.Devices[1], "Otro");
        Assert.Equal(AccountPhase.SignedOut, s.Phase);
        Assert.Equal(AccountNoticeKind.Revoked, s.Notice!.Kind);
        Assert.False(s.Busy);
    }

    [Fact]
    public async Task RenameRevokeAndLogout()
    {
        var fake = new FakeAccount(loggedIn: true);
        var s = await SignedIn(fake);
        var other = s.Devices.Single(d => !d.Current);
        await s.RenameAsync(other, "  PC grande ");
        Assert.Equal("PC grande", s.Devices.Single(d => !d.Current).Name);
        await s.RenameAsync(s.Devices[0], "   ");
        Assert.Single(fake.ParamsOf("cloud_device_rename"));
        await s.RevokeAsync(other);
        Assert.Equal(FakeAccount.ThisMachine, Assert.Single(s.Devices).KeyThumbprint);
        fake.SetSpace("no_space");
        await s.CreateSpaceAsync();
        await s.LogoutAsync();
        Assert.Equal(AccountPhase.SignedOut, s.Phase);
        Assert.Empty(s.Devices);
        Assert.True(s.Space is null && s.Sync is null && s.Publishing is null && s.Creation is null, "nothing of the session stays");
    }

    [Fact]
    public async Task RevokingThisMachineTakesItOutOfTheAccount()
    {
        var s = await SignedIn(new FakeAccount(loggedIn: true));
        await s.RevokeAsync(s.ThisMachine!);
        Assert.Equal(AccountPhase.SignedOut, s.Phase);
        Assert.Empty(s.Devices);
    }

    [Fact]
    public async Task WithoutTheCapabilityThereIsNoAccountAndNothingIsAsked()
    {
        var fake = new FakeAccount(capabilities: ["devices_v1", "lights_v1"]);
        var s = Store(fake);
        Assert.False(s.IsAvailable);
        await s.RefreshAsync();
        Assert.Equal(AccountPhase.Unknown, s.Phase);
        Assert.Empty(fake.Received);
        Assert.False(new SuiteAccountStore(null).IsAvailable);

        // The agent goes away with the page open.
        var gone = new FakeAccount(loggedIn: true);
        var open = await SignedIn(gone);
        gone.Announce();
        await open.RefreshAsync();
        Assert.False(open.IsAvailable);
        Assert.Empty(open.Devices);
    }

    [Fact]
    public async Task WithoutTheSpaceNothingOfItIsAsked()
    {
        var fake = new FakeAccount(loggedIn: true);
        var s = await SignedIn(fake, space: false);
        Assert.True(s.Space is null && s.Sync is null && s.Publishing is null);
        Assert.Equal(["cloud_state", "cloud_devices"], fake.Received.Select(r => r.Method));
    }

    [Fact]
    public async Task MakingTheKeyShowsTheWordsOnceAndUploadsOnlyWhenConfirmed()
    {
        var fake = new FakeAccount(loggedIn: true);
        fake.SetSpace("no_space");
        var s = await SignedIn(fake);
        Assert.Equal(SpaceHere.NoSpace, s.Space!.Here);
        Assert.Null(s.Space.Epoch);
        await s.CreateSpaceAsync();
        Assert.Equal(FakeAccount.RecoveryWords, s.Creation!.Words);
        Assert.DoesNotContain("semana", s.Creation.ToString());
        Assert.Empty(fake.ParamsOf("cloud_space_create_confirm"));

        fake.Fail("cloud_space_create_confirm", "cloud_unreachable", "Sin red.");
        await s.ConfirmCreationAsync();
        Assert.NotNull(s.Creation);
        Assert.Equal(AccountNoticeKind.Offline, s.Notice!.Kind);
        fake.Fail("cloud_space_create_confirm", null);

        // Uploaded, even if the reading after it fails.
        fake.Fail("cloud_devices", "cloud_unreachable", "Sin red.");
        await s.ConfirmCreationAsync();
        Assert.Null(s.Creation);
        fake.Fail("cloud_devices", null);
        await s.RefreshAsync();
        Assert.Equal(SpaceHere.Ready, s.Space!.Here);
        Assert.Equal(1, s.Space.Epoch);
    }

    [Fact]
    public async Task CancellingTheKeyDropsTheWords()
    {
        var fake = new FakeAccount(loggedIn: true);
        fake.SetSpace("no_space");
        var s = await SignedIn(fake);
        await s.CreateSpaceAsync();
        s.CancelCreation();
        Assert.Null(s.Creation);
        await s.RefreshAsync();
        Assert.Equal(SpaceHere.NoSpace, s.Space!.Here);
    }

    [Fact]
    public async Task RecoveringCountsTheWordsBeforeAskingTheAgent()
    {
        var fake = new FakeAccount(loggedIn: true);
        fake.SetSpace("needs_approval");
        var s = await SignedIn(fake);
        Assert.False(await s.RecoverAsync("semana obra demora"));
        Assert.Equal("Son 24 palabras; escribiste 3.", Words.Notice(s.Notice!));
        Assert.Empty(fake.ParamsOf("cloud_space_recover"));

        var typed = string.Join("\r\n", FakeAccount.RecoveryWords.Select((w, i) => $"{i + 1}. {w.ToUpperInvariant()}"));
        Assert.Equal(FakeAccount.RecoveryWords, SuiteAccountStore.WordsIn(typed));
        Assert.True(await s.RecoverAsync(typed));
        Assert.Equal(SpaceHere.Ready, s.Space!.Here);
        Assert.Equal(string.Join(' ', FakeAccount.RecoveryWords), (string?)fake.ParamsOf("cloud_space_recover")[0]["words"]);
    }

    [Fact]
    public async Task ANewDeviceIsApprovedWithTheWordsShownOrRejected()
    {
        var fake = new FakeAccount(loggedIn: true);
        fake.AddPending("Tablet", "android", FakeAccount.OtherMachine, ["uno", "dos", "tres", "cuatro", "cinco", "seis"]);
        var s = await SignedIn(fake);
        var phone = s.Space!.Pending[0];
        Assert.Equal(FakeAccount.PhoneWords, phone.Words);

        await s.ApproveAsync(phone with { Words = ["uno", "dos", "tres", "cuatro", "cinco", "seis"] });
        Assert.Equal("Las palabras no son las de esa llave.", Words.Notice(s.Notice!));
        Assert.Equal(2, s.Space!.Pending.Count);

        await s.ApproveAsync(phone);
        Assert.Null(s.Notice);
        Assert.Equal(["PC de prueba", "iPhone"], s.Space!.Holders.Select(h => h.Name));
        await s.RejectAsync(Assert.Single(s.Space.Pending));
        Assert.Empty(s.Space!.Pending);
        Assert.Equal(2, s.Space.Holders.Count);
    }

    [Fact]
    public async Task NotesOfOtherDevicesAndWhatThisMachinePublishes()
    {
        var fake = new FakeAccount(loggedIn: true);
        fake.AddFeed("notas", items: 3);
        fake.AddFeed("notas", deviceId: "otro-telefono", name: "iPhone viejo", state: "paused", active: false);
        var s = await SignedIn(fake);
        Assert.Null(s.Sync!.LastPollAt);
        await s.SyncNowAsync();
        Assert.Equal(1, fake.SyncNowCalls);
        Assert.NotNull(s.Sync!.LastPollAt);
        var old = s.Sync.Feeds.Single(f => !f.Device.Active);
        Assert.Contains("en pausa", Words.Details(old, DateTimeOffset.UtcNow));
        await s.ForgetAsync(old);
        Assert.Equal("iPhone", Assert.Single(s.Sync!.Feeds).Device.Name);
        await s.SetSyncAsync(false);
        Assert.False(s.Sync!.Enabled);

        await s.SetPublishingAsync("notas", true, withHistory: true);
        Assert.Equal(PublishHistory.All, Assert.Single(s.Publishing!.Apps).History);
        await s.SetPublishingAsync("notas", false);
        Assert.Empty(s.Publishing!.Apps);
        Assert.Equal(["notas"], s.Publishing.Off);
    }

    [Fact]
    public async Task AnOlderAgentShowsWhatItKnowsWithoutANotice()
    {
        var fake = new FakeAccount(loggedIn: true);
        fake.Fail("cloud_publish_state", "unknown_method", "cloud_publish_state");
        var s = await SignedIn(fake);
        Assert.True(s.SpaceSupported && s.Space is not null && s.Publishing is null && s.Notice is null);
        fake.Fail("cloud_space_state", "unknown_method", "cloud_space_state");
        await s.RefreshAsync();
        Assert.True(!s.SpaceSupported && s.Space is null && s.Notice is null);
    }

    [Fact]
    public async Task ALoginWhoseDevicesFailIsStillALogin()
    {
        var fake = new FakeAccount();
        var s = Store(fake);
        fake.Fail("cloud_devices", "cloud_unreachable", "Sin red.");
        await s.LoginAsync();
        fake.FinishLogin();
        await s.LoginFinishedAsync();
        Assert.Equal(AccountPhase.SignedIn, s.Phase);
        Assert.Equal(AccountNoticeKind.Offline, s.Notice!.Kind);
        Assert.False(s.IsWaiting);
    }

    [Fact]
    public async Task DocumentsGoOutOnlyWhenTurnedOnAndAreReadUntrusted()
    {
        var fake = new FakeAccount(loggedIn: true);
        var client = new AccountClient(fake);
        const string doc = AccountClient.ProjectsSnapshot;
        var refused = await Assert.ThrowsAsync<AccountException>(() => client.PublishDocAsync(doc, []));
        Assert.Equal("not_enabled", refused.Code);
        Assert.True(await client.SetDocPublishingAsync(doc, true));
        Assert.True((await client.PublishDocAsync(doc, new() { ["n"] = 1 })).Published);
        Assert.False((await client.PublishDocAsync(doc, new() { ["n"] = 1 })).Published);
        fake.HoldDocTurns(true);
        Assert.True((await client.PublishDocAsync(doc, new() { ["n"] = 2 })) is { Waiting: true, DueAt: not null });
        fake.AddForeignDoc(doc, new() { ["n"] = 3 });
        var read = Assert.Single((await client.ReadDocsAsync(doc)).Docs);
        Assert.Equal(3, read.DocumentUntrusted.GetProperty("n").GetInt32());
        await Assert.ThrowsAsync<AccountException>(() => client.ReadDocsAsync("Malo/1"));
    }

    [Fact]
    public void ThumbprintsAndDocumentNames()
    {
        Assert.True(AccountClient.IsThumbprint(FakeAccount.ThisMachine));
        Assert.False(AccountClient.IsThumbprint(FakeAccount.ThisMachine[1..]));
        Assert.False(AccountClient.IsThumbprint(new string('á', 43)));
        Assert.True(AccountClient.IsDoc("a/1") && AccountClient.IsDoc("nu9ve-projects-snapshot/123456"));
        foreach (var bad in new[] { "", "/", "a", "a/", "/1", "A/1", "1a/1", "a/1234567", "a/x", "a/1/2", new string('a', 65) + "/1" })
            Assert.False(AccountClient.IsDoc(bad), bad);
    }

    [Fact]
    public async Task AnAnswerWithoutItsShapeIsAnErrorThatNeverRepeatsWhatItBrought()
    {
        foreach (var bad in new JsonNode?[] { null, new JsonArray(), new JsonObject(), new JsonObject { ["words"] = "secreto", ["token"] = "t" } })
        {
            var e = await Assert.ThrowsAsync<AccountException>(() => new AccountClient(new OneAnswer(bad)).CreateSpaceAsync());
            Assert.Equal("invalid_response", e.Code);
            Assert.DoesNotContain("secreto", e.Message);
        }
    }

    [Fact]
    public async Task TheAccountsLicensesComeByProductWithTheRevokedOnes()
    {
        var fake = new FakeAccount();
        var client = new AccountClient(fake);
        fake.SetLicense("a", "studio", "2027-12-07", "{\"signed\":1}\n");
        fake.SetLicense("b", "studio", "2026-12-07", null, revoked: true);
        fake.SetLicense("c", "other", "2027-01-01", "{}");
        var e = await Assert.ThrowsAsync<AccountException>(() => client.LicensesAsync("studio"));
        Assert.True(e.NeedsLogin);

        await client.LoginAsync(openBrowser: false);
        fake.FinishLogin();
        var own = await client.LicensesAsync("studio");
        Assert.Equal(["a", "b"], own.Select(l => l.Id));
        Assert.Equal(("2027-12-07", "{\"signed\":1}\n", false), (own[0].UpdatesUntil, own[0].File, own[0].Revoked));
        Assert.Equal((null, true), (own[1].File, own[1].Revoked));
        Assert.Equal("""{"product":"studio"}""", fake.ParamsOf("cloud_licenses")[^1].ToJsonString());
        Assert.Equal(3, (await client.LicensesAsync()).Count);
        Assert.Equal("{}", fake.ParamsOf("cloud_licenses")[^1].ToJsonString());

        // The same id again replaces it: refunded meanwhile.
        fake.SetLicense("a", "studio", "2027-12-07", null, revoked: true);
        Assert.All(await client.LicensesAsync("studio"), l => Assert.True(l.Revoked));
        fake.RemoveLicenses();
        Assert.Empty(await client.LicensesAsync());

        fake.Fail("cloud_licenses", "unknown_method");
        Assert.Equal("unknown_method", (await Assert.ThrowsAsync<AccountException>(() => client.LicensesAsync())).Code);
    }

    [Fact]
    public async Task ALicenseWithoutAccountIsKeptInTheAccount()
    {
        var fake = new FakeAccount(loggedIn: true);
        fake.SetClaim("a", "studio", "2027-12-07", "{\"signed\":1}\n");
        var client = new AccountClient(fake);
        var e = await Assert.ThrowsAsync<AccountException>(() => client.ClaimLicenseAsync("{}"));
        Assert.Equal("missing_scope", e.Code);
        Assert.False(e.NeedsLogin);

        var s = Store(fake);
        await s.LoginAsync(openBrowser: false, claim: true);
        Assert.Equal("""{"open_browser":false,"restart":true,"claim":true}""", Assert.Single(fake.ParamsOf("cloud_login")).ToJsonString());
        fake.FinishLogin();
        await s.LoginFinishedAsync();

        var kept = await client.ClaimLicenseAsync("{\"license\":1}\n");
        Assert.Equal(("a", "studio", "2027-12-07", "{\"signed\":1}\n"), (kept.Id, kept.Product, kept.UpdatesUntil, kept.File));
        Assert.False(kept.Revoked);
        Assert.Equal("{\"license\":1}\n", (string?)fake.ParamsOf("cloud_license_claim")[^1]["file"]);

        Assert.Equal("a", Assert.Single(await client.LicensesAsync("studio")).Id);

        fake.Fail("cloud_license_claim", "already_claimed", "Esa licencia ya es de otra cuenta.");
        Assert.Equal("already_claimed", (await Assert.ThrowsAsync<AccountException>(() => client.ClaimLicenseAsync("{}"))).Code);
    }

    [Fact]
    public void TimesInWords()
    {
        var now = DateTimeOffset.Parse("2026-12-14T12:00:00Z", System.Globalization.CultureInfo.InvariantCulture);
        Assert.Equal("ahora", Words.Ago("2026-12-14T11:59:30Z", now));
        Assert.Equal("ahora", Words.Ago("2026-12-14T12:05:00Z", now));
        Assert.Equal("hace 5 min", Words.Ago("2026-12-14T11:55:00Z", now));
        Assert.Equal("hace 3 h", Words.Ago("2026-12-14T09:00:00Z", now));
        Assert.Equal("1 day ago", new AccountTexts(English: true).Ago("2026-12-13T09:00:00Z", now));
        Assert.Null(Words.Ago(null, now));
        Assert.Null(Words.Ago("ayer", now));
    }

    sealed class OneAnswer(JsonNode? answer) : Nu9ve.Agent.IAgentLink
    {
        public bool Serves(string capability) => true;
        public Task<JsonNode?> CallAsync(string method, JsonObject p, string capability, TimeSpan timeout, CancellationToken cancel = default) =>
            Task.FromResult(answer?.DeepClone());
    }
}
