using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Nu9ve.Shell;
using Nu9ve.WinUI.Setup;

namespace Nu9ve.Stage;

/// <summary>
/// The way in of a Setup with a <see cref="StageWindow"/>: <c>AppSetup.exe [--package app.msix] [--quiet] [--skin id]
/// [--demo]</c>. With <c>--quiet</c> there is no window: it installs, writes one line on the console that launched it and
/// returns <see cref="InstallerExit"/>. The app's <c>Main</c> calls <see cref="Run"/> and its <c>OnLaunched</c>, <see cref="Open"/>.
/// </summary>
public static class StageSetup
{
    static StageSpec? spec;
    static InstallerArguments arguments = InstallerArguments.Parse([]);
    static string? problem;
    static StageWindow? window;

    /// <summary>For a script that only looks at the window: it opens without sound.</summary>
    public const string SilentVariable = "NU9VE_SETUP_SILENT";

    /// <param name="executable">As it is written in the usage line.</param>
    /// <param name="packages">The packages a release puts beside the Setup, <c>app-*.msix</c>; null when the app has none yet.</param>
    /// <param name="application">Makes the app, whose <c>App.xaml</c> merges <c>XamlControlsResources</c>.</param>
    public static int Run(string[] args, string executable, string? packages, StageSpec setup, Func<Application> application)
    {
        spec = setup;
        var skins = setup.Styles.Select(s => s.Id).ToArray();
        var usage = SetupArguments.Usage(executable, packages?.Replace("-*", "") ?? "app.msix", skins);
        (arguments, problem) = SetupArguments.Resolve(args, usage, () => packages is null ? null : SetupArguments.PackageBeside(AppContext.BaseDirectory, packages), File.Exists, skins);
        if (args.Contains("--quiet")) return Quiet(executable);
        Application.Start(init =>
        {
            SynchronizationContext.SetSynchronizationContext(new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread()));
            var app = application();
            // What went wrong, for the console or the script that launched it; Windows closes the Setup as usual.
            app.UnhandledException += (_, e) => Console.Error.WriteLine(e.Exception);
        });
        return 0;
    }

    public static StageWindow Open()
    {
        window = new StageWindow(spec!, arguments, problem, Environment.GetEnvironmentVariable(SilentVariable) == "1");
        window.Activate();
        return window;
    }

    static int Quiet(string executable)
    {
        var (output, error) = QuietConsole.Open();
        var name = Path.GetFileNameWithoutExtension(executable);
        problem ??= PackageIdentity.Refusal(PackageIdentity.Read(arguments.Package!), arguments.Package!, spec!.Identity, spec.Voice.AppName);
        if (problem is not null)
        {
            error.WriteLine($"{name}: {problem}");
            return InstallerExit.InvalidArguments;
        }
        if (spec!.Before?.Invoke(arguments.Package!) is { } wait)
        {
            error.WriteLine($"{name}: {InstallerTexts.ExitName(InstallerExit.Failed)} · {wait.Title}. {wait.Text}");
            return InstallerExit.Failed;
        }
        using var cancel = new CancellationTokenSource();
        Console.CancelKeyPress += (_, e) => { e.Cancel = true; cancel.Cancel(); };
        var result = PackageInstaller.InstallAsync(arguments.Package!, spec!.Voice, null, cancel.Token).GetAwaiter().GetResult();
        (result.Code == InstallerExit.Installed ? output : error).WriteLine($"{name}: {InstallerTexts.ExitName(result.Code)} · {result.Message}");
        return result.Code;
    }
}
