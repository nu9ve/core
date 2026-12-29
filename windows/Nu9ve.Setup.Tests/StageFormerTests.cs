using Nu9ve.Stage;
using Nu9ve.WinUI.Setup;
using Xunit;

namespace Nu9ve.Setup.Tests;

// windows-app-v1 §9: queda una sola versión también cuando la app cambia de firma o de identidad.
public class StageFormerTests
{
    static readonly PackageIdentity Mine = new("app.nu9ve.example", "1.1.0.0", "CN=new", "x64", 0);
    static InstalledPackage One(string name, string publisher, string label = "Example") => new(name, publisher, "1.0.0.0", label, $"{name}_1.0.0.0_{publisher}", @"C:\" + name);

    [Fact]
    public void AnotherSignerAndTheFormerIdentityAreReplacedAndNothingElse()
    {
        var signer = One("app.nu9ve.example", "CN=old");
        var renamed = One("app.nu9ve.before", "CN=old");
        InstalledPackage[] installed = [One("app.nu9ve.example", "CN=new"), signer, renamed, One("app.nu9ve.other", "CN=old")];
        Assert.Equal([signer, renamed], InstalledPackage.Replaced(installed, Mine, ["app.nu9ve.before"]));
        Assert.Equal([signer], InstalledPackage.Replaced(installed, Mine, []));
    }

    [Fact]
    public void EachOneIsRemovedAndThenWhatTheAppHasLeft()
    {
        List<InstalledPackage> there = [One("a", "CN=old", "Before"), One("b", "CN=old", "Example")];
        var (told, earlier) = (new List<string>(), true);
        StageWait? Then() => earlier ? new("Queda la de otro instalador", "La quito.") { Act = new("Quitarla", "La de otro instalador", "", () => { earlier = false; return null; }) { Unattended = true } } : null;
        var after = StageFormer.After(() => [.. there], _ => false, p => { there.Remove(p); return null; }, Then);
        Assert.Equal((null, null), StageWait.Settle(after, act => told.Add($"{act.Title}. {act.Text}")));
        Assert.Empty(there);
        Assert.False(earlier);
        Assert.Equal(3, told.Count);
        Assert.Contains("Before 1.0.0.0", told[0]);
    }

    [Fact]
    public void AnOpenOneIsNeverEndedAndIsOffered()
    {
        var (open, removed) = (true, 0);
        List<InstalledPackage> there = [One("a", "CN=old", "Before")];
        var after = StageFormer.After(() => [.. there], _ => open, p => { removed++; there.Remove(p); return null; }, null);
        var (left, why) = StageWait.Settle(after);
        Assert.Equal(0, removed);
        Assert.Contains("está abierta", why);
        open = false;
        Assert.Null(left!.Act!.Run());
        Assert.Null(after());
    }

    [Fact]
    public void WhatWindowsRefusesIsSaidOnce()
    {
        var times = 0;
        var after = StageFormer.After(() => [One("a", "CN=old")], _ => false, _ => { times++; return "Windows no la quitó."; }, null);
        Assert.Equal("Windows no la quitó.", StageWait.Settle(after).Why);
        Assert.Equal(1, times);
    }

    // Windows puede quitarla y no avisar nunca: la página no se queda esperando.
    [Fact]
    public async Task AnEndThatNeverComesDoesNotHoldThePage()
    {
        var (never, soon) = (new TaskCompletionSource().Task, TimeSpan.FromMilliseconds(5));
        var looks = 0;
        Assert.True(await InstalledPackage.RemovedAsync(never, () => ++looks == 3, soon, TimeSpan.FromMinutes(1)));
        Assert.False(await InstalledPackage.RemovedAsync(never, () => false, soon, TimeSpan.FromMilliseconds(40)));
        Assert.True(await InstalledPackage.RemovedAsync(Task.CompletedTask, () => false, soon, TimeSpan.Zero));
        await Assert.ThrowsAsync<IOException>(() => InstalledPackage.RemovedAsync(Task.FromException(new IOException()), () => false, soon, TimeSpan.Zero));
    }
}
