using System.Globalization;
using System.Runtime.InteropServices;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.Windows.AppLifecycle;
using Nu9ve.Shell;

namespace Nu9ve.WinUI;

// windows-app-v1 §8: un ejecutable, una ventana, y la segunda apertura va a la que ya está. Los papeles, la clave de la
// instancia y los argumentos son de cada app, que los decide en su Main antes de llamar aquí.

/// <summary>
/// The start of an app: what its <c>Main</c> does after <c>WinRT.ComWrappersSupport.InitializeComWrappers()</c> and
/// <see cref="Storage.Configure"/>. A second launch goes to the instance that is open, before any XAML; and what fails
/// before there is a window, which nobody would see, stays in <see cref="ErrorFile"/>.
/// </summary>
public static partial class AppEntry
{
    /// <summary>In <see cref="Storage.Root"/>: when, and what failed the last time the app could not start.</summary>
    public const string ErrorFile = "last-start-error.txt";

    /// <summary>How long a second launch waits for the first one to take what it brings: one that hangs does not hold it.</summary>
    public static readonly TimeSpan RedirectLimit = TimeSpan.FromSeconds(10);

    /// <summary>Opens the app, or hands this launch to the instance that is already open. Returns the exit code of <c>Main</c>.</summary>
    /// <param name="instanceKey">One instance for each key; null: every launch is its own.</param>
    /// <param name="application">Makes the app, on its thread.</param>
    /// <param name="prepare">What goes after knowing that this is the instance that stays, and before XAML: its protocol, what opened it.</param>
    /// <param name="failed">
    /// Tells the person that it could not start, after it was kept: then the process ends with 1. Null: the error goes on,
    /// and Windows records that the app closed.
    /// </param>
    public static int Run(string? instanceKey, Func<Application> application, Action? prepare = null, Action<Exception>? failed = null)
    {
        if (instanceKey is not null && RedirectToExisting(instanceKey)) return 0;
        // The same error passes twice when the app fails to be made: inside XAML's start and out of it.
        Exception? told = null;
        void Tell(Exception error)
        {
            if (told is not null) return;
            told = error;
            Keep(error);
            failed?.Invoke(error);
        }
        try
        {
            prepare?.Invoke();
            Application.Start(_ =>
            {
                SynchronizationContext.SetSynchronizationContext(new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread()));
                try { application(); }
                catch (Exception error)
                {
                    Tell(error);
                    // Without an app there is nothing to run: XAML's loop must not stay.
                    throw;
                }
            });
        }
        catch (Exception error)
        {
            Tell(error);
            if (failed is null) throw;
            return 1;
        }
        return Environment.ExitCode;
    }

    /// <summary>
    /// Whether another instance has <paramref name="key"/>: it receives what opened this one (<c>AppInstance.Activated</c>)
    /// and may come to the front, and this process has to end. Never in QA: a capture does not take the person's window.
    /// </summary>
    public static bool RedirectToExisting(string key)
    {
        if (Storage.IsQa) return false;
        var main = AppInstance.FindOrRegisterForKey(key);
        if (main.IsCurrent) return false;
        var activation = AppInstance.GetCurrent().GetActivatedEventArgs();
        // Windows only lets the process the person just opened bring a window forward: this one passes that on.
        AllowSetForegroundWindow(main.ProcessId);
        // Off this thread, which is an STA and would block what it waits for.
        try { Task.Run(async () => await main.RedirectActivationToAsync(activation)).Wait(RedirectLimit); }
        catch (AggregateException error) { Keep(error.GetBaseException()); }
        return true;
    }

    /// <summary>Leaves <paramref name="error"/> in <see cref="ErrorFile"/>. Also for what fails later, while the app opens its first window.</summary>
    public static void Keep(Exception error) => Storage.Write(ErrorFile, $"{DateTimeOffset.UtcNow:O}\n{error}\n");

    /// <summary>For an app that only speaks Spanish: its dates and numbers too, with the person's region (<see cref="SpanishCulture"/>).</summary>
    public static void UseSpanish()
    {
        var current = CultureInfo.CurrentCulture;
        var spanish = SpanishCulture.For(current, RegionInfo.CurrentRegion.TwoLetterISORegionName);
        if (ReferenceEquals(spanish, current)) return;
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.DefaultThreadCurrentUICulture = spanish;
        CultureInfo.CurrentCulture = CultureInfo.CurrentUICulture = spanish;
    }

    [LibraryImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool AllowSetForegroundWindow(uint process);
}
