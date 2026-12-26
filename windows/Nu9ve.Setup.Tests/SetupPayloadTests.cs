using System.Security.Cryptography;
using Nu9ve.Stage;
using Xunit;

namespace Nu9ve.Setup.Tests;

// windows-app-v1 §9: lo que lleva dentro un Setup de un solo archivo, y lo que hace --quiet cuando algo estorba.
public sealed class SetupPayloadTests : IDisposable
{
    const string Certificate = "nu9ve-dev.cer";
    readonly DirectoryInfo root = Directory.CreateTempSubdirectory("nu9ve-payload-");
    readonly string package;

    public SetupPayloadTests() => package = Put("app-1.0.0.1-x64.msix", "paquete");

    public void Dispose()
    {
        // What it holds stays open until the Setup ends: here, until the collector runs.
        GC.Collect();
        GC.WaitForPendingFinalizers();
        try { root.Delete(recursive: true); } catch (IOException) { }
    }

    string Put(string name, string text)
    {
        var path = Path.Combine(root.FullName, name);
        File.WriteAllText(path, text);
        return path;
    }

    static string Hash(string path) => Convert.ToHexString(SHA256.HashData(File.ReadAllBytes(path)));

    [Fact]
    public void AWholePackageIsHeldAndNobodyElseWritesIt()
    {
        var payload = new SetupPayload(package, Hash(package).ToLowerInvariant());
        Assert.Null(payload.Hold("AppSetup.exe", Certificate));
        Assert.Equal("paquete", File.ReadAllText(package));
        if (OperatingSystem.IsWindows())
        {
            Assert.Throws<IOException>(() => File.WriteAllText(package, "otro"));
            Assert.Throws<IOException>(() => File.Delete(package));
            Assert.ThrowsAny<IOException>(() => Directory.Move(root.FullName, root.FullName + "-otra"));
        }
        GC.KeepAlive(payload);
    }

    [Fact]
    public void AChangedPackageAndOneWithoutAHashAreRefused()
    {
        Assert.Contains("AppSetup.exe", new SetupPayload(package, new string('0', 64)).Hold("AppSetup.exe", Certificate));
        Assert.NotNull(new SetupPayload(package, null).Hold("AppSetup.exe", Certificate));
    }

    [Fact]
    public void AMissingPackageIsSaidInWords() =>
        Assert.StartsWith("No pude leer", new SetupPayload(package + ".no", "00").Hold("AppSetup.exe", Certificate));

    [Fact]
    public void OnlyTheCertificateItWasBuiltWithIsAccepted()
    {
        var hash = Hash(package);
        var certificate = Put(Certificate, "certificado");
        Assert.Null(new SetupPayload(package, hash, Hash(certificate)).Hold("AppSetup.exe", Certificate));
        Assert.NotNull(new SetupPayload(package, hash, new string('0', 64)).Hold("AppSetup.exe", Certificate));
        // One that nobody put there is not offered either.
        Assert.NotNull(new SetupPayload(package, hash).Hold("AppSetup.exe", Certificate));
    }

    [Fact]
    public void AnAssemblyWithoutFactsCarriesNothing()
    {
        Assert.Null(SetupPayload.Of(typeof(SetupPayloadTests).Assembly, root.FullName));
        Assert.Null(SetupPayload.Of(null, root.FullName));
    }
}

public class StageWaitTests
{
    [Fact]
    public void NothingInTheWayInstalls() => Assert.Null(StageWait.Solve(() => null));

    [Fact]
    public void WithoutPermissionTheActNeverRuns()
    {
        var ran = false;
        var wait = new StageWait("Abierta", "Ciérrala y sigo aquí mismo.") { Act = new("Cerrar", "", "", () => { ran = true; return null; }) };
        Assert.Equal("Abierta. Ciérrala y sigo aquí mismo.", StageWait.Solve(() => wait));
        Assert.False(ran);
        Assert.Equal("Abierta. Ciérrala y vuelve a intentar.", StageWait.Solve(() => wait with { Unattended = "Ciérrala y vuelve a intentar." }));
    }

    [Fact]
    public void AnActThatMayRunIsTriedOnceAndAskedAgain()
    {
        var (open, times) = (true, 0);
        StageWait? Ask() => open ? new("Abierta", "Ciérrala.") { Act = new("Cerrar", "", "", () => { times++; open = false; return null; }) { Unattended = true } } : null;
        Assert.Null(StageWait.Solve(Ask));
        Assert.Equal(1, times);

        var stuck = new StageWait("Abierta", "Ciérrala.") { Act = new("Cerrar", "", "", () => { times++; return null; }) { Unattended = true } };
        Assert.Equal("Abierta. Ciérrala.", StageWait.Solve(() => stuck));
        Assert.Equal(2, times);
        Assert.Equal("No responde.", StageWait.Solve(() => stuck with { Act = stuck.Act with { Run = () => "No responde." } }));
    }

    [Fact]
    public void WhatIsPartOfInstallingIsDoneAfterIt()
    {
        var (old, told) = (true, "");
        StageWait? Ask() => old ? new("Queda la anterior", "La quito.") { Act = new("Quitarla", "Quitando la anterior", "", () => { old = false; return null; }) { Unattended = true } } : null;
        Assert.Equal((null, null), StageWait.Settle(Ask, act => told = act.Title));
        Assert.False(old);
        Assert.Equal("Quitando la anterior", told);
        Assert.Equal((null, null), StageWait.Settle(() => null, _ => throw new InvalidOperationException()));
    }

    [Fact]
    public void WhatIsLeftAfterInstallingIsOffered()
    {
        var ran = false;
        var offer = new StageWait("Queda la anterior", "Puedo quitarla.") { Act = new("Quitarla", "", "", () => { ran = true; return null; }) };
        Assert.Equal((offer, null), StageWait.Settle(() => offer));
        Assert.False(ran);
        var stuck = offer with { Act = new("Quitarla", "", "", () => "Está abierta.") { Unattended = true } };
        Assert.Equal((stuck, "Está abierta."), StageWait.Settle(() => stuck));
    }
}
