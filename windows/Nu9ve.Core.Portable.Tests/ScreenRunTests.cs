using System.Text.Json;
using Nu9ve.Shell;
using Xunit;

namespace Nu9ve.Core.Tests;

// nu9ve-screens-v1 §3: el lado de la app en Windows. Aquí hace de script una tarea que responde cada `<n>.ready`.
public sealed class ScreenRunTests : IDisposable
{
    readonly string _folder = Directory.CreateTempSubdirectory("nu9ve-screens-").FullName;

    public void Dispose() => Directory.Delete(_folder, recursive: true);

    void Plan(params string[] shots) => File.WriteAllText(Path.Combine(_folder, "plan.json"),
        $$"""{"contract":"nu9ve-screens-plan/1","shots":[{{string.Join(",", shots)}}]}""");

    static string Shot(string screen, string theme, string mode) =>
        $$"""{"screen":"{{screen}}","theme":"{{theme}}","mode":"{{mode}}","real_window":false,"width":900,"height":600}""";

    async Task<List<JsonElement>> Answer(int count)
    {
        var answers = new List<JsonElement>();
        for (var n = 0; n < count; n++)
        {
            var ready = Path.Combine(_folder, $"{n}.ready");
            for (var i = 0; i < 500 && !File.Exists(ready); i++) await Task.Delay(10);
            answers.Add(JsonDocument.Parse(File.ReadAllText(ready)).RootElement);
            File.WriteAllText(Path.Combine(_folder, $"{n}.done"), "");
        }
        return answers;
    }

    [Fact]
    public void TheFolderIsTheArgumentsValue()
    {
        Assert.Equal("C:\\qa", ScreenRun.Folder(["--demo", "--qa-screens", "C:\\qa"]));
        Assert.Null(ScreenRun.Folder(["--qa-screens"]));
        Assert.Null(ScreenRun.Folder([]));
    }

    [Fact]
    public async Task WalksThePlanAndAppliesEachThemeOnce()
    {
        Plan(Shot("library", "glass", "light"), Shot("settings", "glass", "light"), Shot("library", "terminal", "dark"));
        var applied = new List<string>();
        var run = new ScreenRun(_folder, new Dictionary<string, Func<Task<long>>>
        {
            ["library"] = () => Task.FromResult(11L),
            ["settings"] = () => Task.FromResult(22L)
        }) { Settle = TimeSpan.Zero };
        var answers = Answer(3);
        Assert.True(await run.WalkAsync(shot => { applied.Add($"{shot.Theme}-{shot.Dark}"); return Task.CompletedTask; }));
        Assert.Equal(["glass-False", "terminal-True"], applied);
        Assert.Equal([11L, 22L, 11L], (await answers).Select(a => a.GetProperty("window").GetInt64()));
        Assert.Equal("""["library","settings"]""", File.ReadAllText(Path.Combine(_folder, "registered.json")));
    }

    [Fact]
    public async Task AFailedScreenIsSaidAndTheWalkGoesOn()
    {
        Plan(Shot("gone", "glass", "light"), Shot("broken", "glass", "light"), Shot("empty", "glass", "light"), Shot("library", "glass", "light"));
        var run = new ScreenRun(_folder, new Dictionary<string, Func<Task<long>>>
        {
            ["broken"] = () => throw new InvalidOperationException("no data"),
            ["empty"] = () => Task.FromResult(0L),
            ["library"] = () => Task.FromResult(11L)
        }) { Settle = TimeSpan.Zero };
        var answers = Answer(4);
        Assert.False(await run.WalkAsync(_ => Task.CompletedTask));
        var said = await answers;
        Assert.Equal("the app does not register this screen", said[0].GetProperty("error").GetString());
        Assert.Equal("no data", said[1].GetProperty("error").GetString());
        Assert.Equal("the screen gave no window", said[2].GetProperty("error").GetString());
        Assert.Equal(11, said[3].GetProperty("window").GetInt64());
    }

    [Fact]
    public async Task WithoutAnswerTheRunEnds()
    {
        Plan(Shot("library", "glass", "light"));
        var run = new ScreenRun(_folder, new Dictionary<string, Func<Task<long>>> { ["library"] = () => Task.FromResult(11L) })
        { Settle = TimeSpan.Zero, Patience = TimeSpan.FromMilliseconds(100) };
        Assert.False(await run.WalkAsync(_ => Task.CompletedTask));
    }
}
