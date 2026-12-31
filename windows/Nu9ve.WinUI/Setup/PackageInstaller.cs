using System.Diagnostics;
using System.Runtime.InteropServices;
using Nu9ve.Shell;
using Nu9ve.Stage;
using Windows.Management.Deployment;

namespace Nu9ve.WinUI.Setup;

/// <summary>What an install ended in; <see cref="HResult"/> is Windows' code when it failed (0 otherwise).</summary>
public sealed record InstallResult(int Code, string Message, int HResult = 0)
{
    /// <summary>Original deployment detail, so a window can translate its explanation after a language change.</summary>
    public string? DeploymentDetail { get; init; }
}

/// <summary>
/// The honest part of a suite Setup (windows-app-v1 §9): it installs with Windows' package API, the same as
/// Add-AppxPackage, reports the real deployment percentage, can be cancelled, and explains failures in words
/// (<see cref="InstallerTexts"/>). Nothing else is installed. The only step that needs administrator permission,
/// trusting the development certificate, is <see cref="TrustAsync"/>, and Windows asks the person for it.
/// </summary>
public static class PackageInstaller
{
    public static async Task<InstallResult> InstallAsync(string package, InstallerVoice voice, IProgress<double>? progress, CancellationToken cancellation)
    {
        var manager = new PackageManager();
        var options = new AddPackageOptions { ForceUpdateFromAnyVersion = false };
        try
        {
            var operation = manager.AddPackageByUriAsync(new Uri(Path.GetFullPath(package)), options);
            operation.Progress = (_, value) => progress?.Report(value.percentage / 100.0);
            using var registration = cancellation.Register(() => operation.Cancel());
            var result = await operation;
            var code = result.ExtendedErrorCode?.HResult ?? 0;
            return result.IsRegistered
                ? new(InstallerExit.Installed, InstallerTexts.Installed(voice))
                : new(InstallerExit.Failed, InstallerTexts.Explain(code, result.ErrorText, voice), code) { DeploymentDetail = result.ErrorText ?? "" };
        }
        catch (OperationCanceledException) { return Cancelled(voice); }
        catch (COMException) when (cancellation.IsCancellationRequested) { return Cancelled(voice); }
        catch (Exception error) when (error is COMException or IOException or UnauthorizedAccessException or ArgumentException)
        {
            return new(InstallerExit.Failed, InstallerTexts.Explain(error.HResult, error.Message, voice), error.HResult) { DeploymentDetail = error.Message };
        }
    }

    static InstallResult Cancelled(InstallerVoice voice) => new(InstallerExit.Cancelled, InstallerTexts.CancelledIn(voice));

    /// <summary>
    /// The version of the package <paramref name="identityName"/> installed for this person, or null (read-only). With
    /// <paramref name="publisher"/>, only the one of that signer: Windows does not update the one of another.
    /// </summary>
    public static string? InstalledVersion(string identityName, string? publisher = null) =>
        Installed(identityName).Where(p => publisher is null || p.Publisher == publisher)
            .OrderByDescending(p => Version.Parse(p.Version)).FirstOrDefault()?.Version;

    /// <summary>The packages with those identities that this person has, from any signer (read-only).</summary>
    public static InstalledPackage[] Installed(params string[] identityNames)
    {
        try
        {
            return [.. new PackageManager().FindPackagesForUser(string.Empty).Where(p => identityNames.Contains(p.Id.Name)).Select(Describe)];
        }
        catch (Exception error) when (error is UnauthorizedAccessException or COMException) { return []; }
    }

    static InstalledPackage Describe(Windows.ApplicationModel.Package package)
    {
        var (id, label, folder) = (package.Id, "", "");
        // One that is half removed answers its identity and nothing else.
        try { (label, folder) = (package.DisplayName, package.InstalledPath); }
        catch (Exception error) when (error is COMException or IOException or UnauthorizedAccessException) { }
        var v = id.Version;
        return new(id.Name, id.Publisher, $"{v.Major}.{v.Minor}.{v.Build}.{v.Revision}", label is "" ? id.Name : label, id.FullName, folder);
    }

    /// <summary>A process runs from that package's folder: the app, or something of it that another app opened.</summary>
    public static bool IsOpen(InstalledPackage package)
    {
        if (package.Folder is "") return false;
        var open = false;
        foreach (var process in Process.GetProcesses())
            using (process)
                try { open |= process.MainModule?.FileName?.StartsWith(package.Folder + Path.DirectorySeparatorChar, StringComparison.OrdinalIgnoreCase) == true; }
                catch (Exception error) when (error is System.ComponentModel.Win32Exception or InvalidOperationException) { } // Someone else's, or already gone.
        return open;
    }

    /// <summary>Removes a package for this person, as Settings does. Null, or why it could not. What the app keeps outside its package stays.</summary>
    public static async Task<string?> RemoveAsync(InstalledPackage package, StageLanguage language = StageLanguage.Es)
    {
        // Windows only tells the end to an operation someone keeps: awaited loose, .NET may collect it and the end never arrives.
        var manager = new PackageManager();
        var operation = manager.RemovePackageAsync(package.FullName);
        try
        {
            return await InstalledPackage.RemovedAsync(EndAsync(), Gone, TimeSpan.FromSeconds(1), TimeSpan.FromMinutes(2))
                ? null : language.Say($"Windows sigue quitando {package.Label} {package.Version} y no avisa que terminó. Si todavía la ves en Inicio, quítala en Configuración, Aplicaciones.",
                    $"Windows is still removing {package.Label} {package.Version} and does not say it finished. If you still see it in Start, remove it in Settings, Apps.");
        }
        catch (Exception error) when (error is COMException or UnauthorizedAccessException or ArgumentException) { return Gone() ? null : ByHand(package, error, language); }
        finally
        {
            GC.KeepAlive(operation);
            GC.KeepAlive(manager);
        }

        bool Gone() => !Installed(package.Name).Any(p => p.FullName == package.FullName);

        async Task EndAsync()
        {
            if ((await operation).ExtendedErrorCode is { HResult: < 0 } error) throw new COMException(error.Message, error.HResult);
        }
    }

    static string ByHand(InstalledPackage package, Exception error, StageLanguage language) =>
        language.Say($"Windows no quitó {package.Label} {package.Version} (0x{error.HResult:X8}). Hazlo en Configuración, Aplicaciones.",
            $"Windows did not remove {package.Label} {package.Version} (0x{error.HResult:X8}). Do it in Settings, Apps.");

    /// <summary>Opens the installed app from its entry in the app list, the same as Inicio. False when it could not.</summary>
    /// <param name="publisher">Only the one of that signer; null: the last one installed.</param>
    public static async Task<bool> OpenAsync(string identityName, string? publisher = null)
    {
        try { return await EntryAsync(identityName, publisher) is { } entry && await entry.LaunchAsync(); }
        catch (Exception error) when (error is UnauthorizedAccessException or COMException) { return false; }
    }

    /// <summary>
    /// Puts a shortcut to the installed app on this person's desktop, as dragging it there from Inicio does. One that is
    /// already there with that name stays as it is. Null, or why it is not there, in words.
    /// </summary>
    /// <param name="file">Its name, with <c>.lnk</c>.</param>
    public static async Task<string?> ShortcutAsync(string identityName, string publisher, string file, StageLanguage language = StageLanguage.Es)
    {
        try
        {
            if (await EntryAsync(identityName, publisher) is { } entry && await DesktopShortcut.CreateAsync(entry.AppUserModelId, file) is { } made)
                return made ? null : language.Say("Ya había un acceso directo con ese nombre en tu escritorio y lo dejé como estaba.",
                    "There was already a shortcut with that name on your desktop and I left it as it was.");
        }
        catch (Exception error) when (error is UnauthorizedAccessException or COMException or IOException) { }
        return language.Say("No pude crear el acceso directo: arrastra la app de Inicio al escritorio.", "I could not create the shortcut: drag the app from Start to the desktop.");
    }

    static async Task<Windows.ApplicationModel.Core.AppListEntry?> EntryAsync(string identityName, string? publisher)
    {
        // The last one installed: one from another signer may still be there.
        var package = new PackageManager().FindPackagesForUser(string.Empty).Where(p => p.Id.Name == identityName && (publisher is null || p.Id.Publisher == publisher))
            .OrderByDescending(p => p.InstalledDate).FirstOrDefault();
        return package is null ? null : (await package.GetAppListEntriesAsync()).FirstOrDefault();
    }

    /// <summary>
    /// Trusts <paramref name="certificate"/> for packages in <c>LocalMachine\TrustedPeople</c>, the same as the suite's
    /// <c>trust-dev-cert.ps1</c>. It runs PowerShell elevated for that one command, so Windows asks the person (UAC);
    /// declining returns false and nothing changes. The Setup itself never runs elevated.
    /// </summary>
    public static async Task<bool> TrustAsync(string certificate)
    {
        var command = $"Import-Certificate -FilePath '{certificate.Replace("'", "''")}' -CertStoreLocation Cert:\\LocalMachine\\TrustedPeople | Out-Null";
        var encoded = Convert.ToBase64String(System.Text.Encoding.Unicode.GetBytes(command));
        var start = new ProcessStartInfo("powershell.exe", $"-NoProfile -NonInteractive -EncodedCommand {encoded}")
        {
            UseShellExecute = true,
            Verb = "runas",
            WindowStyle = ProcessWindowStyle.Hidden,
        };
        try
        {
            using var process = Process.Start(start);
            if (process is null) return false;
            await process.WaitForExitAsync();
            return process.ExitCode == 0;
        }
        catch (System.ComponentModel.Win32Exception) { return false; } // 1223: the person declined the permission prompt.
    }
}
