using System.Runtime.InteropServices;
using System.Runtime.Versioning;
using Nu9ve.Stage;
using Xunit;

namespace Nu9ve.Setup.Tests;

/// <summary>What reaches a window while its thread waits for a lock that another one holds. Only Windows has both.</summary>
public class StageContextTests
{
    [Fact]
    public void AWaitDoesNotAnswerMessages()
    {
        if (!OperatingSystem.IsWindows()) return;
        // Without it .NET does answer: if that ever changes, StageContext is no longer needed.
        Assert.True(AnsweredWhileWaiting(still: false));
        Assert.False(AnsweredWhileWaiting(still: true));
    }

    [Fact]
    public void WhatIsPostedGoesToTheContextInside()
    {
        if (!OperatingSystem.IsWindows()) return;
        var inside = new Counter();
        var context = new StageContext(inside);
        context.Post(_ => { }, null);
        context.CreateCopy().Post(_ => { }, null);
        Assert.Equal(2, inside.Posted);
    }

    sealed class Counter : SynchronizationContext
    {
        public int Posted;
        public override void Post(SendOrPostCallback callback, object? state) => Posted++;
        public override SynchronizationContext CreateCopy() => this;
    }

    [SupportedOSPlatform("windows")]
    static bool AnsweredWhileWaiting(bool still)
    {
        var gate = new object();
        bool waiting = false, answered = false;
        nint window = 0;
        using ManualResetEventSlim held = new(), made = new();
        var thread = new Thread(() =>
        {
            if (still) SynchronizationContext.SetSynchronizationContext(new StageContext(new SynchronizationContext()));
            Procedure procedure = (handle, message, w, l) =>
            {
                if (message == Mine) answered |= Volatile.Read(ref waiting);
                return DefWindowProc(handle, message, w, l);
            };
            window = CreateWindowEx(0, "STATIC", null, 0, 0, 0, 0, 0, MessageOnly, 0, 0, 0);
            SetWindowLongPtr(window, WindowProcedure, Marshal.GetFunctionPointerForDelegate(procedure));
            made.Set();
            held.Wait();
            Volatile.Write(ref waiting, true);
            lock (gate) Volatile.Write(ref waiting, false);
            DestroyWindow(window);
            GC.KeepAlive(procedure);
        });
        thread.SetApartmentState(ApartmentState.STA);
        lock (gate)
        {
            thread.Start();
            made.Wait();
            held.Set();
            SpinWait.SpinUntil(() => Volatile.Read(ref waiting), 5000);
            // Past the spin of a lock, it is the system that waits.
            Thread.Sleep(200);
            SendMessageTimeout(window, Mine, 0, 0, 0, 500, out _);
        }
        Assert.True(thread.Join(5000));
        return answered;
    }

    delegate nint Procedure(nint window, uint message, nint w, nint l);

    const uint Mine = 0x8001;
    const int WindowProcedure = -4;
    const nint MessageOnly = -3;

    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "CreateWindowExW")]
    static extern nint CreateWindowEx(uint extended, string type, string? name, uint style, int x, int y, int width, int height, nint parent, nint menu, nint instance, nint data);
    [DllImport("user32.dll", EntryPoint = "SetWindowLongPtrW")] static extern nint SetWindowLongPtr(nint window, int index, nint value);
    [DllImport("user32.dll", EntryPoint = "DefWindowProcW")] static extern nint DefWindowProc(nint window, uint message, nint w, nint l);
    [DllImport("user32.dll")] static extern bool DestroyWindow(nint window);
    [DllImport("user32.dll", EntryPoint = "SendMessageTimeoutW")] static extern nint SendMessageTimeout(nint window, uint message, nint w, nint l, uint flags, uint milliseconds, out nint result);
}
