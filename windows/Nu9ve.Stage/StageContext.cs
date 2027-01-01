using System.ComponentModel;
using System.Runtime.InteropServices;

namespace Nu9ve.Stage;

/// <summary>
/// The context of the window's thread, with waits that only wait. .NET answers the messages Windows sends while a thread
/// of a window waits for a <c>lock</c>: here each frame shares one with the thread of the sound, and XAML ends the process
/// (<c>0xC000027B</c>, <c>0x8000FFFF</c>) when a change of focus arrives in the middle of one of its own events.
/// </summary>
/// <remarks>So nothing on this thread may block on work that has to come back to it: it is awaited.</remarks>
sealed class StageContext : SynchronizationContext
{
    readonly SynchronizationContext inner;

    public StageContext(SynchronizationContext inner)
    {
        this.inner = inner;
        SetWaitNotificationRequired();
    }

    public override void Post(SendOrPostCallback callback, object? state) => inner.Post(callback, state);

    public override void Send(SendOrPostCallback callback, object? state) => inner.Send(callback, state);

    public override SynchronizationContext CreateCopy() => new StageContext(inner.CreateCopy());

    public override int Wait(IntPtr[] handles, bool all, int milliseconds)
    {
        var ended = WaitForMultipleObjectsEx((uint)handles.Length, handles, all, (uint)milliseconds, false);
        return ended == Failed ? throw new Win32Exception(Marshal.GetLastPInvokeError()) : (int)ended;
    }

    const uint Failed = 0xFFFFFFFF;

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern uint WaitForMultipleObjectsEx(uint count, IntPtr[] handles, [MarshalAs(UnmanagedType.Bool)] bool all, uint milliseconds, [MarshalAs(UnmanagedType.Bool)] bool alertable);
}
