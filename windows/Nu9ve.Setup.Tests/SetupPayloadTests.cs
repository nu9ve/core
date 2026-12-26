using System.IO.Compression;
using System.Security.Cryptography;
using Nu9ve.Stage;
using Xunit;

namespace Nu9ve.Setup.Tests;

// windows-app-v1 §9: lo que lleva dentro un Setup de un solo archivo, y lo que hace --quiet cuando algo estorba.
public sealed class SetupPayloadTests : IDisposable
{
    const string Name = "app-1.0.0.1-x64.msix", Certificate = "nu9ve-dev.cer";
    const string Manifest = """<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"><Identity Name="app.nu9ve.example" Version="1.0.0.1" Publisher="CN=x" ProcessorArchitecture="x64" /></Package>""";
    readonly DirectoryInfo root = Directory.CreateTempSubdirectory("nu9ve-payload-");
    readonly byte[] package = Msix();
    readonly string certificate;

    public SetupPayloadTests() => File.WriteAllText(certificate = In(Certificate), "certificado");

    public void Dispose() => root.Delete(recursive: true);

    string In(string name) => Path.Combine(root.FullName, name);

    string Out => In("fuera");

    static string Hash(byte[] bytes) => Convert.ToHexString(SHA256.HashData(bytes));

    static byte[] Msix()
    {
        using var file = new MemoryStream();
        using (var zip = new ZipArchive(file, ZipArchiveMode.Create, leaveOpen: true))
        {
            using var entry = new StreamWriter(zip.CreateEntry("AppxManifest.xml").Open());
            entry.Write(Manifest);
        }
        return file.ToArray();
    }

    /// <summary>An .exe as package-msix.ps1 leaves it, and as signtool does: the signature at the end and its place in the header.</summary>
    string Setup(byte[] inside, bool signed = false, bool marked = true)
    {
        var exe = File.ReadAllBytes(typeof(SetupPayloadTests).Assembly.Location).ToList();
        exe.AddRange(new byte[(8 - (exe.Count + inside.Length) % 8) % 8]);
        exe.AddRange(inside);
        exe.AddRange(BitConverter.GetBytes((long)inside.Length));
        exe.AddRange(marked ? SetupPayload.Mark.ToArray() : new byte[SetupPayload.Mark.Length]);
        Assert.Equal(0, exe.Count % 8);
        var bytes = exe.ToArray();
        if (signed)
        {
            var optional = BitConverter.ToInt32(bytes, 0x3c) + 24;
            var directory = optional + (BitConverter.ToUInt16(bytes, optional) == 0x20b ? 144 : 128);
            BitConverter.GetBytes(bytes.Length).CopyTo(bytes, directory);
            BitConverter.GetBytes(4096).CopyTo(bytes, directory + 4);
            bytes = [.. bytes, .. RandomNumberGenerator.GetBytes(4096)];
        }
        var path = In($"{Guid.NewGuid():N}-AppSetup.exe");
        File.WriteAllBytes(path, bytes);
        return path;
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void WhatItCarriesIsReadWithoutTakingItOut(bool signed)
    {
        using var payload = new SetupPayload(Setup(package, signed), Name, Hash(package), Out);
        Assert.Equal(("app.nu9ve.example", "1.0.0.1", (long)package.Length), payload.Identity() is { } one ? (one.Name, one.Version, one.Bytes) : default);
        using (var inside = payload.Open()!)
        using (var copy = new MemoryStream())
        {
            inside.CopyTo(copy);
            Assert.Equal(package, copy.ToArray());
        }
        Assert.False(Directory.Exists(Out));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void AWholePackageIsTakenOutHeldAndDeletedAtTheEnd(bool signed)
    {
        var payload = new SetupPayload(Setup(package, signed), Name, Hash(package).ToLowerInvariant(), Out);
        Assert.Null(payload.Prepare());
        Assert.Null(payload.Prepare());
        Assert.Equal(Path.Combine(Out, Name), payload.Package);
        Assert.Equal(package, File.ReadAllBytes(payload.Package));
        if (OperatingSystem.IsWindows())
        {
            Assert.Throws<IOException>(() => File.WriteAllText(payload.Package, "otro"));
            Assert.Throws<IOException>(() => File.Delete(payload.Package));
            Assert.ThrowsAny<IOException>(() => Directory.Move(Out, Out + "-otra"));
        }
        payload.Dispose();
        Assert.False(Directory.Exists(Out));
    }

    [Fact]
    public async Task ClosingInTheMiddleLeavesNothing()
    {
        var payload = new SetupPayload(Setup(RandomNumberGenerator.GetBytes(48 << 20)), Name, new string('0', 64), Out);
        var taking = Task.Run(payload.Prepare);
        SpinWait.SpinUntil(() => File.Exists(payload.Package) || taking.IsCompleted, TimeSpan.FromSeconds(20));
        payload.Dispose();
        Assert.False(Directory.Exists(Out));
        Assert.NotNull(await taking);
        Assert.False(Directory.Exists(Out));
        // Once closed it takes nothing out again.
        Assert.NotNull(payload.Prepare());
        Assert.False(Directory.Exists(Out));
    }

    [Fact]
    public void AChangedPackageAndOneWithoutAHashAreRefused()
    {
        var changed = (byte[])package.Clone();
        changed[^30] ^= 1;
        foreach (var (inside, hash) in new[] { (changed, Hash(package)), (package, (string?)null) })
        {
            using var payload = new SetupPayload(Setup(inside), Name, hash, Out);
            Assert.Contains("AppSetup.exe", payload.Prepare());
            Assert.False(Directory.Exists(Out));
        }
    }

    [Fact]
    public void ASetupThatLostItsPackageSaysSo()
    {
        var cut = Setup(package);
        File.WriteAllBytes(cut, File.ReadAllBytes(cut)[..^40]);
        foreach (var executable in new[] { Setup(package, marked: false), cut, certificate, In("no.exe") })
        {
            using var payload = new SetupPayload(executable, Name, Hash(package), Out);
            Assert.Null(payload.Open());
            Assert.Null(payload.Identity());
            Assert.Contains("dañado", payload.Prepare());
        }
    }

    [Fact]
    public void OnlyTheCertificateItWasBuiltWithIsAccepted()
    {
        var (executable, hash) = (Setup(package), Hash(package));
        using (var payload = new SetupPayload(executable, Name, hash, Out, certificate, Hash(File.ReadAllBytes(certificate))))
        {
            Assert.Null(payload.Prepare());
            Assert.Equal("certificado", File.ReadAllText(Path.Combine(Out, Certificate)));
        }
        using (var payload = new SetupPayload(executable, Name, hash, Out, certificate, new string('0', 64))) Assert.Contains("dañado", payload.Prepare());
        // One that nobody put there is not offered either.
        Directory.CreateDirectory(Out);
        File.WriteAllText(Path.Combine(Out, Certificate), "otro");
        using (var payload = new SetupPayload(executable, Name, hash, Out, certificate)) Assert.Contains("dañado", payload.Prepare());
    }

    [Fact]
    public void WhatACutShortSetupLeftIsSweptAndNothingElse()
    {
        string Left(string name, int days)
        {
            var folder = Directory.CreateDirectory(Path.Combine(root.FullName, "nu9ve-setup", name));
            File.WriteAllText(Path.Combine(folder.FullName, Name), "");
            folder.CreationTimeUtc = DateTime.UtcNow.AddDays(-days);
            return folder.FullName;
        }
        var (old, recent, other) = (Left(Guid.NewGuid().ToString("N"), 2), Left(Guid.NewGuid().ToString("N"), 0), Left("otra", 2));
        SetupPayload.Sweep(root.FullName);
        // Only Windows lets a folder say it was created another day.
        if (OperatingSystem.IsWindows()) Assert.False(Directory.Exists(old));
        Assert.True(Directory.Exists(recent));
        Assert.True(Directory.Exists(other));
        SetupPayload.Sweep(In("no"));
    }

    [Fact]
    public void AnAssemblyWithoutFactsCarriesNothing()
    {
        Assert.Null(SetupPayload.Of(typeof(SetupPayloadTests).Assembly, "AppSetup.exe", root.FullName, root.FullName, Certificate));
        Assert.Null(SetupPayload.Of(null, "AppSetup.exe", root.FullName, root.FullName, Certificate));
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
