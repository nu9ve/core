using System.Text.Json;
using System.Text.Json.Nodes;

namespace Nu9ve.Updates;

/// <summary>What the machine remembers between launches (nu9ve-updates-v1 §4). Times are Unix seconds.</summary>
public sealed record UpdateState
{
    public bool Automatic { get; init; } = true;
    public double? LastCheck { get; init; }
    public AvailableRelease? Found { get; init; }
    public string? Skipped { get; init; }
    public double? LaterUntil { get; init; }

    /// <summary>The release found, when it is newer than the installed version.</summary>
    public AvailableRelease? Available(string installed) =>
        ReleaseVersion.Parse(Found?.Version) is { } release && ReleaseVersion.Parse(installed) is { } old && release > old ? Found : null;

    /// <summary>The release the window should announce now: not a skipped one, nor one put off until later.</summary>
    public AvailableRelease? Notice(string installed, double now)
    {
        if (Available(installed) is not { } release) return null;
        if (ReleaseVersion.Parse(Skipped) is { } skipped && ReleaseVersion.Parse(release.Version) <= skipped) return null;
        // A wait longer than the one given comes from a clock that was wrong.
        return LaterUntil is { } until && now < until && until - now <= UpdateChecker.LaterInterval ? null : release;
    }

    /// <summary>Whether a day went by since the last check that answered. A check in the future comes from a wrong clock.</summary>
    public bool IsDue(double now) => LastCheck is not { } last || now < last || now - last >= UpdateChecker.CheckInterval;

    /// <summary>The file, the same one that Swift writes. What cannot be read starts from zero.</summary>
    public static UpdateState Parse(string? json)
    {
        try
        {
            if (json is null || JsonNode.Parse(json) is not JsonObject o) return new();
            return new()
            {
                Automatic = o["automatic"]?.GetValue<bool>() ?? true,
                LastCheck = o["last_check"]?.GetValue<double>(),
                Found = o["found"] is JsonObject found ? new(found["version"]!.GetValue<string>(), found["build_date"]!.GetValue<string>()) : null,
                Skipped = o["skipped"]?.GetValue<string>(),
                LaterUntil = o["later_until"]?.GetValue<double>(),
            };
        }
        catch (Exception error) when (error is JsonException or InvalidOperationException or FormatException or NullReferenceException or ArgumentException) { return new(); }
    }

    public string ToJson()
    {
        var o = new JsonObject { ["automatic"] = Automatic };
        if (Found is { } found) o["found"] = new JsonObject { ["build_date"] = found.BuildDate, ["version"] = found.Version };
        if (LastCheck is { } last) o["last_check"] = last;
        if (LaterUntil is { } until) o["later_until"] = until;
        if (Skipped is { } skipped) o["skipped"] = skipped;
        return o.ToJsonString();
    }
}

/// <summary>What a check the person asked for said.</summary>
public enum UpdatePhase { Idle, Checking, UpToDate, Available, Failed }

/// <summary>
/// Asks whether there is a newer version of the app and decides when to say so (nu9ve-updates-v1 §3 and §4), the pair of
/// Swift's <c>UpdateChecker</c>. It never downloads anything: the app draws <see cref="Notice"/> and opens its own
/// downloads page. Used from the UI thread, where <see cref="Changed"/> is raised.
/// </summary>
public sealed class UpdateChecker
{
    public const double CheckInterval = 24 * 3600, RetryInterval = 3600, LaterInterval = 3 * 24 * 3600;

    readonly string? file;
    readonly bool asksAlone;
    readonly Func<Task<UpdateAnswer?>> ask;
    readonly Func<double> now;
    double? lastAttempt;
    Task<UpdateAnswer?>? running;

    /// <param name="file">Keeps the state, in the app's own folder; null: only in memory.</param>
    /// <param name="automatic">False, as in a QA copy: it only asks when the person does.</param>
    public UpdateChecker(string installed, string? file, Func<Task<UpdateAnswer?>> ask, bool automatic = true, Func<double>? now = null)
    {
        (Installed, this.file, this.ask, asksAlone) = (installed, file, ask, automatic);
        this.now = now ?? (() => DateTimeOffset.UtcNow.ToUnixTimeMilliseconds() / 1000.0);
        State = UpdateState.Parse(Read());
        Notice = State.Notice(installed, this.now());
    }

    public string Installed { get; }
    public UpdateState State { get; private set; }
    public UpdatePhase Phase { get; private set; }

    /// <summary>What the window announces now; null almost always.</summary>
    public AvailableRelease? Notice { get; private set; }

    /// <summary>The newer release known, also when it was skipped or put off: for About and the menu.</summary>
    public AvailableRelease? Available => State.Available(Installed);

    /// <summary><see cref="Notice"/>, <see cref="Phase"/> or <see cref="State"/> changed.</summary>
    public event Action? Changed;

    /// <summary>The setting: whether to ask alone. What was found stays.</summary>
    public bool Automatic
    {
        get => State.Automatic;
        set => Change(State with { Automatic = value });
    }

    /// <summary>At launch and each time the app comes back to the front: asks only if it is time.</summary>
    public async Task CheckIfDueAsync()
    {
        Change(State);
        var time = now();
        if (!asksAlone || !State.Automatic || running is not null || !State.IsDue(time)) return;
        if (lastAttempt is { } last && time >= last && time - last < RetryInterval) return;
        lastAttempt = time;
        await AnswerAsync();
    }

    /// <summary>The person asked: <see cref="Phase"/> always says what came of it.</summary>
    public async Task CheckAsync()
    {
        if (Phase == UpdatePhase.Checking) return;
        Turn(UpdatePhase.Checking);
        var answer = await AnswerAsync();
        Turn(answer is null ? UpdatePhase.Failed : Available is null ? UpdatePhase.UpToDate : UpdatePhase.Available);
    }

    /// <summary>«Después»: the notice comes back in three days.</summary>
    public void Later() => Change(State with { LaterUntil = now() + LaterInterval });

    /// <summary>«Omitir esta versión»: no notice until there is a greater one.</summary>
    public void Skip() => Change(State with { Skipped = Available?.Version ?? State.Skipped });

    async Task<UpdateAnswer?> AnswerAsync()
    {
        // Two that ask at once share the question, and only the one that made it keeps the answer.
        if (running is { } already) return await already;
        var task = running = ask();
        UpdateAnswer? answer;
        try { answer = await task; }
        finally { running = null; }
        if (answer is not null)
            Change(State with { Found = answer.Newest, LastCheck = now(), LaterUntil = State.Found == answer.Newest ? State.LaterUntil : null });
        return answer;
    }

    void Turn(UpdatePhase next)
    {
        if (Phase == next) return;
        Phase = next;
        Changed?.Invoke();
    }

    void Change(UpdateState next)
    {
        var notice = next.Notice(Installed, now());
        if (next == State && notice == Notice) return;
        var saves = next != State;
        (State, Notice) = (next, notice);
        if (saves) Write();
        Changed?.Invoke();
    }

    string? Read()
    {
        try { return file is not null && File.Exists(file) ? File.ReadAllText(file) : null; }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { return null; }
    }

    /// <summary>Losing it only means asking again.</summary>
    void Write()
    {
        if (file is null) return;
        try
        {
            if (Path.GetDirectoryName(file) is { Length: > 0 } folder) Directory.CreateDirectory(folder);
            File.WriteAllText(file + ".new", State.ToJson());
            File.Move(file + ".new", file, overwrite: true);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { }
    }
}
