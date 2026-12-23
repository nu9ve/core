using System.Runtime.InteropServices;
using Nu9ve.Shell;
using Xunit;

namespace Nu9ve.Core.Tests;

public sealed partial class TaskbarIdentityTests
{
    [LibraryImport("user32.dll", EntryPoint = "CreateWindowExW", StringMarshalling = StringMarshalling.Utf16)]
    private static partial nint CreateWindow(int extended, string type, string name, int style, int x, int y, int width, int height, nint parent, nint menu, nint instance, nint data);

    [LibraryImport("user32.dll")]
    private static partial int DestroyWindow(nint window);

    [Fact]
    public void AWindowTakesItsOwnIdentityAndGivesItBack()
    {
        if (!OperatingSystem.IsWindows()) return;
        // Never shown: it has no WS_VISIBLE.
        var window = CreateWindow(0, "STATIC", "prueba", 0, 0, 0, 10, 10, 0, 0, 0, 0);
        Assert.NotEqual(0, window);
        try
        {
            Assert.Null(TaskbarIdentity.Read(window));
            var relaunch = TaskbarIdentity.ForPackage("app.prueba_abc!App", "original", "Prueba", @"C:\datos\original.ico");
            Assert.True(TaskbarIdentity.Set(window, relaunch));
            Assert.Equal("app.prueba_abc.App.original", TaskbarIdentity.Read(window));
            Assert.True(TaskbarIdentity.Clear(window));
            Assert.Null(TaskbarIdentity.Read(window));
        }
        finally { _ = DestroyWindow(window); }
    }

    [Fact]
    public void APinOpensThePackageAndNotTheExecutable() =>
        Assert.Equal(@"explorer.exe shell:AppsFolder\app.prueba_abc!App", TaskbarIdentity.ForPackage("app.prueba_abc!App", "original", "Prueba", "x.ico").Command);

    [Fact]
    public void WithoutAPackageThereIsNoPackageId()
    {
        if (!OperatingSystem.IsWindows()) return;
        Assert.Null(TaskbarIdentity.PackageId());
    }

    [Fact]
    public void AWindowThatDoesNotExistIsRefused()
    {
        if (!OperatingSystem.IsWindows()) return;
        Assert.False(TaskbarIdentity.Clear(0));
    }

    [Fact]
    public void AnIdWindowsWouldRejectIsAnError() =>
        Assert.Throws<ArgumentException>(() => TaskbarIdentity.Set(0, new("con espacios", "x", "x", "x")));
}
