using System.Text.Json;
using System.Text.Json.Nodes;
using Nu9ve.Json;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>
/// The canonical JSON of nu9ve-json-v1 against data/json-vectors-v1.json: every accepted and limit vector gives the
/// oracle's bytes and digest, every rejected one throws.
/// </summary>
public class CanonicalJsonTests
{
    static JsonNode Vectors()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "data", "json-vectors-v1.json"))) dir = dir.Parent;
        Assert.NotNull(dir);
        return JsonNode.Parse(File.ReadAllText(Path.Combine(dir!.FullName, "data", "json-vectors-v1.json")))!;
    }

    [Fact]
    public void AcceptedAndLimitVectorsGiveTheOraclesBytes()
    {
        var vectors = Vectors();
        var all = vectors["accepted"]!.AsArray().Concat(vectors["limits"]!.AsArray()).ToList();
        Assert.NotEmpty(all);
        foreach (var vector in all)
        {
            var name = vector!["name"]!.GetValue<string>();
            var input = vector["input"]!.GetValue<string>();
            var expected = vector["canonical"]!.GetValue<string>();
            var value = CanonicalJson.Parse(input);
            var written = CanonicalJson.Write(value);
            Assert.True(expected == written, $"{name}: expected {expected}, got {written}");
            Assert.True(vector["digest"]!.GetValue<string>() == CanonicalJson.Digest(value), $"{name}: digest");
        }
    }

    [Fact]
    public void RejectedVectorsThrow()
    {
        var rejected = Vectors()["rejected"]!.AsArray();
        Assert.NotEmpty(rejected);
        foreach (var vector in rejected)
        {
            var input = vector!["input"]!.GetValue<string>();
            Assert.ThrowsAny<JsonException>(() => CanonicalJson.Write(CanonicalJson.Parse(input)));
        }
    }

    [Fact]
    public void ValuesMadeInCodeAreWrittenByTheirType()
    {
        var value = new JsonObject
        {
            ["b"] = JsonValue.Create(0.5), ["a"] = 1, ["c"] = JsonValue.Create(1.0), ["d"] = "x\u0001", ["e"] = null,
            ["f"] = new JsonArray(JsonValue.Create(1e-7), JsonValue.Create(1e16), JsonValue.Create(-0.0)),
        };
        Assert.Equal("{\"a\":1,\"b\":0.5,\"c\":1.0,\"d\":\"x\\u0001\",\"e\":null,\"f\":[1e-07,1e+16,-0.0]}", CanonicalJson.Write(value));
        Assert.Throws<JsonException>(() => CanonicalJson.FloatRepr(double.NaN));
        Assert.True(CanonicalJson.TryGetInteger(CanonicalJson.Parse("1"), out var one) && one == 1);
        Assert.False(CanonicalJson.TryGetInteger(CanonicalJson.Parse("1.0"), out _));
        Assert.True(CanonicalJson.TryGetNumber(CanonicalJson.Parse("1"), out var number) && number == 1);
    }
}
