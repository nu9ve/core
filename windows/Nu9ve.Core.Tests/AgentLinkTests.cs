using System.Buffers.Binary;
using System.Diagnostics;
using System.IO.Pipes;
using System.Text;
using System.Text.Json.Nodes;
using Nu9ve.Account;
using Nu9ve.Agent;
using Nu9ve.Engine;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>The link to the agent over a real registry folder and pipe, served by this process, and the runner of its binary.</summary>
public sealed class AgentLinkTests : IDisposable
{
    readonly DirectoryInfo folder = Directory.CreateTempSubdirectory("nu9ve-link-");

    public void Dispose() => folder.Delete(recursive: true);

    void Register(string pipe, string capability = "cloud_v1", ulong shift = 0)
    {
        using var me = Process.GetCurrentProcess();
        var record = new JsonObject
        {
            ["contract"] = EngineRegistryRecord.Contract, ["app"] = AgentLink.App, ["app_version"] = "0.16.1", ["pid"] = Environment.ProcessId,
            ["process_start_us"] = EngineRegistryRecord.FileTimeToUnixMicroseconds(me.StartTime.ToFileTimeUtc()) + shift,
            ["transport"] = new JsonObject { ["kind"] = "pipe", ["name"] = EnginePipeEndpoint.PipePrefix + pipe },
            ["engine"] = new JsonObject { ["contract"] = "nu9ve-engine/1", ["protocol"] = "nu9ve-suite/1", ["engine"] = "nu9ve", ["version"] = "0.16.1" },
            ["capabilities"] = new JsonArray(capability), ["written_at"] = "2026-12-22T10:00:00Z",
        };
        File.WriteAllText(Path.Combine(folder.FullName, "suite.json"), record.ToJsonString());
    }

    static async Task<JsonObject> ServeOne(string name, JsonObject envelope)
    {
        await using var server = new NamedPipeServerStream(name, PipeDirection.InOut, 1, PipeTransmissionMode.Byte, PipeOptions.Asynchronous);
        await server.WaitForConnectionAsync();
        var header = new byte[4];
        await server.ReadExactlyAsync(header);
        var body = new byte[BinaryPrimitives.ReadUInt32BigEndian(header)];
        await server.ReadExactlyAsync(body);
        var request = JsonNode.Parse(body)!.AsObject();
        envelope["id"] = request["id"]!.DeepClone();
        var reply = Encoding.UTF8.GetBytes(envelope.ToJsonString());
        BinaryPrimitives.WriteUInt32BigEndian(header, (uint)reply.Length);
        await server.WriteAsync(header);
        await server.WriteAsync(reply);
        try { await server.ReadAtLeastAsync(new byte[1], 1, throwOnEndOfStream: false); } catch (IOException) { }
        return request;
    }

    [Fact]
    public async Task TheAccountTalksToTheRegisteredAgent()
    {
        if (!OperatingSystem.IsWindows()) return;
        var link = new AgentLink(folder.FullName);
        var client = new AccountClient(link, TimeSpan.FromSeconds(5));
        Assert.False(client.IsAvailable);
        Assert.Equal(EngineErrorCodes.EngineUnavailable, (await Assert.ThrowsAsync<AccountException>(() => client.StateAsync())).Code);

        var pipe = "nu9ve-test-" + Guid.NewGuid().ToString("N");
        Register(pipe);
        Assert.True(client.IsAvailable);
        Assert.Equal("0.16.1", link.Record()!.AppVersion);
        var served = ServeOne(pipe, new() { ["ok"] = true, ["data"] = new JsonObject { ["logged_in"] = false, ["login"] = null } });
        Assert.False((await client.StateAsync()).LoggedIn);
        var request = await served;
        Assert.Equal("cloud_state", (string?)request["method"]);

        served = ServeOne(pipe, new() { ["ok"] = false, ["error"] = new JsonObject { ["code"] = "not_logged_in", ["message"] = "No hay sesión." } });
        var refused = await Assert.ThrowsAsync<AccountException>(() => client.DevicesAsync());
        Assert.True(refused.NeedsLogin && refused.Message == "No hay sesión.");
        await served;

        // Another capability, and a record of a process that is no longer that one: nothing connects.
        Register(pipe, "devices_v1");
        Assert.Equal(AgentErrorCodes.NotSupported, (await Assert.ThrowsAsync<AccountException>(() => client.StateAsync())).Code);
        Register(pipe, shift: 1);
        Assert.False(client.IsAvailable);
        Assert.True((await Assert.ThrowsAsync<AccountException>(() => client.StateAsync())).IsTransient);
    }

    [Fact]
    public async Task TheRunnerGivesTheOutputAndTheFailures()
    {
        if (!OperatingSystem.IsWindows()) return;
        var cmd = Environment.GetEnvironmentVariable("ComSpec")!;
        var said = await AgentProcess.Runner(cmd, new Dictionary<string, string> { ["NU9VE_TEST_WORD"] = "hola" })(["/d", "/c", "echo %NU9VE_TEST_WORD%& echo mal 1>&2& exit 3"]);
        Assert.Equal((3, "hola", "mal"), (said.Status, said.Stdout.Trim(), said.Stderr.Trim()));
        foreach (var missing in new[] { "cmd.exe", Path.Combine(folder.FullName, "nu9ve.exe") })
            Assert.Equal(AgentCommandProblem.NotRunnable, (await Assert.ThrowsAsync<AgentCommandException>(() => AgentProcess.Runner(missing)([]))).Problem);
        var slow = AgentProcess.Runner(cmd, timeout: TimeSpan.FromMilliseconds(100));
        Assert.Equal(AgentCommandProblem.TimedOut, (await Assert.ThrowsAsync<AgentCommandException>(() => slow(["/d", "/c", "ping -n 2 127.0.0.1 >nul"]))).Problem);
    }

    /// <summary>
    /// With the real binary, only in a QA folder: <c>NU9VE_AGENT_DIR=&lt;empty folder&gt; NU9VE_OFFER_BINARY=&lt;nu9ve.exe&gt;</c>.
    /// In QA the agent writes nothing outside that folder and starts nothing.
    /// </summary>
    [Fact]
    public async Task TheRealBinaryInAQAFolder()
    {
        if (Environment.GetEnvironmentVariable("NU9VE_OFFER_BINARY") is not { } binary
            || !Path.IsPathFullyQualified(Environment.GetEnvironmentVariable("NU9VE_AGENT_DIR") ?? "")) return;
        string? answer = null;
        var offer = new AgentOffer("notes", AgentProcess.Runner(binary), new("Notas", "Cuenta."), new(() => answer, a => answer = a));
        await offer.StartAsync();
        Assert.True(offer.Phase == AgentOfferPhase.Offered && !offer.IsPresented);
        await offer.ActivateAsync();
        Assert.Equal(AgentOfferPhase.Activated, offer.Phase);
        Assert.Equal("accepted", answer);
        Assert.True(await offer.RequireAgentAsync());
    }

    /// <summary>
    /// With a QA agent that carries the account module and no session: <c>NU9VE_AGENT_DIR</c> and <c>NU9VE_ENGINES_DIR</c>
    /// of that agent, and <c>NU9VE_ACCOUNT_LIVE=1</c>. It only reads.
    /// </summary>
    [Fact]
    public async Task TheRealAgentAnswersTheAccount()
    {
        if (Environment.GetEnvironmentVariable("NU9VE_ACCOUNT_LIVE") != "1" || Environment.GetEnvironmentVariable("NU9VE_AGENT_DIR") is null) return;
        var client = new AccountClient(AgentLink.Standard()!);
        Assert.True(client.IsAvailable);
        var store = new SuiteAccountStore(client, includesSpace: true);
        await store.RefreshAsync();
        Assert.True(store.Phase == AccountPhase.SignedOut && store.Notice is null, $"{store.Phase} {store.Notice}");
        await client.SyncStateAsync();
        await client.PublishStateAsync();
        Assert.True((await Assert.ThrowsAsync<AccountException>(() => client.DevicesAsync())).NeedsLogin);
    }
}
