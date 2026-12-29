namespace Nu9ve.Agent;

public enum AgentOfferPhase
{
    /// <summary>Not asked yet.</summary>
    Unknown,
    /// <summary>No agent: it can be activated.</summary>
    Offered,
    /// <summary>No agent, and this copy of the app may not install it: <see cref="AgentOffer.Reason"/>.</summary>
    Unavailable,
    /// <summary>Installing, updating or starting it.</summary>
    Installing,
    /// <summary>Just activated from here.</summary>
    Activated,
    /// <summary><see cref="AgentOffer.Error"/> says why.</summary>
    Failed,
    /// <summary>There is an agent; <see cref="AgentOffer.Presence"/> says how it is.</summary>
    Present,
}

/// <summary>The person's answer, kept per app and machine.</summary>
public enum AgentOfferAnswer { Declined, Accepted }

/// <summary>Where an app keeps the person's answer: its own preferences, or a small file of its own (<see cref="InFile"/>).</summary>
/// <param name="Note">Keeps a line about what happened at launch, which nobody sees on screen; null keeps none.</param>
public sealed record AgentOfferMemory(Func<string?> Read, Action<string> Write, Action<string>? Note = null)
{
    /// <summary>A log this big starts again.</summary>
    const long MaxLog = 64 * 1024;

    /// <summary>
    /// In <paramref name="path"/>, inside the app's data folder, with the notes beside it in a <c>.log</c>. A failure to
    /// write means it asks again.
    /// </summary>
    public static AgentOfferMemory InFile(string path) => new(
        () =>
        {
            try { return File.ReadAllText(path).Trim(); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
        },
        answer =>
        {
            try
            {
                if (Path.GetDirectoryName(path) is { Length: > 0 } folder) Directory.CreateDirectory(folder);
                File.WriteAllText(path, answer);
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        },
        line =>
        {
            try
            {
                var log = new FileInfo(Path.ChangeExtension(path, ".log"));
                log.Directory?.Create();
                if (log is { Exists: true, Length: > MaxLog }) log.Delete();
                File.AppendAllText(log.FullName, $"{DateTimeOffset.UtcNow:yyyy-MM-ddTHH:mm:ssZ} {line}\n");
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        });
}

/// <summary>
/// Offers the suite's agent (nu9ve-agent-v1 §3.2), the pair of <c>AgentOffer</c> in Swift's <c>Nu9veAgentOffer</c>: runs
/// <c>--auto</c> at launch, wants the sheet once, installs when the person says so, and offers it again wherever
/// something needs it. One per app, kept outside the views and used from the UI thread; <see cref="Changed"/> says when to redraw.
///
/// It never installs by itself; it does update an older agent, when the app is one installed from a package that the
/// suite published (§3.1). A development build, or one that carries an agent before 0.26.0, cannot prove that: the sheet
/// does not open by itself at launch and the agent is offered in Settings and where something needs it, as «Actualizar» is.
/// </summary>
public sealed class AgentOffer
{
    readonly string app;
    readonly AgentRunner runner;
    readonly AgentOfferMemory memory;
    readonly Func<TimeSpan, Task> wait;
    bool started;
    bool mayInstall;

    /// <summary>How long it waits before each new try at launch: a computer that just installed the app may be busy.</summary>
    public static readonly IReadOnlyList<TimeSpan> Retries = [TimeSpan.FromSeconds(10), TimeSpan.FromMinutes(1), TimeSpan.FromMinutes(5)];

    /// <param name="app">The app's name in the suite (<c>^[a-z][a-z0-9-]{0,31}$</c>).</param>
    /// <param name="wait">Waits between the tries at launch; a test gives its own.</param>
    public AgentOffer(string app, AgentRunner runner, AgentOfferText text, AgentOfferMemory memory, Func<TimeSpan, Task>? wait = null)
    {
        if (!Engine.EngineRegistryRecord.IsApp(app)) throw new ArgumentException("Not an app name of the suite.", nameof(app));
        this.app = app;
        this.runner = runner;
        this.memory = memory;
        this.wait = wait ?? Task.Delay;
        Text = text;
    }

    public AgentOfferText Text { get; }
    public AgentOfferPhase Phase { get; private set; }
    /// <summary>§3.1's reason, while <see cref="AgentOfferPhase.Unavailable"/>.</summary>
    public string? Reason { get; private set; }
    public AgentCommandException? Error { get; private set; }
    /// <summary>How the agent is, while <see cref="AgentOfferPhase.Present"/>; null before <see cref="LookAsync"/>.</summary>
    public AgentPresence? Presence { get; private set; }
    /// <summary>The sheet is wanted; <c>AgentOfferDialog.Attach</c> in Nu9ve.WinUI opens it as soon as it may.</summary>
    public bool IsPresented { get; private set; }
    /// <summary>The agent was updated in this launch, to this version: Settings says it once and calls <see cref="ForgetUpdate"/>.</summary>
    public string? UpdatedVersion { get; private set; }
    /// <summary>The agent the app carries has the account module (<c>cloud</c>).</summary>
    public bool CarriesAccount { get; private set; }

    public event Action? Changed;

    public AgentOfferAnswer? Answer => memory.Read() switch
    {
        "declined" => AgentOfferAnswer.Declined,
        "accepted" => AgentOfferAnswer.Accepted,
        _ => null,
    };

    /// <summary>
    /// Once per launch, without waiting for it: updates an older agent when §3.1 allows it and, with none, wants the
    /// sheet if the person has not answered. Later calls do nothing. When it fails it tries again (<see cref="Retries"/>)
    /// and leaves why in the notes of <see cref="AgentOfferMemory"/>; on screen it is silent: nobody asked for anything yet.
    /// </summary>
    public async Task StartAsync()
    {
        if (started) return;
        started = true;
        for (var attempt = 1; ; attempt++)
        {
            string problem;
            try
            {
                var reply = await CheckAsync();
                if (reply.Auto == "update") memory.Note?.Invoke($"updated to {UpdatedVersion} (try {attempt})");
                if (reply.Auto == "ask_install" && Answer is null && Phase == AgentOfferPhase.Offered)
                {
                    IsPresented = true;
                    Changed?.Invoke();
                }
                if (IsSettled(reply.Auto)) return;
                problem = $"answered {reply.Auto ?? "nothing"}";
            }
            catch (AgentCommandException e)
            {
                problem = e.InnerException is { } cause ? $"{e.Problem}: {cause.Message}" : e.Words.Length > 0 ? $"{e.Problem}: {e.Words}" : $"{e.Problem}";
            }
            memory.Note?.Invoke($"not updated, {problem} (try {attempt} of {Retries.Count + 1})".ReplaceLineEndings(" "));
            if (attempt > Retries.Count) return;
            await wait(Retries[attempt - 1]);
            // The person did it meanwhile, or is doing it: there is nothing left to try.
            if (Phase is AgentOfferPhase.Installing or AgentOfferPhase.Activated || UpdatedVersion is not null) return;
        }
    }

    /// <summary>
    /// Asking again would answer the same. The other reasons are about the package the app is in (§3.1, 4 to 7), which
    /// Windows may still be finishing.
    /// </summary>
    static bool IsSettled(string? auto) => auto is "update" or "keep" or "ask_install" or "qa" or "unsupported";

    /// <summary>Whether there is an agent, only looking (<c>agent state</c>): for a view that appears. It installs and updates nothing.</summary>
    public async Task LookAsync()
    {
        if (Phase == AgentOfferPhase.Installing) return;
        var presence = await StateAsync();
        if (Phase == AgentOfferPhase.Installing) return;
        if (presence is AgentPresence.Absent)
        {
            // With no agent, `--auto` installs nothing: it says whether this copy may offer it. An answer on screen stays.
            if (Phase is AgentOfferPhase.Unknown or AgentOfferPhase.Present or AgentOfferPhase.Activated) await RefreshAsync();
        }
        else if (presence is { } there)
        {
            // A failed update or start keeps its reason on screen while nothing changed.
            if (Phase == AgentOfferPhase.Failed && there == Presence) return;
            Presence = there;
            Settle(AgentOfferPhase.Present);
        }
        else await RefreshAsync();
    }

    /// <summary>Asks <c>--auto</c> again, as at launch.</summary>
    public async Task RefreshAsync()
    {
        if (Phase == AgentOfferPhase.Installing) return;
        try { await CheckAsync(); }
        catch (AgentCommandException e) { Settle(AgentOfferPhase.Failed, error: e); }
    }

    /// <summary>
    /// For an action that needs the agent: true when there is one. If not, it wants the sheet, also after «Ahora no», so
    /// the button never does nothing.
    /// </summary>
    public async Task<bool> RequireAgentAsync()
    {
        await LookAsync();
        if (Phase is AgentOfferPhase.Present or AgentOfferPhase.Activated) return true;
        // Installing: its result shows where it was asked.
        if (Phase != AgentOfferPhase.Installing)
        {
            IsPresented = true;
            Changed?.Invoke();
        }
        return false;
    }

    /// <summary>
    /// Right before the sheet opens, maybe long after launch: whether there is still something to offer. Another app may
    /// have installed the agent, and an installation under way shows no second sheet.
    /// </summary>
    public async Task<bool> MaySheetOpenAsync()
    {
        if (!IsPresented || Phase == AgentOfferPhase.Installing) return false;
        if (Phase == AgentOfferPhase.Activated) return true;
        if (await StateAsync() is { } presence and not AgentPresence.Absent)
        {
            Presence = presence;
            Settle(AgentOfferPhase.Present);
            if (Phase == AgentOfferPhase.Present) Close();
        }
        return IsPresented && Phase != AgentOfferPhase.Installing;
    }

    /// <summary>«Activar»: installs the agent the app carries.</summary>
    public async Task ActivateAsync()
    {
        if (Phase is AgentOfferPhase.Installing or AgentOfferPhase.Activated) return;
        if (!mayInstall)
        {
            await RefreshAsync();
            if (Phase != AgentOfferPhase.Offered) return;
        }
        if (await InstallAsync() is null) return;
        memory.Write("accepted");
        mayInstall = false;
        Set(AgentOfferPhase.Activated);
    }

    /// <summary>«Actualizar»: replaces an <see cref="AgentPresence.Outdated"/> agent with the one the app carries.</summary>
    public async Task UpdateAsync()
    {
        if (Phase == AgentOfferPhase.Installing || Presence != AgentPresence.Outdated) return;
        if (await InstallAsync() is not { } reply) return;
        if (reply.Action != "keep") UpdatedVersion = reply.Version;
        await LookAgainAsync();
    }

    /// <summary>«Arrancar»: starts an agent that is <see cref="AgentPresence.Installed"/> and not running (<c>agent start</c>).</summary>
    public async Task StartAgentAsync()
    {
        if (Phase == AgentOfferPhase.Installing || Presence != AgentPresence.Installed) return;
        Set(AgentOfferPhase.Installing);
        try
        {
            AgentReply.Object(await runner(["agent", "start"]));
            await LookAgainAsync();
        }
        catch (AgentCommandException e) { Set(AgentOfferPhase.Failed, error: e); }
    }

    /// <summary>«Ahora no»: the sheet does not open at launch again in this app.</summary>
    public void Decline()
    {
        if (Phase == AgentOfferPhase.Installing) return;
        memory.Write("declined");
        Close();
    }

    /// <summary>Closes the sheet without an answer.</summary>
    public void Close()
    {
        if (!IsPresented) return;
        IsPresented = false;
        Changed?.Invoke();
    }

    /// <summary>Settings already said the agent was updated.</summary>
    public void ForgetUpdate() => UpdatedVersion = null;

    async Task<AgentReply?> InstallAsync()
    {
        Set(AgentOfferPhase.Installing);
        try
        {
            var reply = AgentReply.Of(await runner(["agent", "install", "--by", app]));
            // `keep`: another app installed it in the meantime.
            return reply.Action is "install" or "update" or "keep" ? reply : throw new AgentCommandException(AgentCommandProblem.BadReply);
        }
        catch (AgentCommandException e)
        {
            Set(AgentOfferPhase.Failed, error: e);
            return null;
        }
    }

    async Task LookAgainAsync()
    {
        Presence = await StateAsync() ?? AgentPresence.Installed;
        Set(AgentOfferPhase.Present);
    }

    /// <summary><c>agent state</c>, which changes nothing; null without an answer.</summary>
    async Task<AgentPresence?> StateAsync()
    {
        try
        {
            return AgentReply.Text(AgentReply.Object(await runner(["agent", "state"])), "state") switch
            {
                "absent" => AgentPresence.Absent,
                "installed" => AgentPresence.Installed,
                "running" => AgentPresence.Running,
                "outdated" => AgentPresence.Outdated,
                _ => null,
            };
        }
        catch (AgentCommandException) { return null; }
    }

    /// <summary>Runs <c>--auto</c> and settles. Only <c>ask_install</c> opens the sheet by itself.</summary>
    async Task<AgentReply> CheckAsync()
    {
        var reply = AgentReply.Of(await runner(["agent", "install", "--by", app, "--auto"]));
        CarriesAccount = reply.BundledBuild == "cloud";
        switch (reply.Auto)
        {
            case "update":
                UpdatedVersion = reply.Version ?? reply.BundledVersion;
                Settle(AgentOfferPhase.Present);
                break;
            // Any other reason leaves an installed agent as it was: it is there.
            case "keep":
            case not null when reply.Installed is not null:
                Settle(AgentOfferPhase.Present);
                break;
            case "ask_install" or "qa" or "unsupported":
                Settle(AgentOfferPhase.Offered);
                break;
            default:
                Settle(AgentOfferPhase.Unavailable, reply.Auto ?? "unknown");
                break;
        }
        return reply;
    }

    /// <summary>An answer that arrives while installing is old, and the agent just activated here keeps its «Listo».</summary>
    void Settle(AgentOfferPhase next, string? reason = null, AgentCommandException? error = null)
    {
        if (Phase == AgentOfferPhase.Installing || (Phase == AgentOfferPhase.Activated && next == AgentOfferPhase.Present)) return;
        mayInstall = next == AgentOfferPhase.Offered;
        Set(next, reason, error);
    }

    void Set(AgentOfferPhase next, string? reason = null, AgentCommandException? error = null)
    {
        Phase = next;
        Reason = reason;
        Error = error;
        if (next is AgentOfferPhase.Offered or AgentOfferPhase.Unavailable) Presence = null;
        Changed?.Invoke();
    }
}
