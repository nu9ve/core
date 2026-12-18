using System.Text;
using System.Text.Json.Nodes;
using Nu9ve.Commands;
using Nu9ve.Json;
using Nu9ve.Theme;
using Nu9ve.Workspace;
using Xunit;

namespace Nu9ve.Core.Tests;

// nu9ve-workspace-v1 without a window, the same cases as swift/Tests/Nu9veWorkspaceTests: the tree's operations, the
// layout's repair, the record's bytes against data/workspace-examples-v1.json, the keyboard's neighbours, the commands,
// hidden and folded panels, and what the views decide (kinds, divider room, chrome).

static class Mosaic
{
    public static MosaicNode P(string id) => MosaicNode.Panel(id);
    public static MosaicNode H(double[] fractions, params MosaicNode[] children) => MosaicNode.Split(true, fractions, children);
    public static MosaicNode V(double[] fractions, params MosaicNode[] children) => MosaicNode.Split(false, fractions, children);
    public static HashSet<string> Set(params string[] ids) => [.. ids];
    public static void Near(double expected, double actual, double tolerance = 1e-9) =>
        Assert.True(Math.Abs(expected - actual) <= tolerance, $"expected {expected}, got {actual}");
}

public class MosaicNodeTests
{
    [Fact]
    public void SplitBesideAndBelowMergesSameDirection()
    {
        var root = Mosaic.P("p1");
        var two = root.Inserting("p2", "p1", MosaicEdge.Trailing);
        Assert.Equal(Mosaic.H([0.5, 0.5], Mosaic.P("p1"), Mosaic.P("p2")), two);
        // A third panel to the right of p2 joins the same row: one split of three, not a nested one.
        var three = two.Inserting("p3", "p2", MosaicEdge.Trailing);
        Assert.True(three.IsSplit && three.Horizontal);
        Assert.Equal([Mosaic.P("p1"), Mosaic.P("p2"), Mosaic.P("p3")], three.Children);
        Mosaic.Near(0.5, three.Fractions[0]);
        Mosaic.Near(0.25, three.Fractions[1]);
        Mosaic.Near(1, three.Fractions.Sum());
        var below = three.Inserting("p4", "p1", MosaicEdge.Bottom);
        Assert.Equal(Mosaic.V([0.5, 0.5], Mosaic.P("p1"), Mosaic.P("p4")), below.NodeAt([0]));
        Assert.Equal(2, below.Depth);
        Assert.Equal([0, 1], below.PathTo("p4"));
        Assert.Null(below.PathTo("nope"));
        Assert.Equal(["p0", "p1"], root.Inserting("p0", "p1", MosaicEdge.Leading).PanelIds);
        Assert.Equal(root, root.Inserting("p9", "p1", MosaicEdge.Center));
        Assert.Equal(root, root.Inserting("p9", "nope", MosaicEdge.Trailing));
        Assert.Equal(two, two.Inserting("p2", "p1", MosaicEdge.Bottom)); // an id already in the tree
    }

    [Fact]
    public void CloseGivesTheShareToSiblingsAndCollapses()
    {
        var tree = Mosaic.H([0.5, 0.25, 0.25], Mosaic.P("p1"), Mosaic.V([0.5, 0.5], Mosaic.P("p2"), Mosaic.P("p3")), Mosaic.P("p4"));
        var closed = tree.Removing("p3");
        Assert.NotNull(closed);
        Assert.True(closed!.Horizontal);
        Assert.Equal([Mosaic.P("p1"), Mosaic.P("p2"), Mosaic.P("p4")], closed.Children);
        Assert.Equal([0.5, 0.25, 0.25], closed.Fractions);
        Assert.Null(Mosaic.P("p1").Removing("p1"));
    }

    [Fact]
    public void FittedAndNormalized()
    {
        Assert.Equal([0.5, 0.5], MosaicNode.Fitted([0, 1], 2));
        Assert.Equal([0.5, 0.5], MosaicNode.Fitted([double.NaN, 1], 2));
        Assert.Equal([1.0 / 3, 1.0 / 3, 1.0 / 3], MosaicNode.Fitted([1], 3));
        var tiny = MosaicNode.Fitted([0.01, 0.99], 2);
        Assert.True(tiny[0] >= MosaicNode.MinFraction * 0.9);
        Mosaic.Near(1, tiny.Sum());
        var nested = Mosaic.H([0.5, 0.5], Mosaic.P("a"), Mosaic.H([0.5, 0.5], Mosaic.P("b"), Mosaic.P("c")));
        Assert.Equal(Mosaic.H([0.5, 0.25, 0.25], Mosaic.P("a"), Mosaic.P("b"), Mosaic.P("c")), nested.Normalized());
        Assert.Null(Mosaic.H([]).Normalized());
    }

    [Fact]
    public void MoveSwapAndDepthLimit()
    {
        var row = Mosaic.P("a").Inserting("b", "a", MosaicEdge.Trailing).Inserting("c", "b", MosaicEdge.Trailing);
        Assert.Equal(["c", "b", "a"], row.Moving("a", "c", MosaicEdge.Center).PanelIds);
        Assert.Equal(["b", "c", "a"], row.Moving("a", "c", MosaicEdge.Trailing).PanelIds);
        Assert.Equal(["a", "c"], row.Moving("c", "a", MosaicEdge.Bottom).NodeAt([0])!.PanelIds);
        Assert.Equal(row, row.Moving("a", "a", MosaicEdge.Leading));
        // Four levels deep: the deepest panel cannot be split across again.
        var deep = Mosaic.P("p0");
        MosaicEdge[] edges = [MosaicEdge.Trailing, MosaicEdge.Bottom, MosaicEdge.Trailing, MosaicEdge.Bottom];
        for (var i = 0; i < edges.Length; i++) deep = deep.Inserting($"p{i + 1}", $"p{i}", edges[i]);
        Assert.Equal(4, deep.Depth);
        Assert.False(deep.CanSplit("p4", MosaicEdge.Trailing));
        Assert.True(deep.CanSplit("p4", MosaicEdge.Bottom)); // the same direction merges
        var full = Mosaic.P("p1");
        for (var i = 2; i <= MosaicNode.MaxPanels; i++) full = full.Inserting($"p{i}", $"p{i - 1}", MosaicEdge.Trailing);
        Assert.False(full.CanSplit("p1", MosaicEdge.Trailing)); // 12 panels at most
    }

    [Fact]
    public void ResizeKeepsTheLeasts()
    {
        var grown = MosaicNode.Resized([0.5, 0.5], 0, 0.6, 0.1);
        Mosaic.Near(0.9, grown[0]);
        Mosaic.Near(0.1, grown[1]);
        var pair = MosaicNode.Resized([0.5, 0.5], 0, -0.9, [0.2, 0.2]);
        Mosaic.Near(0.2, pair[0]);
        Assert.Equal([0.5, 0.5], MosaicNode.Resized([0.5, 0.5], 0, 0.1, [0.6, 0.6]));
        Assert.Equal([0.5, 0.5], MosaicNode.Resized([0.5, 0.5], 1, 0.1, 0.1));
        var lengths = MosaicNode.Lengths([0.1, 0.9], [120, 120], 600);
        Mosaic.Near(120, lengths[0]);
        Mosaic.Near(600, lengths.Sum());
        Assert.Equal([150, 50], MosaicNode.Lengths([0.5, 0.5], [300, 100], 200));
        var tree = Mosaic.P("a").Inserting("b", "a", MosaicEdge.Trailing);
        Assert.Equal(246, tree.MinimumLength(true, 120, 6));
        Assert.Equal(120, tree.MinimumLength(false, 120, 6));
    }

    [Fact]
    public void EdgeAtPointAndHint()
    {
        var size = new MosaicSize(300, 300);
        Assert.Equal(MosaicEdge.Center, MosaicEdges.At(new(150, 150), size));
        Assert.Equal(MosaicEdge.Leading, MosaicEdges.At(new(10, 150), size));
        Assert.Equal(MosaicEdge.Trailing, MosaicEdges.At(new(290, 150), size));
        Assert.Equal(MosaicEdge.Top, MosaicEdges.At(new(150, 5), size));
        Assert.Equal(MosaicEdge.Bottom, MosaicEdges.At(new(150, 295), size));
        Assert.Equal(MosaicEdge.Center, MosaicEdges.At(new(0, 0), new MosaicSize(0, 0)));
        Assert.Equal(new MosaicRect(150, 0, 150, 300), MosaicEdge.Trailing.HintRect(size));
    }

    [Fact]
    public void WireShape()
    {
        var tree = Mosaic.V([0.5, 0.5], Mosaic.P("a"), Mosaic.P("b"));
        Assert.Equal("{\"children\":[{\"panel\":\"a\"},{\"panel\":\"b\"}],\"fractions\":[0.5,0.5],\"split\":\"v\"}", tree.ToString());
        Assert.Equal(Mosaic.H([0.5, 0.5], Mosaic.P("a"), Mosaic.P("b")).GetHashCode(), Mosaic.H([0.5, 0.5], Mosaic.P("a"), Mosaic.P("b")).GetHashCode());
        Assert.NotEqual(tree, Mosaic.H([0.5, 0.5], Mosaic.P("a"), Mosaic.P("b")));
    }
}

public class MosaicGeometryTests
{
    /// <summary>a | b over c | d: a on the left, b and c stacked in the middle, d on the right.</summary>
    static readonly MosaicNode Tree = Mosaic.H([0.25, 0.5, 0.25], Mosaic.P("a"), Mosaic.V([0.5, 0.5], Mosaic.P("b"), Mosaic.P("c")), Mosaic.P("d"));

    [Fact]
    public void Frames()
    {
        var frames = Tree.Frames(new MosaicRect(0, 0, 400, 200));
        Assert.Equal(new MosaicRect(0, 0, 100, 200), frames["a"]);
        Assert.Equal(new MosaicRect(100, 100, 200, 100), frames["c"]);
        var gapped = Tree.Frames(new MosaicRect(0, 0, 412, 206), gap: 6);
        Assert.Equal(new MosaicRect(106, 0, 200, 100), gapped["b"]);
    }

    [Fact]
    public void Neighbours()
    {
        Assert.Equal("b", Tree.Neighbor("a", MosaicDirection.Right)); // the same span, then the topmost
        Assert.Equal("a", Tree.Neighbor("c", MosaicDirection.Left));
        Assert.Equal("b", Tree.Neighbor("c", MosaicDirection.Up));
        Assert.Equal("c", Tree.Neighbor("b", MosaicDirection.Down));
        Assert.Equal("d", Tree.Neighbor("c", MosaicDirection.Right));
        Assert.Null(Tree.Neighbor("a", MosaicDirection.Left));
        Assert.Null(Tree.Neighbor("b", MosaicDirection.Up));
        Assert.Null(Tree.Neighbor("nope", MosaicDirection.Up));
    }

    [Fact]
    public void ReadingOrder()
    {
        Assert.Equal("b", Tree.PanelAfter("a"));
        Assert.Equal("a", Tree.PanelAfter("d"));
        Assert.Equal("d", Tree.PanelAfter("a", backwards: true));
        Assert.Equal("a", Tree.PanelAfter(null));
        Assert.Null(Mosaic.P("a").PanelAfter("a"));
    }
}

public class PanelLayoutTests
{
    static JsonObject Examples()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "data", "workspace-examples-v1.json"))) dir = dir.Parent;
        Assert.NotNull(dir);
        return JsonNode.Parse(File.ReadAllText(Path.Combine(dir!.FullName, "data", "workspace-examples-v1.json")))!.AsObject();
    }

    static List<string>? Strings(JsonNode? node) => node?.AsArray().Select(n => n!.GetValue<string>()).ToList();

    [Fact]
    public void ValidExamples()
    {
        var file = Examples();
        Assert.Equal("nu9ve-workspace/1", file["contract"]!.GetValue<string>());
        var valid = file["valid"]!.AsArray();
        Assert.True(valid.Count >= 5);
        foreach (var example in valid)
        {
            var name = example!["name"]!.GetValue<string>();
            var input = CanonicalJson.Bytes(example["input"]);
            var expect = example["expect"]!;
            var layout = PanelLayout.Parse(input);
            Assert.True(layout.IsValid, name);
            Assert.True(Strings(expect["panels"])!.SequenceEqual(layout.Panels.Select(p => p.Id)), $"{name}: panels");
            Assert.True(Strings(expect["tree"])!.SequenceEqual(layout.Root!.PanelIds), $"{name}: tree");
            Assert.True(expect["focused"]?.GetValue<string>() == layout.Focused, $"{name}: focused");
            Assert.True((Strings(expect["hidden"]) ?? []).SequenceEqual(layout.Hidden), $"{name}: hidden");
            Assert.True(expect["depth"]!.GetValue<int>() == layout.Root.Depth, $"{name}: depth");
            if (expect["fractions"] is JsonArray fractions && layout.Root.IsSplit)
                Assert.True(fractions.Select(f => f!.GetValue<double>()).SequenceEqual(layout.Root.Fractions), $"{name}: fractions");
            var same = layout.ToBytes().SequenceEqual(input);
            Assert.True(expect["same_bytes"]!.GetValue<bool>() == same, $"{name}: same bytes {layout}");
            // Written once more, the repaired layout gives the same bytes.
            Assert.True(PanelLayout.Parse(layout.ToBytes()).ToBytes().SequenceEqual(layout.ToBytes()), $"{name}: written again");
        }
    }

    [Fact]
    public void InvalidExamples()
    {
        var invalid = Examples()["invalid"]!.AsArray();
        var codes = new HashSet<string>();
        foreach (var example in invalid)
        {
            var name = example!["name"]!.GetValue<string>();
            var text = example["text"]!.GetValue<string>();
            var code = example["code"]!.GetValue<string>();
            codes.Add(code);
            Assert.Contains(code, PanelLayoutProblems.All);
            var error = Assert.Throws<PanelLayoutException>(() => PanelLayout.Parse(text));
            Assert.True(code == error.Code, $"{name}: expected {code}, got {error.Code}");
            Assert.False(PanelLayout.TryParse(Encoding.UTF8.GetBytes(text), out _, out var problem));
            Assert.Equal(code, problem);
        }
        Assert.True(codes.SetEquals(PanelLayoutProblems.All), "every code has an example");
    }

    [Fact]
    public void ReadFallsBackToPreset()
    {
        var preset = PanelLayout.Single(new WorkspacePanel("p1", "viewer"));
        Assert.Equal(preset, PanelLayout.Read(null, preset));
        Assert.Equal(preset, PanelLayout.Read(Encoding.UTF8.GetBytes("{"), preset));
        Assert.Equal(preset, PanelLayout.Read(Encoding.UTF8.GetBytes("{\"version\":2}"), preset));
    }

    [Fact]
    public void AddRemoveAndRepair()
    {
        var layout = PanelLayout.Single(new WorkspacePanel("p1", "viewer"));
        Assert.True(layout.TryAdd(new WorkspacePanel(layout.NextPanelId(), "timeline"), out layout, edge: MosaicEdge.Bottom));
        Assert.Equal(["p1", "p2"], layout.Panels.Select(p => p.Id));
        Assert.Equal("p2", layout.Focused);
        Assert.False(layout.TryAdd(new WorkspacePanel("p1", "viewer"), out _)); // the id is taken
        layout = (layout with { Pinned = ["p2", "p2"] }).Normalized();
        Assert.Equal(["p2"], layout.Pinned);
        layout = layout.Remove("p2");
        Assert.Equal(["p1"], layout.Panels.Select(p => p.Id));
        Assert.Equal("p1", layout.Focused);
        Assert.Empty(layout.Pinned);
        Assert.True(layout.IsValid);
        Assert.False((layout with { Version = 2 }).IsValid);
    }

    [Fact]
    public void UnknownKeysAndOptionsTravel()
    {
        var text = "{\"focused\":\"p1\",\"panels\":[{\"id\":\"p1\",\"kind\":\"table\",\"lane\":{\"z\":1,\"a\":[1.5,2]},\"options\":{\"sort\":[\"-date\"],\"source\":\"items\"}}],\"pinned\":[],\"root\":{\"panel\":\"p1\"},\"stage\":\"design\",\"version\":1}";
        var layout = PanelLayout.Parse(text);
        Assert.Equal(text.Replace("{\"z\":1,\"a\":[1.5,2]}", "{\"a\":[1.5,2],\"z\":1}"), layout.ToCanonicalString());
        var panel = layout.Panels[0];
        Assert.Equal("items", panel.Options["source"]!.GetValue<string>());
        // A renderer changes its options; the rest stays.
        var next = layout.Update(panel with { Options = new JsonObject { ["source"] = "people" } });
        Assert.Contains("\"lane\":{\"a\":[1.5,2],\"z\":1}", next.ToCanonicalString());
        Assert.Contains("\"stage\":\"design\"", next.ToCanonicalString());
        Assert.Contains("\"source\":\"people\"", next.ToCanonicalString());
        Assert.Contains("\"source\":\"items\"", layout.ToCanonicalString()); // the old layout did not change
    }
}

public class WorkspaceCommandTests
{
    [Fact]
    public void CatalogIsValid()
    {
        var catalog = new JsonObject { ["contract"] = "nu9ve-commands/1", ["revision"] = "1", ["commands"] = WorkspaceCommands.Catalog() };
        Assert.Null(CommandCatalogRules.Problem(catalog));
        foreach (var entry in WorkspaceCommands.Catalog())
        {
            Assert.Equal("show", entry!["level"]!.GetValue<string>());
            Assert.Null(entry["run"]);
        }
        foreach (var command in WorkspaceCommands.All) Assert.Equal(command, WorkspaceCommands.FromId(command.Id()));
        Assert.Equal("workspace.toggle_maximize", WorkspaceCommand.ToggleMaximize.Id());
    }

    [Fact]
    public void Apply()
    {
        var layout = PanelLayout.Single(new WorkspacePanel("p1", "viewer"));
        layout.TryAdd(new WorkspacePanel("p2", "transcript"), out layout, "p1", MosaicEdge.Trailing);
        layout.TryAdd(new WorkspacePanel("p3", "timeline"), out layout, "p1", MosaicEdge.Bottom);
        layout = layout with { Focused = "p1" };
        string? maximized = null;
        WorkspaceStep Run(WorkspaceCommand command, Func<WorkspacePanel, string, WorkspacePanel>? maker = null)
        {
            var step = layout.Apply(command, maximized, newPanel: maker);
            layout = step.Layout;
            maximized = step.Maximized;
            return step;
        }
        Assert.True(Run(WorkspaceCommand.FocusRight).Changed);
        Assert.Equal("p2", layout.Focused);
        Assert.True(Run(WorkspaceCommand.FocusLeft).Changed);
        Assert.True(Run(WorkspaceCommand.FocusDown).Changed);
        Assert.Equal("p3", layout.Focused);
        Assert.False(Run(WorkspaceCommand.FocusDown).Changed); // at the edge nothing changes
        Assert.True(Run(WorkspaceCommand.ToggleMaximize).Changed);
        Assert.Equal("p3", maximized);
        Assert.True(Run(WorkspaceCommand.FocusNext).Changed);
        Assert.Equal(layout.Focused, maximized); // the maximized panel follows the focus
        Assert.False(Run(WorkspaceCommand.SplitRight).Changed); // no new panel without a maker
        Assert.True(Run(WorkspaceCommand.SplitRight, (spec, id) => new WorkspacePanel(id, spec.Kind)).Changed);
        Assert.Equal(4, layout.Panels.Count);
        Assert.Null(maximized);
        Assert.True(Run(WorkspaceCommand.Equalize).Changed);
        var focused = layout.Focused;
        Assert.True(Run(WorkspaceCommand.ClosePanel).Changed);
        Assert.Null(layout.Panel(focused));
        Assert.True(layout.IsValid);
        Assert.False(Run(WorkspaceCommand.Reset).Changed); // the app's: it reads its preset
    }
}

/// <summary>§3 «Ocultos», «Mínimos» and «Plegar»: a row of navigator, viewer and inspector, as a media editor lays it out.</summary>
public class MosaicVisibilityTests
{
    static readonly MosaicNode Row = Mosaic.H([0.2, 0.55, 0.25], Mosaic.P("nav"), Mosaic.P("viewer"), Mosaic.P("inspector"));

    static MosaicSize Least(string id) => id switch
    {
        "viewer" => new(520, 200),
        "inspector" => new(320, 120),
        _ => new(220, 120),
    };

    static PanelLayout Layout => new()
    {
        Root = Row, Panels = new[] { "nav", "viewer", "inspector" }.Select(id => new WorkspacePanel(id, id)).ToList(), Focused = "inspector",
    };

    [Fact]
    public void MinimumsPerPanelAndHidden()
    {
        Assert.Equal(220 + 520 + 320 + 12, Row.MinimumLength(true, 6, Least));
        Assert.Equal(200, Row.MinimumLength(false, 6, Least));
        Assert.Equal(220 + 520 + 6, Row.MinimumLength(true, 6, Least, Mosaic.Set("inspector")));
        Assert.Equal(new MosaicSize(520, 200), Row.MinimumSize(6, Least, Mosaic.Set("nav", "inspector")));
        Assert.Equal(372, Row.MinimumLength(true, 120, 6)); // the single least still works
    }

    [Fact]
    public void FramesSkipHiddenAndKeepTheirShares()
    {
        var bounds = new MosaicRect(0, 0, 1506, 600);
        var all = Row.Frames(bounds, 6, minimum: Least);
        Mosaic.Near(1494 * 0.55, all["viewer"].Width, 1e-6);
        var hidden = Row.Frames(bounds, 6, hiding: Mosaic.Set("inspector"), minimum: Least);
        Assert.False(hidden.ContainsKey("inspector"));
        // The two shown share the room by their own shares, 0.2 : 0.55, with one gap.
        Mosaic.Near(1500 * 0.2 / 0.75, hidden["nav"].Width, 1e-6);
        Mosaic.Near(1506, hidden["viewer"].MaxX, 1e-6);
        // Under its least, the navigator is lifted to 220.
        var narrow = Row.Frames(new MosaicRect(0, 0, 1078, 600), 6, minimum: Least);
        Mosaic.Near(220, narrow["nav"].Width, 1e-6);
        Assert.Empty(Row.Frames(bounds, hiding: Mosaic.Set("nav", "viewer", "inspector")));
    }

    [Fact]
    public void FoldingInOrderNeverTheLast()
    {
        string[] order = ["inspector", "nav"];
        IReadOnlySet<string> Fold(double width) => Row.Folding(order, new MosaicSize(width, 600), 6, Least);
        Assert.Empty(Fold(1100));
        Assert.True(Fold(1000).SetEquals(["inspector"]));
        Assert.True(Fold(700).SetEquals(["inspector", "nav"]));
        Assert.True(Fold(300).SetEquals(["inspector", "nav"])); // the viewer is not in the order: it never folds
        Assert.True(Row.Folding(["viewer", "nav", "inspector"], new MosaicSize(10, 10), 6, Least).SetEquals(["viewer", "nav"])); // the last shown stays
        Assert.True(Row.Folding(order, new MosaicSize(700, 600), 6, Least, Mosaic.Set("inspector")).SetEquals(["nav"])); // a hidden panel is not folded again
        Assert.True(Row.Folding(order, new MosaicSize(1100, 150), 6, Least).SetEquals(["inspector", "nav"])); // too short folds too
    }

    [Fact]
    public void ResizeAcrossAHiddenChild()
    {
        var next = MosaicNode.Resized([0.2, 0.3, 0.5], 0, 2, 0.1, [0, 0, 0]);
        Mosaic.Near(0.3, next[0]);
        Mosaic.Near(0.3, next[1]); // the hidden one keeps its share
        Mosaic.Near(0.4, next[2]);
        var held = MosaicNode.Resized([0.2, 0.3, 0.5], 0, 2, 0.5, [0, 0, 0.3]);
        Mosaic.Near(0.3, held[2]);
        Assert.Equal([0.5, 0.5], MosaicNode.Resized([0.5, 0.5], 0, 0, 0.1, [0, 0]));
    }

    [Fact]
    public void HideKeepsThePlaceAndMovesTheFocus()
    {
        var layout = Layout;
        Assert.True(layout.TrySetHidden("inspector", true, out layout));
        Assert.Equal(["inspector"], layout.Hidden);
        Assert.Equal("nav", layout.Focused); // the focus goes to the next panel shown
        Assert.Equal(Row, layout.Root); // the tree and its shares stay
        Assert.False(layout.TrySetHidden("inspector", true, out _));
        Assert.True(layout.TryToggleHidden("nav", out layout));
        Assert.Equal("viewer", layout.Focused);
        Assert.False(layout.TrySetHidden("viewer", true, out _)); // the last panel shown is never hidden
        Assert.False(layout.IsShown("nav"));
        Assert.True(layout.TryToggleHidden("inspector", out layout));
        Assert.Equal(["nav"], layout.Hidden);
        // Closing the last shown panel brings back a hidden one.
        layout = layout.Remove("viewer").Remove("inspector");
        Assert.Empty(layout.Hidden);
        Assert.Equal("nav", layout.Focused);
    }

    [Fact]
    public void HiddenOnTheWire()
    {
        Assert.Null(JsonNode.Parse(Layout.ToCanonicalString())!["hidden"]); // no key without hidden panels
        Assert.True(Layout.TrySetHidden("inspector", true, out var hidden));
        var read = PanelLayout.Parse(hidden.ToBytes());
        Assert.Equal(["inspector"], read.Hidden);
        Assert.Equal(hidden.ToBytes(), read.ToBytes());
        // Repair: ids out of the tree dropped, duplicates removed, and never all of them hidden.
        var repaired = (Layout with { Hidden = ["ghost", "nav", "nav", "viewer", "inspector"] }).Normalized();
        Assert.Equal(["nav", "viewer"], repaired.Hidden);
        Assert.Equal("inspector", repaired.Focused);
    }

    [Fact]
    public void CommandsSkipHiddenAndFolded()
    {
        var layout = Layout with { Focused = "nav" };
        layout.TrySetHidden("viewer", true, out layout);
        string? maximized = null;
        layout = layout.Apply(WorkspaceCommand.FocusNext, maximized).Layout;
        Assert.Equal("inspector", layout.Focused);
        layout = layout.Apply(WorkspaceCommand.FocusLeft, maximized).Layout;
        Assert.Equal("nav", layout.Focused); // left of the inspector, past the hidden viewer
        layout.TrySetHidden("viewer", false, out layout);
        layout = layout.Apply(WorkspaceCommand.FocusNext, maximized, Mosaic.Set("viewer")).Layout;
        Assert.Equal("inspector", layout.Focused); // a folded panel is skipped too
        Assert.Equal("inspector", layout.Root!.Neighbor("viewer", MosaicDirection.Right));
        Assert.Null(layout.Root.Neighbor("viewer", MosaicDirection.Right, Mosaic.Set("inspector")));
        var step = layout.Apply(WorkspaceCommand.ToggleMaximize, maximized);
        layout = step.Layout;
        maximized = step.Maximized;
        Assert.Equal("inspector", maximized);
        layout.TrySetHidden("inspector", true, out layout);
        Assert.Null(layout.Apply(WorkspaceCommand.Equalize, maximized).Maximized); // a hidden panel is not maximized
    }
}

/// <summary>What the views decide without drawing: kinds and their leasts, the fold order, a divider's room, the chrome.</summary>
public class MosaicChromeTests
{
    [Fact]
    public void KindsGiveLeastsTitlesAndFoldOrder()
    {
        var layout = new PanelLayout
        {
            Root = Mosaic.H([0.6, 0.4], Mosaic.P("viewer"), Mosaic.P("inspector")),
            Panels = [new WorkspacePanel("viewer", "viewer"), new WorkspacePanel("inspector", "inspector", "Detalles")],
            Focused = "viewer",
        }.Normalized();
        var kinds = new Dictionary<string, PanelKind>
        {
            ["viewer"] = new("viewer", "Visor", MinimumWidth: 520),
            ["inspector"] = new("inspector", "Inspector", MinimumWidth: 320, FoldOrder: 0),
        };
        PanelKind? Lookup(string kind) => kinds.GetValueOrDefault(kind);
        Assert.Equal(["inspector"], PanelKind.FoldingOrder(layout, Lookup));
        Assert.Equal(new MosaicSize(320, 120), PanelKind.MinimumSize(Lookup("inspector"), 120));
        Assert.Equal(new MosaicSize(120, 120), PanelKind.MinimumSize(null, 120));
        Assert.Equal("Visor", PanelKind.HeaderTitle(layout.Panels[0], Lookup("viewer")));
        Assert.Equal("Detalles", PanelKind.HeaderTitle(layout.Panels[1], Lookup("inspector")));
        Assert.Equal("unknown", PanelKind.HeaderTitle(new WorkspacePanel("x", "unknown"), null));
        // 520 + 6 + 320 do not fit in 700: the inspector folds; in 1000 nothing does.
        MosaicSize Least(string id) => PanelKind.MinimumSize(Lookup(layout.Panel(id)!.Kind), 120);
        var order = PanelKind.FoldingOrder(layout, Lookup);
        Assert.True(layout.Root!.Folding(order, new MosaicSize(700, 400), 6, Least).SetEquals(["inspector"]));
        Assert.Empty(layout.Root.Folding(order, new MosaicSize(1000, 400), 6, Least));
    }

    [Fact]
    public void DividerRoomKeepsLeastsAndHiddenShares()
    {
        var row = Mosaic.H([0.2, 0.3, 0.5], Mosaic.P("a"), Mosaic.P("b"), Mosaic.P("c"));
        MosaicSize Least(string _) => new(100, 100);
        var room = MosaicSplitRoom.Of(row, row.Fractions, 1012, 6, Least, Mosaic.Set("b"));
        Assert.Equal([0, 2], room.Shown);
        Mosaic.Near(1006, room.Available);
        Mosaic.Near(0.7, room.ShownShare);
        // Dragging the divider between a and c far to the right stops at c's least; b keeps its share.
        var dragged = room.Resized(room.OnScreen(row.Fractions), 0, 2);
        Mosaic.Near(0.3, dragged[1]);
        Mosaic.Near(100.0 / 1006 * 0.7, dragged[2]);
        var equal = room.Equalized(row.Fractions);
        Mosaic.Near(0.35, equal[0]);
        Mosaic.Near(0.3, equal[1]);
        Mosaic.Near(0.35, equal[2]);
        var step = room.Resized(room.OnScreen(row.Fractions), 0, MosaicMetrics.KeyStep);
        Mosaic.Near(0.2 + MosaicMetrics.KeyStep * 0.7, step[0]);
    }

    [Fact]
    public void ChromeFollowsTheSkin()
    {
        Assert.Equal(10, MosaicChrome.For(ThemeSkin.Glass).Radius);
        Assert.Equal(2, MosaicChrome.For(ThemeSkin.Gothic).Radius);
        Assert.Equal(0, MosaicChrome.For(ThemeSkin.Terminal).Radius);
        Assert.Equal(0, MosaicChrome.For(ThemeSkin.ClassicMac).Radius);
        Assert.Equal(0, MosaicChrome.For(ThemeSkin.Win9x).Radius);
        Assert.Equal(new MosaicMetrics(6, 120), new MosaicMetrics());
    }
}
