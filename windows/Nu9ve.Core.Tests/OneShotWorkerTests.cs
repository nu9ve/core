using System.Diagnostics;
using Nu9ve.Engine;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>
/// The one-shot worker with fake workers: a shell script on macOS and Linux, PowerShell on Windows. The Job Object
/// itself runs only on Windows; elsewhere the last step kills the process tree, so the flow is the same.
/// </summary>
public class OneShotWorkerTests
{
    const string CancelVariable = "NU9VE_TEST_CANCEL_FILE";

    static OneShotRequest Worker(string unix, string windows, string request = """{"id":1,"method":"m"}""") =>
        OperatingSystem.IsWindows()
            ? new OneShotRequest("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", windows], request)
            : new OneShotRequest("/bin/sh", ["-c", unix], request);

    [Fact]
    public async Task AnswersAndExits()
    {
        var request = Worker(
            """line=$(cat); printf '{"id":1,"ok":true,"data":%s}' "$line" """,
            """$line = [Console]::In.ReadToEnd(); [Console]::Out.Write('{"id":1,"ok":true,"data":' + $line + '}')""");
        var result = await OneShotWorker.RunAsync(request);
        Assert.Equal(OneShotEnd.Exited, result.End);
        Assert.Equal(0, result.ExitCode);
        Assert.Equal("""{"id":1,"ok":true,"data":{"id":1,"method":"m"}}""", result.Output);
    }

    [Fact]
    public async Task ACooperativeWorkerStopsWithinTheGrace()
    {
        var request = Worker(
            """cat >/dev/null; while [ ! -f "$NU9VE_TEST_CANCEL_FILE" ]; do sleep 0.05; done; printf '{"id":1,"ok":false,"error":{"code":"cancelled","message":"paused"}}'; exit 1""",
            """[Console]::In.ReadToEnd() | Out-Null; while (-not (Test-Path $env:NU9VE_TEST_CANCEL_FILE)) { Start-Sleep -Milliseconds 50 }; [Console]::Out.Write('{"id":1,"ok":false,"error":{"code":"cancelled","message":"paused"}}'); exit 1""")
            with { CancelFileVariable = CancelVariable, GracePeriod = TimeSpan.FromSeconds(10) };
        using var cancel = new CancellationTokenSource(TimeSpan.FromMilliseconds(300));
        var clock = Stopwatch.StartNew();
        var result = await OneShotWorker.RunAsync(request, cancel.Token);
        Assert.Equal(OneShotEnd.Cancelled, result.End);
        Assert.Contains("\"cancelled\"", result.Output);
        Assert.Equal(1, result.ExitCode);
        Assert.True(clock.Elapsed < TimeSpan.FromSeconds(8), clock.Elapsed.ToString());
    }

    [Fact]
    public async Task AStubbornWorkerIsCutAfterTheGrace()
    {
        var request = Worker(
            """trap '' TERM; cat >/dev/null; printf partial; while :; do sleep 1; done""",
            """[Console]::In.ReadToEnd() | Out-Null; [Console]::Out.Write('partial'); while ($true) { Start-Sleep -Seconds 1 }""")
            with { CancelFileVariable = CancelVariable, GracePeriod = TimeSpan.FromMilliseconds(300) };
        using var cancel = new CancellationTokenSource(TimeSpan.FromMilliseconds(200));
        var clock = Stopwatch.StartNew();
        var result = await OneShotWorker.RunAsync(request, cancel.Token);
        Assert.Equal(OneShotEnd.Terminated, result.End);
        // Nothing a cut worker wrote counts.
        Assert.Equal("", result.Output);
        Assert.True(clock.Elapsed < TimeSpan.FromSeconds(8), clock.Elapsed.ToString());
    }

    [Fact]
    public async Task WithoutACancelFileACancelCutsAtOnce()
    {
        var request = Worker("""cat >/dev/null; sleep 30""", """[Console]::In.ReadToEnd() | Out-Null; Start-Sleep -Seconds 30""")
            with { GracePeriod = TimeSpan.FromSeconds(20) };
        using var cancel = new CancellationTokenSource(TimeSpan.FromMilliseconds(200));
        var clock = Stopwatch.StartNew();
        var result = await OneShotWorker.RunAsync(request, cancel.Token);
        Assert.Equal(OneShotEnd.Terminated, result.End);
        Assert.True(clock.Elapsed < TimeSpan.FromSeconds(8), clock.Elapsed.ToString());
    }

    [Fact]
    public async Task TheCancelFileIsAbsentAtStartAndRemovedAfter()
    {
        var folder = Directory.CreateTempSubdirectory("nu9ve-oneshot-").FullName;
        try
        {
            var request = Worker(
                """cat >/dev/null; if [ -e "$NU9VE_TEST_CANCEL_FILE" ]; then printf exists; else printf "$NU9VE_TEST_CANCEL_FILE"; fi""",
                """[Console]::In.ReadToEnd() | Out-Null; if (Test-Path $env:NU9VE_TEST_CANCEL_FILE) { [Console]::Out.Write('exists') } else { [Console]::Out.Write($env:NU9VE_TEST_CANCEL_FILE) }""")
                with { CancelFileVariable = CancelVariable, CancelDirectory = folder };
            var result = await OneShotWorker.RunAsync(request);
            Assert.Equal(OneShotEnd.Exited, result.End);
            Assert.StartsWith(Path.Combine(folder, "nu9ve-cancel-"), result.Output);
            Assert.Empty(Directory.GetFiles(folder));
        }
        finally
        {
            Directory.Delete(folder, recursive: true);
        }
    }

    [Fact]
    public async Task CuttingAlsoEndsTheWorkersChildren()
    {
        var folder = Directory.CreateTempSubdirectory("nu9ve-oneshot-").FullName;
        var pidFile = Path.Combine(folder, "child");
        try
        {
            var request = Worker(
                $"""cat >/dev/null; sleep 30 & echo $! > '{pidFile}'; wait""",
                $"""[Console]::In.ReadToEnd() | Out-Null; $child = Start-Process -FilePath powershell.exe -ArgumentList '-NoProfile','-Command','Start-Sleep -Seconds 30' -PassThru -WindowStyle Hidden; Set-Content -Path '{pidFile}' -Value $child.Id; Wait-Process -Id $child.Id""");
            using var cancel = new CancellationTokenSource();
            var run = OneShotWorker.RunAsync(request, cancel.Token);
            var deadline = DateTime.UtcNow.AddSeconds(10);
            while (!(File.Exists(pidFile) && File.ReadAllText(pidFile).Trim().Length > 0) && DateTime.UtcNow < deadline) await Task.Delay(20);
            var child = int.Parse(File.ReadAllText(pidFile).Trim());
            cancel.Cancel();
            var result = await run;
            Assert.Equal(OneShotEnd.Terminated, result.End);
            await Task.Delay(200);
            Assert.False(IsRunning(child), $"child {child} survived");
        }
        finally
        {
            Directory.Delete(folder, recursive: true);
        }
    }

    static bool IsRunning(int pid)
    {
        try
        {
            using var process = Process.GetProcessById(pid);
            return !process.HasExited;
        }
        catch (ArgumentException)
        {
            return false;
        }
    }
}
