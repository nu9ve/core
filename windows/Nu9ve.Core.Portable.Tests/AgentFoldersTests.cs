using Nu9ve.Agent;
using Xunit;

namespace Nu9ve.Core.Tests;

public sealed class AgentFoldersTests
{
    static readonly string Root = Path.GetFullPath(Path.Combine(Path.GetTempPath(), "nu9ve-folders"));

    static string At(params string[] parts) => Path.Combine([Root, .. parts]);

    static Func<string, string?> Variables(params (string Name, string Value)[] given) =>
        name => given.FirstOrDefault(v => v.Name == name).Value;

    [Fact]
    public void ThePersonsAgentIsOnlyForARunThatIsNotATest()
    {
        var person = Variables(("LOCALAPPDATA", At("local")));
        Assert.Empty(AgentFolders.Environment(person, isTest: false)!);
        Assert.Equal(At("local", "nu9ve", "engines"), AgentFolders.Registry(person, isTest: false));
        Assert.Null(AgentFolders.Environment(person, isTest: true));
        Assert.Null(AgentFolders.Registry(person, isTest: true));
        // Without a fixed place nobody answers.
        Assert.Null(AgentFolders.Environment(Variables(("NU9VE_AGENT_DIR", "agent")), isTest: true));
        Assert.Null(AgentFolders.Registry(Variables(("NU9VE_AGENT_DIR", "agent"), ("LOCALAPPDATA", At("local"))), isTest: false));
    }

    [Fact]
    public void ATestAgentHasItsFourFoldersTogether()
    {
        var variables = Variables(("LOCALAPPDATA", At("local")), ("NU9VE_AGENT_DIR", At("qa", "agent")), ("NU9VE_DEVICE_FILE", At("other.json")));
        var given = AgentFolders.Environment(variables, isTest: true)!;
        Assert.Equal(At("qa", "agent"), given["NU9VE_AGENT_DIR"]);
        Assert.Equal(At("qa", "engines"), given["NU9VE_ENGINES_DIR"]);
        Assert.Equal(At("qa", "installed"), given["NU9VE_INSTALLED_DIR"]);
        Assert.Equal(At("other.json"), given["NU9VE_DEVICE_FILE"]);
        Assert.Equal(At("qa", "engines"), AgentFolders.Registry(variables, isTest: true));
        // Only the registry: what runs there is read, and nothing is installed.
        var registry = Variables(("NU9VE_ENGINES_DIR", At("engines")));
        Assert.Equal(At("engines"), AgentFolders.Registry(registry, isTest: true));
        Assert.Null(AgentFolders.Environment(registry, isTest: true));
    }
}
