using System.Text;
using System.Text.Json.Nodes;
using Nu9ve.Engine;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>nu9ve-engine-v1 §2.1, §3 and §7 against data/engine-examples-v1.json, the same file Swift and Rust read.</summary>
public class EngineEnvelopeTests
{
    static JsonNode Examples()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "data", "engine-examples-v1.json"))) dir = dir.Parent;
        Assert.NotNull(dir);
        return JsonNode.Parse(File.ReadAllText(Path.Combine(dir!.FullName, "data", "engine-examples-v1.json")))!;
    }

    static byte[] Utf8(string text) => Encoding.UTF8.GetBytes(text);

    [Fact]
    public void ValidEnvelopesParse()
    {
        var valid = Examples()["envelopes"]!["valid"]!.AsArray();
        Assert.NotEmpty(valid);
        foreach (var example in valid)
        {
            var name = example!["name"]!.GetValue<string>();
            Assert.True(EngineEnvelope.TryParse(example["text"]!.GetValue<string>(), out var envelope, out var problem),
                $"{name}: {EngineEnvelope.Why(problem)}");
            Assert.Equal(envelope!.Ok, envelope.Error is null);
        }
    }

    [Fact]
    public void InvalidEnvelopesSayWhy()
    {
        var invalid = Examples()["envelopes"]!["invalid"]!.AsArray();
        Assert.NotEmpty(invalid);
        foreach (var example in invalid)
        {
            var name = example!["name"]!.GetValue<string>();
            Assert.False(EngineEnvelope.TryParse(example["text"]!.GetValue<string>(), out var envelope, out var problem), name);
            Assert.Null(envelope);
            Assert.Equal(example["why"]!.GetValue<string>(), EngineEnvelope.Why(problem));
        }
    }

    [Fact]
    public void IdsMatchOnlyWhenWrittenTheSameWay()
    {
        foreach (var example in Examples()["id_match"]!.AsArray())
        {
            var name = example!["name"]!.GetValue<string>();
            var sent = EngineId.Parse(example["sent"]!.GetValue<string>());
            var received = EngineId.Parse(example["received"]!.GetValue<string>());
            Assert.NotNull(sent);
            var match = received is { } r && r == sent!.Value;
            Assert.True(example["match"]!.GetValue<bool>() == match, name);
        }
    }

    [Fact]
    public void AnIdGoesBackAsTheSameJson()
    {
        Assert.Equal("7", EngineId.Of(7).ToString());
        Assert.Equal("\"7\"", EngineId.Of("7").ToString());
        Assert.Equal("null", EngineId.Null.ToString());
        Assert.Equal("18446744073709551616", EngineId.Parse("18446744073709551616")!.Value.ToString());
        Assert.Equal(EngineId.Of(0), EngineId.Parse("-0"));
        Assert.Null(EngineId.Parse("7.0"));
        Assert.Null(EngineId.Parse("true"));
    }

    [Fact]
    public void UnwrapGivesTheData()
    {
        var data = EngineEnvelope.Unwrap(Utf8("{\"id\":7,\"ok\":true,\"data\":{\"title\":\"Día 1\"}}"), EngineId.Of(7));
        Assert.Equal("Día 1", data!["title"]!.GetValue<string>());
        Assert.Null(EngineEnvelope.Unwrap(Utf8("{\"id\":null,\"ok\":true,\"data\":null}"), EngineId.Null));
    }

    [Fact]
    public void UnwrapThrowsTheEngineError()
    {
        var e = Assert.Throws<EngineException>(() => EngineEnvelope.Unwrap(
            Utf8("{\"id\":\"a\",\"ok\":false,\"error\":{\"code\":\"engine_busy\",\"message\":\"Queue full\",\"retryable\":true,\"retry_after_seconds\":2,\"queue\":\"writes\"}}"),
            EngineId.Of("a")));
        Assert.Equal(EngineErrorCodes.EngineBusy, e.Code);
        Assert.Equal("Queue full", e.Message);
        Assert.True(e.FromEngine);
        Assert.True(e.Dispatched);
        Assert.True(e.Retryable);
        Assert.Equal(2, e.RetryAfterSeconds);
        Assert.Equal("writes", e.Details["queue"]!.GetValue<string>());

        var notPorted = Assert.Throws<EngineException>(() => EngineEnvelope.Unwrap(
            Utf8("{\"id\":9,\"ok\":false,\"error\":{\"code\":\"not_ported\",\"message\":\"Python only.\",\"reason\":\"method_unavailable\"}}"),
            EngineId.Of(9)));
        Assert.Equal("method_unavailable", notPorted.Reason);
        Assert.False(notPorted.Retryable);
        Assert.Null(notPorted.RetryAfterSeconds);
    }

    [Fact]
    public void ABrokenEnvelopeOrAnotherIdIsAnInvalidResponse()
    {
        var broken = Assert.Throws<EngineException>(() => EngineEnvelope.Unwrap(Utf8("{\"id\":7,\"ok\":true}"), EngineId.Of(7)));
        Assert.Equal(EngineErrorCodes.InvalidResponse, broken.Code);
        Assert.False(broken.FromEngine);
        Assert.True(broken.Dispatched);

        var other = Assert.Throws<EngineException>(() => EngineEnvelope.Unwrap(Utf8("{\"id\":\"7\",\"ok\":true,\"data\":1}"), EngineId.Of(7)));
        Assert.Equal(EngineErrorCodes.InvalidResponse, other.Code);
    }

    [Fact]
    public void ClientErrorsCarryTheirCode()
    {
        var e = EngineException.FromClient(EngineErrorCodes.Timeout, "No answer in 15 s.", dispatched: true, retryable: true);
        Assert.Equal("timeout", e.Code);
        Assert.False(e.FromEngine);
        Assert.True(e.Retryable);
        Assert.Equal("timeout", e.Details["code"]!.GetValue<string>());
        Assert.Equal("timeout: No answer in 15 s.", e.ToString());
    }
}
