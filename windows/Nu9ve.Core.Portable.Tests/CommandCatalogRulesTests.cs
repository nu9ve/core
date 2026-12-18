using System.Text;
using System.Text.Json.Nodes;
using Nu9ve.Commands;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>
/// The catalog of commands (nu9ve-commands-v1 §1, §2 and §4) against data/commands-examples-v1.json: every invalid
/// example gives its problem, and every valid one passes and gives the faces the reference wrote.
/// </summary>
public class CommandCatalogRulesTests
{
    static JsonNode Examples()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "data", "commands-examples-v1.json"))) dir = dir.Parent;
        Assert.NotNull(dir);
        return JsonNode.Parse(File.ReadAllText(Path.Combine(dir!.FullName, "data", "commands-examples-v1.json")))!;
    }

    [Fact]
    public void InvalidCatalogsGiveTheirFirstProblem()
    {
        var invalid = Examples()["invalid"]!.AsArray();
        Assert.NotEmpty(invalid);
        foreach (var example in invalid)
        {
            var name = example!["name"]!.GetValue<string>();
            var expected = example["problem"]!.GetValue<string>();
            var found = CommandCatalogRules.Problem(example["text"]!.GetValue<string>());
            Assert.True(expected == found, $"{name}: expected {expected}, got {found ?? "valid"}");
        }
    }

    [Fact]
    public void ValidCatalogsPassAndGiveTheirFaces()
    {
        var valid = Examples()["valid"]!.AsArray();
        Assert.NotEmpty(valid);
        foreach (var example in valid)
        {
            var name = example!["name"]!.GetValue<string>();
            var text = example["text"]!.GetValue<string>();
            Assert.True(CommandCatalogRules.Problem(text) is null, $"{name}: {CommandCatalogRules.Problem(text)}");
            Assert.Null(CommandCatalogRules.Problem(Encoding.UTF8.GetBytes(text).AsMemory()));
            // A reply already parsed checks the same.
            Assert.Null(CommandCatalogRules.Problem(JsonNode.Parse(text)));
            var faces = CommandCatalogRules.Faces(JsonNode.Parse(text)!);
            foreach (var face in new[] { "mcp_tools", "surface_catalog", "flow_nodes" })
                Assert.True(JsonNode.DeepEquals(example["faces"]![face], faces[face]), $"{name}: {face} {faces[face]!.ToJsonString()}");
        }
    }

    [Fact]
    public void BytesThatAreNotJsonAndTooLargeCatalogsComeFirst()
    {
        Assert.Equal(CommandProblems.NotJson, CommandCatalogRules.Problem(new byte[] { 0xFF, 0xFE }.AsMemory()));
        Assert.Equal(CommandProblems.TooLarge, CommandCatalogRules.Problem(new string(' ', CommandCatalogRules.MaxBytes + 1)));
        Assert.Equal(CommandProblems.NotObject, CommandCatalogRules.Problem((JsonNode?)null));
    }

    [Fact]
    public void IdsMethodsAndTextFollowTheContract()
    {
        Assert.True(CommandCatalogRules.IdOk("transport.play_pause"));
        Assert.False(CommandCatalogRules.IdOk("transport"));
        Assert.False(CommandCatalogRules.IdOk("Transport.play"));
        Assert.False(CommandCatalogRules.IdOk("transport..play"));
        Assert.True(CommandCatalogRules.MethodOk("track_separate_stems"));
        Assert.False(CommandCatalogRules.MethodOk("track-separate"));
        Assert.False(CommandCatalogRules.MethodOk(new string('a', 65)));
        Assert.True(CommandCatalogRules.TextOk("Separar en stems", 120));
        Assert.True(CommandCatalogRules.TextOk(new string('é', 24), 24));
        Assert.False(CommandCatalogRules.TextOk("", 24));
        Assert.False(CommandCatalogRules.TextOk("a\u0085b", 24));
        Assert.Equal("transport_play_pause", CommandCatalogRules.ToolName("transport.play_pause"));
    }
}
