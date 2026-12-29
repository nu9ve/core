namespace Nu9ve.Agent;

/// <summary>
/// Which agent a run of an app may talk to (nu9ve-agent-v1). Outside tests, the person's. A test run reaches only one of
/// its own, named with <c>NU9VE_AGENT_DIR</c> and, to read what it serves, <c>NU9VE_ENGINES_DIR</c>.
/// </summary>
public static class AgentFolders
{
    const string Agent = "NU9VE_AGENT_DIR", Engines = "NU9VE_ENGINES_DIR", Installed = "NU9VE_INSTALLED_DIR", Device = "NU9VE_DEVICE_FILE";

    /// <summary>
    /// What the program the app carries gets on top of the app's own environment (<c>AgentProcess.Runner</c>): nothing for
    /// the person's agent. A test agent gets its four folders together, beside its own; with only one it would still read
    /// the person's engines and apps. What came from outside stays. Null when this run may not use an agent.
    /// </summary>
    /// <param name="variable">Reads an environment variable; null when it is not set.</param>
    public static IReadOnlyDictionary<string, string>? Environment(Func<string, string?> variable, bool isTest)
    {
        if (variable(Agent) is not { } agent) return isTest ? null : new Dictionary<string, string>();
        if (!Path.IsPathFullyQualified(agent) || Path.GetDirectoryName(Path.TrimEndingDirectorySeparator(agent)) is not { } beside) return null;
        return new Dictionary<string, string>
        {
            [Agent] = agent,
            [Engines] = variable(Engines) ?? Path.Combine(beside, "engines"),
            [Installed] = variable(Installed) ?? Path.Combine(beside, "installed"),
            [Device] = variable(Device) ?? Path.Combine(beside, "device.json"),
        };
    }

    /// <summary>
    /// Where the agent of this run says that it runs (nu9ve-registry-v1 §1), for an <c>AgentLink</c>; null when nobody may
    /// answer. A test agent without a registry of its own has the one <see cref="Environment"/> gave it.
    /// </summary>
    public static string? Registry(Func<string, string?> variable, bool isTest)
    {
        if (Environment(variable, isTest) is { Count: > 0 } test) return Path.IsPathFullyQualified(test[Engines]) ? test[Engines] : null;
        if (variable(Engines) is { } own) return Path.IsPathFullyQualified(own) ? own : null;
        if (isTest || variable(Agent) is not null) return null;
        return variable("LOCALAPPDATA") is { } local && Path.IsPathFullyQualified(local) ? Path.Combine(local, "nu9ve", "engines") : null;
    }
}
