namespace Nu9ve.Stage;

/// <summary>
/// What has to be solved before installing, in words: the app is recording, it is open, there is no room. Two that are
/// equal are the same page, so a text that changes is told again. After installing, what is left to offer
/// (<see cref="StageSpec.After"/>).
/// </summary>
public sealed record StageWait(string Title, string Text)
{
    /// <summary>The one thing this Setup can do about it, or null: then it only waits.</summary>
    public StageWaitAct? Act { get; init; }

    /// <summary>The text with <c>--quiet</c>, where nothing goes on by itself; null: the same one.</summary>
    public string? Unattended { get; init; }

    /// <summary>
    /// With <c>--quiet</c> nobody answers: it does what may be done without asking, once, asks again, and returns why it
    /// cannot install, or null when nothing stands in the way.
    /// </summary>
    public static string? Solve(Func<StageWait?> ask)
    {
        var wait = ask();
        if (wait?.Act is { Unattended: true } act)
        {
            if (act.Run() is { } failure) return failure;
            wait = ask();
        }
        return wait is null ? null : $"{wait.Title}. {wait.Unattended ?? wait.Text}";
    }
}

/// <param name="Label">The button.</param>
/// <param name="Title">What the page says while <paramref name="Run"/> works.</param>
/// <param name="Text">The same, longer.</param>
/// <param name="Run">Runs off the window's thread. Null, or why it could not be done, which the page shows.</param>
public sealed record StageWaitAct(string Label, string Title, string Text, Func<string?> Run)
{
    /// <summary>It may run with <c>--quiet</c>, without anyone pressing the button: it loses nothing of the person's.</summary>
    public bool Unattended { get; init; }
}
