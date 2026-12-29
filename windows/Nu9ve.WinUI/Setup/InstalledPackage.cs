namespace Nu9ve.WinUI.Setup;

/// <summary>A package this person has, as Windows describes it. <paramref name="Label"/> is the name Inicio shows.</summary>
public sealed record InstalledPackage(string Name, string Publisher, string Version, string Label, string FullName, string Folder)
{
    /// <summary>
    /// The ones the app of <paramref name="mine"/> leaves behind, which Windows takes for other apps and would keep beside
    /// it: the same identity from another signer, and the identities the app had before (<paramref name="former"/>).
    /// </summary>
    public static InstalledPackage[] Replaced(IEnumerable<InstalledPackage> installed, PackageIdentity mine, string[] former) =>
        [.. installed.Where(p => p.Name == mine.Name ? p.Publisher != mine.Publisher : former.Contains(p.Name))];

    /// <summary>Waits for <paramref name="end"/>, and looks by itself in case it never comes: a page may not wait forever. False past <paramref name="limit"/>.</summary>
    public static async Task<bool> RemovedAsync(Task end, Func<bool> gone, TimeSpan every, TimeSpan limit)
    {
        for (var since = System.Diagnostics.Stopwatch.StartNew(); !end.IsCompleted; )
        {
            await Task.WhenAny(end, Task.Delay(every)).ConfigureAwait(false);
            if (end.IsCompleted) break;
            if (gone()) return true;
            if (since.Elapsed >= limit) return false;
        }
        await end.ConfigureAwait(false);
        return true;
    }
}
