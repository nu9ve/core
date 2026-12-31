using System.Runtime.InteropServices;
using System.Runtime.InteropServices.Marshalling;

namespace Nu9ve.WinUI.Setup;

/// <summary>
/// A shortcut (<c>.lnk</c>) to a packaged app, which has no .exe to point at: it points at its entry in the list of apps,
/// so Windows gives it the icon of the package, and an update does not break it.
/// </summary>
static partial class DesktopShortcut
{
    /// <summary>True: made. False: there was one with that name, and it stays. Null: Windows did not make it.</summary>
    /// <param name="appId">The AppUserModelId of the entry.</param>
    public static async Task<bool?> CreateAsync(string appId, string file)
    {
        // The person's, also when OneDrive keeps it.
        var desktop = Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory);
        if (desktop is "" || !Directory.Exists(desktop)) return null;
        var path = Path.Combine(desktop, file);
        if (File.Exists(path)) return false;
        // The list of apps takes a moment to know the one just installed.
        for (var i = 0; ; i++)
        {
            if (Save(appId, path)) return true;
            if (i == 10) return null;
            await Task.Delay(500);
        }
    }

    static bool Save(string appId, string path)
    {
        if (SHParseDisplayName($"shell:AppsFolder\\{appId}", 0, out var item, 0, out _) < 0) return false;
        nint link = 0;
        try
        {
            if (CoCreateInstance(ShellLink, 0, InProcess, typeof(IShellLink).GUID, out link) < 0) return false;
            var shortcut = new StrategyBasedComWrappers().GetOrCreateObjectForComInstance(link, CreateObjectFlags.UniqueInstance);
            return ((IShellLink)shortcut).SetIDList(item) >= 0 && ((IPersistFile)shortcut).Save(path, true) >= 0;
        }
        finally
        {
            if (link != 0) Marshal.Release(link);
            Marshal.FreeCoTaskMem(item);
        }
    }

    static readonly Guid ShellLink = new("00021401-0000-0000-C000-000000000046");
    const uint InProcess = 1;

    // Only the methods up to the one it uses, in the order of shobjidl_core.h and objidl.h.
    [GeneratedComInterface, Guid("000214F9-0000-0000-C000-000000000046")]
    internal partial interface IShellLink
    {
        [PreserveSig] int GetPath(nint file, int length, nint data, uint flags);
        [PreserveSig] int GetIDList(out nint item);
        [PreserveSig] int SetIDList(nint item);
    }

    [GeneratedComInterface, Guid("0000010b-0000-0000-C000-000000000046")]
    internal partial interface IPersistFile
    {
        [PreserveSig] int GetClassID(out Guid id);
        [PreserveSig] int IsDirty();
        [PreserveSig] int Load([MarshalAs(UnmanagedType.LPWStr)] string file, uint mode);
        [PreserveSig] int Save([MarshalAs(UnmanagedType.LPWStr)] string file, [MarshalAs(UnmanagedType.Bool)] bool remember);
    }

    [LibraryImport("shell32.dll", StringMarshalling = StringMarshalling.Utf16)]
    private static partial int SHParseDisplayName(string name, nint context, out nint item, uint asked, out uint attributes);

    [LibraryImport("ole32.dll")]
    private static partial int CoCreateInstance(in Guid type, nint outer, uint context, in Guid face, out nint made);
}
