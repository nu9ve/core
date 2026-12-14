using System.Buffers.Binary;
using System.Diagnostics;
using System.IO.Pipes;
using System.Text;
using System.Text.Json.Nodes;
using Nu9ve.Engine;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>
/// The framed pipe client (nu9ve-engine-v1 §1, §6.5, §7, §9) and the registry record it starts from
/// (nu9ve-registry-v1, against data/registry-examples-v1.json). The frame exchange runs over a local
/// <see cref="NamedPipeServerStream"/> on every system (a Unix socket outside Windows); the checks of the server
/// process and of liveness run only on Windows, where the test process itself serves the pipe.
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
    public void TheRequestIsCompactWithItsIdAndCopiedParams()
    {
        var parameters = new JsonObject { ["path"] = "C:\\x" };
        var bytes = EnginePipeClient.BuildRequest(EngineId.Of("r1"), "item_get", parameters, "key-1");
        Assert.Equal("""{"id":"r1","method":"item_get","params":{"path":"C:\\x"},"idempotency_key":"key-1"}""", Encoding.UTF8.GetString(bytes));
        // The same params can be sent again: the request holds a copy.
        EnginePipeClient.BuildRequest(EngineId.Of(7), "item_get", parameters);
        Assert.Equal("""{"id":18446744073709551616,"method":"m"}""",
            Encoding.UTF8.GetString(EnginePipeClient.BuildRequest(EngineId.Parse("18446744073709551616")!.Value, "m")));
        Assert.Throws<ArgumentException>(() => EnginePipeClient.BuildRequest(EngineId.Of(1), "m", null, ""));
        Assert.Throws<ArgumentException>(() => EnginePipeClient.BuildRequest(EngineId.Of(1), "m", null, new string('k', 129)));
        Assert.StartsWith("nu9ve-", EnginePipeClient.NewId().Text);
        Assert.NotEqual(EnginePipeClient.NewId(), EnginePipeClient.NewId());
    }

    [Fact]
    public async Task AFrameGoesAndItsDataComesBack()
    {
        var name = FreshName();
        var server = Serve(name, 1, (_, request) =>
        {
            Assert.Equal("engine_info", request["method"]!.GetValue<string>());
            return Answer(request, new JsonObject { ["contract"] = "nu9ve-engine/1" });
        });
        await using (var client = await Connect(name))
        {
            var data = await EnginePipeClient.CallOverAsync(client, "engine_info");
            Assert.Equal("nu9ve-engine/1", data!["contract"]!.GetValue<string>());
        }
        await server;
    }

    [Fact]
    public async Task TheEnginesErrorComesBackAsItCame()
    {
        var name = FreshName();
        var server = Serve(name, 1, (_, request) => Frame(new JsonObject
        {
            ["id"] = request["id"]!.DeepClone(),
            ["ok"] = false,
            ["error"] = new JsonObject { ["code"] = "engine_busy", ["message"] = "queue full", ["retryable"] = true },
        }));
        await using (var client = await Connect(name))
        {
            var error = await Assert.ThrowsAsync<EngineException>(() => EnginePipeClient.CallOverAsync(client, "item_put"));
            Assert.Equal(EngineErrorCodes.EngineBusy, error.Code);
            Assert.True(error.FromEngine);
            Assert.True(error.Retryable);
        }
        await server;
    }

    [Fact]
    public async Task AReplyToAnotherIdIsAnInvalidResponse()
    {
        var name = FreshName();
        var server = Serve(name, 1, (_, _) => Frame(new JsonObject { ["id"] = "someone-else", ["ok"] = true, ["data"] = null }));
        await using (var client = await Connect(name))
        {
            var error = await Assert.ThrowsAsync<EngineException>(() => EnginePipeClient.CallOverAsync(client, "m"));
            Assert.Equal(EngineErrorCodes.InvalidResponse, error.Code);
            Assert.False(error.FromEngine);
        }
        await server;
    }

    [Fact]
    public async Task FramesOfTheWrongSizeAreRefusedBeforeTheirBody()
    {
        foreach (var (header, code) in new[]
                 {
                     (new byte[] { 0, 0, 0, 0 }, EngineErrorCodes.InvalidResponse),
                     (new byte[] { 0, 0x10, 0, 1 }, EngineErrorCodes.ResponseTooLarge),
                 })
        {
            var name = FreshName();
            var server = Serve(name, 1, (_, _) => header);
            await using (var client = await Connect(name))
            {
                var error = await Assert.ThrowsAsync<EngineException>(() => EnginePipeClient.CallOverAsync(client, "m"));
                Assert.Equal(code, error.Code);
                Assert.True(error.Dispatched);
            }
            await server;
        }
    }

    [Fact]
    public async Task ARequestOverOneMebibyteIsNotSent()
    {
        var stream = new MemoryStream();
        var error = await Assert.ThrowsAsync<EngineException>(() =>
            EnginePipeClient.ExchangeAsync(stream, new byte[EnginePipeClient.MaxFrameBytes + 1], TimeSpan.FromSeconds(1)));
        Assert.Equal(EngineErrorCodes.RequestTooLarge, error.Code);
        Assert.False(error.Dispatched);
        Assert.Equal(0, stream.Length);
    }

    [Fact]
    public async Task ASilentEngineIsATimeoutAfterTheRequestWasDispatched()
    {
        var name = FreshName();
        var server = Serve(name, 1, (_, request) => Answer(request, 1), delay: TimeSpan.FromSeconds(2));
        await using (var client = await Connect(name))
        {
            var clock = Stopwatch.StartNew();
            var error = await Assert.ThrowsAsync<EngineException>(() =>
                EnginePipeClient.CallOverAsync(client, "m", timeout: TimeSpan.FromMilliseconds(200)));
            Assert.Equal(EngineErrorCodes.Timeout, error.Code);
            Assert.True(error.Dispatched);
            Assert.True(clock.Elapsed < TimeSpan.FromSeconds(2), clock.Elapsed.ToString());
        }
        try { await server; } catch (IOException) { }
    }

    [Fact]
    public async Task AnEngineThatClosesIsALostConnection()
    {
        var name = FreshName();
        var server = Serve(name, 1, (_, _) => null);
        await using (var client = await Connect(name))
        {
            var error = await Assert.ThrowsAsync<EngineException>(() => EnginePipeClient.CallOverAsync(client, "m"));
            Assert.Equal(EngineErrorCodes.ConnectionLost, error.Code);
            Assert.True(error.Dispatched);
        }
        await server;
    }

    [Fact]
    public async Task BusyIsSentAgainWithTheGivenWaitsAndThenComesBack()
    {
        var calls = 0;
        Task<int> Busy(CancellationToken _)
        {
            calls++;
            var error = EngineException.FromEngineError(new JsonObject { ["code"] = "engine_busy", ["message"] = "full", ["retryable"] = true });
            return calls < 3 ? Task.FromException<int>(error) : Task.FromResult(42);
        }
        var delays = new[] { TimeSpan.FromMilliseconds(1), TimeSpan.FromMilliseconds(1) };
        Assert.Equal(42, await EnginePipeClient.RetryingBusyAsync(Busy, delays));
        Assert.Equal(3, calls);

        calls = -10;
        var last = await Assert.ThrowsAsync<EngineException>(() => EnginePipeClient.RetryingBusyAsync(Busy, delays));
        Assert.Equal(EngineErrorCodes.EngineBusy, last.Code);
        Assert.Equal(-7, calls);

        // A client timeout is not busy: it comes back at once.
        var timeouts = 0;
        await Assert.ThrowsAsync<EngineException>(() => EnginePipeClient.RetryingBusyAsync<int>(_ =>
        {
            timeouts++;
            throw EngineException.FromClient(EngineErrorCodes.Timeout, "late", dispatched: true);
        }, delays));
        Assert.Equal(1, timeouts);
        Assert.Equal(new[] { TimeSpan.FromMilliseconds(500), TimeSpan.FromSeconds(1), TimeSpan.FromSeconds(2) }, EnginePipeClient.BusyRetryDelays);
    }

    [Fact]
    public void RegistryRecordsParseLikeTheExamples()
    {
        var records = RegistryExamples()["records"]!.AsArray();
        var checkedRecords = 0;
        foreach (var example in records)
        {
            // Permissions of the file (stat) are the Unix client's; here only the bytes count.
            if (example!["stat"] is not null) continue;
            var name = example["name"]!.GetValue<string>();
            var problem = example["problem"]?.GetValue<string>();
            var record = EngineRegistryRecord.Parse(example["file"]!.GetValue<string>(),
                Encoding.UTF8.GetBytes(example["text"]!.GetValue<string>()), out var found);
            Assert.True(problem == found, $"{name}: expected {problem ?? "valid"}, got {found ?? "valid"}");
            Assert.Equal(problem is null, record is not null);
            checkedRecords++;
        }
        Assert.True(checkedRecords > 20);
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
    public void WindowsStartTimesConvertLikeTheExamples()
    {
        foreach (var example in RegistryExamples()["windows_start"]!.AsArray())
            Assert.Equal(example!["process_start_us"]!.GetValue<ulong>(),
                EngineRegistryRecord.FileTimeToUnixMicroseconds(example["filetime"]!.GetValue<long>()));
    }

    [Fact]
    public void AnEndpointFileNeedsTheAppsPrefixAndAnUnpredictableName()
    {
        static EnginePipeEndpoint? Read(string json) => EnginePipeEndpoint.FromEndpointFile(Encoding.UTF8.GetBytes(json), "app-");
        var good = Read("""{"pipe":"\\\\.\\pipe\\app-0123456789abcdef0123456789abcdef","pid":4242}""");
        Assert.Equal(new EnginePipeEndpoint(@"\\.\pipe\app-0123456789abcdef0123456789abcdef", 4242), good);
        Assert.Null(good!.ProcessStartUs);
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
