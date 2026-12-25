using System.Buffers.Binary;
using System.Diagnostics;
using System.IO.Pipes;
using System.Text;
using System.Text.Json.Nodes;
using Nu9ve.Engine;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>
/// The client of an engine's named pipe (nu9ve-engine-v1 §9): its endpoint, from a registry record or the app's
/// endpoint file, and, on Windows only, the checks of the server process and of liveness, with the test process
/// itself serving the pipe. The frame it exchanges is tested in Nu9ve.Core.Portable.Tests (EngineFrameTests).
/// </summary>
public class EnginePipeClientTests
{
    static JsonNode RegistryExamples()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "data", "registry-examples-v1.json"))) dir = dir.Parent;
        Assert.NotNull(dir);
        return JsonNode.Parse(File.ReadAllText(Path.Combine(dir!.FullName, "data", "registry-examples-v1.json")))!;
    }

    static string FreshName() => "nu9ve-test-" + Guid.NewGuid().ToString("N");

    /// <summary>
    /// A fake engine on a pipe: for each connection it reads one frame and writes <paramref name="reply"/>'s bytes as
    /// they are (a header included), or closes without answering on null.
    /// </summary>
    static async Task Serve(string name, int connections, Func<int, JsonObject, byte[]?> reply, TimeSpan? delay = null)
    {
        for (var n = 0; n < connections; n++)
        {
            await using var server = new NamedPipeServerStream(name, PipeDirection.InOut, 1, PipeTransmissionMode.Byte, PipeOptions.Asynchronous);
            await server.WaitForConnectionAsync();
            var header = new byte[4];
            await server.ReadExactlyAsync(header);
            var body = new byte[BinaryPrimitives.ReadUInt32BigEndian(header)];
            await server.ReadExactlyAsync(body);
            if (delay is { } wait) await Task.Delay(wait);
            var bytes = reply(n, JsonNode.Parse(body)!.AsObject());
            if (bytes is null) continue;
            await server.WriteAsync(bytes);
            await server.FlushAsync();
            // Wait for the client to read and close.
            try { await server.ReadAtLeastAsync(new byte[1], 1, throwOnEndOfStream: false); } catch (IOException) { }
        }
    }

    static byte[] Frame(JsonNode envelope)
    {
        var body = Encoding.UTF8.GetBytes(envelope.ToJsonString());
        var frame = new byte[4 + body.Length];
        BinaryPrimitives.WriteUInt32BigEndian(frame, (uint)body.Length);
        body.CopyTo(frame, 4);
        return frame;
    }

    static byte[] Answer(JsonObject request, JsonNode data) =>
        Frame(new JsonObject { ["id"] = request["id"]!.DeepClone(), ["ok"] = true, ["data"] = data });

    static async Task<NamedPipeClientStream> Connect(string name)
    {
        var client = new NamedPipeClientStream(".", name, PipeDirection.InOut, PipeOptions.Asynchronous);
        await client.ConnectAsync(5000);
        return client;
    }

    [Fact]
    public void APipeRecordGivesItsEndpoint()
    {
        var example = RegistryExamples()["records"]!.AsArray().First(e => e!["text"]!.GetValue<string>().Contains("\"pipe\""))!;
        var record = EngineRegistryRecord.Parse(example["file"]!.GetValue<string>(),
            Encoding.UTF8.GetBytes(example["text"]!.GetValue<string>()), out _)!;
        var endpoint = EnginePipeEndpoint.FromRecord(record)!;
        Assert.StartsWith(EnginePipeEndpoint.PipePrefix, endpoint.Pipe);
        Assert.Equal(record.Pid, endpoint.Pid);
        Assert.Equal(record.ProcessStartUs, endpoint.ProcessStartUs);
        Assert.Equal(endpoint.Pipe[EnginePipeEndpoint.PipePrefix.Length..], endpoint.Name);
        Assert.Null(EnginePipeEndpoint.FromRecord(record with { TransportKind = EngineRegistryRecord.UnixKind, TransportTarget = "/tmp/s" }));
    }

    [Fact]
    public void AnEndpointFileNeedsTheAppsPrefixAndAnUnpredictableName()
    {
        static EnginePipeEndpoint? Read(string json) => EnginePipeEndpoint.FromEndpointFile(Encoding.UTF8.GetBytes(json), "app-");
        var good = Read("""{"pipe":"\\\\.\\pipe\\app-0123456789abcdef0123456789abcdef","pid":4242}""");
        Assert.Equal(new EnginePipeEndpoint(@"\\.\pipe\app-0123456789abcdef0123456789abcdef", 4242), good);
        Assert.Null(good!.ProcessStartUs);
        Assert.Equal(1734984000123456ul, Read("""{"pipe":"\\\\.\\pipe\\app-0123456789abcdef","pid":4242,"process_start_us":1734984000123456}""")!.ProcessStartUs);
        Assert.Null(Read("""{"pipe":"\\\\.\\pipe\\app-0123456789abcdef","pid":4242,"process_start_us":null}""")!.ProcessStartUs);
        Assert.Null(Read("""{"pipe":"\\\\.\\pipe\\app-0123456789abcdef","pid":4242,"process_start_us":0}"""));
        Assert.Null(Read("""{"pipe":"\\\\.\\pipe\\app-0123456789abcdef","pid":4242,"process_start_us":"1"}"""));
        Assert.Null(Read("""{"pipe":"\\\\.\\pipe\\other-0123456789abcdef0123456789abcdef","pid":4242}"""));
        Assert.Null(Read("""{"pipe":"\\\\.\\pipe\\app-short","pid":4242}"""));
        Assert.Null(Read("""{"pipe":"\\\\.\\pipe\\app-0123456789ABCDEF0123456789ABCDEF","pid":4242}"""));
        Assert.Null(Read("""{"pipe":"\\\\server\\pipe\\app-0123456789abcdef0123456789abcdef","pid":4242}"""));
        Assert.Null(Read("""{"pipe":"\\\\.\\pipe\\app-0123456789abcdef0123456789abcdef","pid":0}"""));
        Assert.Null(Read("""{"pipe":"\\\\.\\pipe\\app-0123456789abcdef0123456789abcdef","pid":"4242"}"""));
        Assert.Null(Read("not json"));
        Assert.False(EnginePipeEndpoint.IsPipeName(@"\\.\pipe\a\b"));
        Assert.False(EnginePipeEndpoint.IsPipeName(@"\\.\pipe\"));
        Assert.True(EnginePipeEndpoint.IsPipeName(@"\\.\pipe\a"));
    }

    [Fact]
    public void AnEndpointFileIsReadWithItsCap()
    {
        var dir = Directory.CreateTempSubdirectory("nu9ve-pipe-");
        try
        {
            var path = Path.Combine(dir.FullName, "endpoint.json");
            File.WriteAllText(path, """{"pipe":"\\\\.\\pipe\\app-0123456789abcdef","pid":7}""");
            Assert.Equal(7u, EnginePipeEndpoint.ReadEndpointFile(path, "app-")!.Pid);
            File.WriteAllText(path, new string(' ', EngineRegistryRecord.MaxBytes + 1));
            Assert.Null(EnginePipeEndpoint.ReadEndpointFile(path, "app-"));
            Assert.Null(EnginePipeEndpoint.ReadEndpointFile(Path.Combine(dir.FullName, "missing.json"), "app-"));
        }
        finally
        {
            dir.Delete(recursive: true);
        }
    }

    static ulong OwnStartUs()
    {
        using var me = Process.GetCurrentProcess();
        return EngineRegistryRecord.FileTimeToUnixMicroseconds(me.StartTime.ToUniversalTime().ToFileTimeUtc());
    }

    /// <summary>Windows only: the whole client against a pipe this process serves, so the server pid is its own.</summary>
    [Fact]
    public async Task OnWindowsTheClientChecksTheServerBeforeSending()
    {
        if (!OperatingSystem.IsWindows())
        {
            var elsewhere = await Assert.ThrowsAsync<EngineException>(() =>
                new EnginePipeClient(new EnginePipeEndpoint(@"\\.\pipe\x", 1)).CallAsync("m"));
            Assert.Equal(EngineErrorCodes.EngineUnavailable, elsewhere.Code);
            return;
        }
        var name = FreshName();
        var pipe = EnginePipeEndpoint.PipePrefix + name;
        var me = (uint)Environment.ProcessId;
        var server = Serve(name, 2, (_, request) => Answer(request, "pong"));

        var live = new EnginePipeClient(new EnginePipeEndpoint(pipe, me, OwnStartUs()));
        Assert.Equal("pong", (await live.CallAsync("ping"))!.GetValue<string>());
        Assert.Equal("pong", (await live.CallRetryingBusyAsync("ping"))!.GetValue<string>());
        await server;

        // Another pid published for the same pipe: refused after connecting, before sending.
        var squatted = Serve(name, 1, (_, request) => Answer(request, "pong"));
        var impostor = new EnginePipeClient(new EnginePipeEndpoint(pipe, me + 1)) { ConnectTimeout = TimeSpan.FromSeconds(2) };
        var refused = await Assert.ThrowsAsync<EngineException>(() => impostor.CallAsync("ping"));
        Assert.Equal(EngineErrorCodes.PeerUser, refused.Code);
        Assert.False(refused.Dispatched);
        // The fake engine never got a frame.
        await Assert.ThrowsAnyAsync<IOException>(() => squatted);

        // A record whose start time is not this process's is stale: nothing connects.
        var stale = new EnginePipeClient(new EnginePipeEndpoint(pipe, me, OwnStartUs() + 1));
        Assert.Equal(EngineErrorCodes.EngineUnavailable, (await Assert.ThrowsAsync<EngineException>(() => stale.CallAsync("ping"))).Code);

        // Nobody serves the name.
        var gone = new EnginePipeClient(new EnginePipeEndpoint(EnginePipeEndpoint.PipePrefix + FreshName(), me))
        {
            ConnectTimeout = TimeSpan.FromMilliseconds(300),
        };
        Assert.Equal(EngineErrorCodes.EngineUnavailable, (await Assert.ThrowsAsync<EngineException>(() => gone.CallAsync("ping"))).Code);
    }
}
