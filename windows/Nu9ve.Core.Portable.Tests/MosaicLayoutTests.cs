using Nu9ve.Workspace;
using Xunit;

namespace Nu9ve.Core.Tests;

// nu9ve-workspace-v1 §2–§3 and §6 on a layout that is not PanelLayout: MosaicLayout.swift's protocols in C#
// (IMosaicLayout). The panels of these layouts have no kind (a renderer and a source, as an app with its own panels
// keeps them), one layout keeps an app's own field, and another keeps no hidden panels. Every check and edit of the
// module must work on them, keep the app's fields, and give the same tree as on a PanelLayout.

/// <summary>A panel with no kind: what an app with its own panels keeps.</summary>
sealed record SourcedPanel(string Id, string Renderer, string Source) : IMosaicPanel;

/// <summary>An app's layout: the six fields of §2 and a field of its own.</summary>
sealed record SourcedLayout : IMosaicLayout<SourcedPanel, SourcedLayout>
{
    public int Version { get; init; } = MosaicLayouts.CurrentVersion;
    public MosaicNode? Root { get; init; }
    public IReadOnlyList<SourcedPanel> Panels { get; init; } = Array.Empty<SourcedPanel>();
    public IReadOnlyList<string> Pinned { get; init; } = Array.Empty<string>();
    public IReadOnlyList<string> Hidden { get; init; } = Array.Empty<string>();
    public string? Focused { get; init; }
    /// <summary>The app's own: the module never reads it and every edit keeps it.</summary>
    public string Page { get; init; } = "";

    public SourcedLayout With(MosaicLayoutParts<SourcedPanel> parts) => this with
    {
        Version = parts.Version, Root = parts.Root, Panels = parts.Panels, Pinned = parts.Pinned, Hidden = parts.Hidden,
        Focused = parts.Focused,
    };
}

/// <summary>A layout that keeps no hidden panels: hiding does nothing there.</summary>
sealed record UnhiddenLayout : IMosaicLayout<SourcedPanel, UnhiddenLayout>
{
    public int Version { get; init; } = MosaicLayouts.CurrentVersion;
    public MosaicNode? Root { get; init; }
    public IReadOnlyList<SourcedPanel> Panels { get; init; } = Array.Empty<SourcedPanel>();
    public IReadOnlyList<string> Pinned { get; init; } = Array.Empty<string>();
    public string? Focused { get; init; }

    public UnhiddenLayout With(MosaicLayoutParts<SourcedPanel> parts) => this with
    {
        Version = parts.Version, Root = parts.Root, Panels = parts.Panels, Pinned = parts.Pinned, Focused = parts.Focused,
    };
}

public class MosaicLayoutTests
{
    static SourcedLayout One() => new()
    {
        Root = MosaicNode.Panel("p1"),
        Panels = new[] { new SourcedPanel("p1", "table", "items") },
        Focused = "p1",
        Page = "data",
    };

    /// <summary>p1 | p2 in a row, p3 below p1, the focus on p1.</summary>
    static SourcedLayout Three()
    {
        var layout = One();
        Assert.True(layout.TryAdd(new SourcedPanel("p2", "chart", "items"), out layout, "p1", MosaicEdge.Trailing));
        Assert.True(layout.TryAdd(new SourcedPanel("p3", "map", "places"), out layout, "p1", MosaicEdge.Bottom));
        return layout.Focus("p1");
    }

    [Fact]
    public void AddMoveFocusUpdateAndRemoveKeepTheAppsFields()
    {
        var layout = One();
        Assert.True(layout.IsValid());
        Assert.Equal("p2", layout.NextPanelId());
        Assert.True(layout.TryAdd(new SourcedPanel("p2", "chart", "items"), out layout, "p1", MosaicEdge.Trailing));
        Assert.Equal(Mosaic.H(new[] { 0.5, 0.5 }, Mosaic.P("p1"), Mosaic.P("p2")), layout.Root);
        Assert.Equal("p2", layout.Focused);
        Assert.Equal("chart", layout.Panel("p2")!.Renderer);
        Assert.Equal("data", layout.Page);
        Assert.False(layout.TryAdd(new SourcedPanel("p1", "table", "other"), out var same)); // the id is taken
        Assert.Same(layout, same);

        Assert.True(layout.TryAdd(new SourcedPanel("p3", "map", "places"), out layout, "p1", MosaicEdge.Bottom));
        Assert.Equal(new[] { "p1", "p3", "p2" }, layout.Root!.PanelIds);
        Assert.True(layout.TryMove("p2", "p1", MosaicEdge.Center, out layout)); // a swap
        Assert.Equal(new[] { "p2", "p3", "p1" }, layout.Root!.PanelIds);
        Assert.False(layout.TryMove("p2", "nowhere", MosaicEdge.Leading, out _));

        layout = layout.Focus("p3");
        Assert.Equal("p3", layout.Focused);
        Assert.Equal("places", layout.FocusedPanel()!.Source);
        Assert.Same(layout, layout.Focus("nowhere"));
        layout = layout.Update(new SourcedPanel("p3", "map", "cities"));
        Assert.Equal("cities", layout.Panel("p3")!.Source);
        Assert.Same(layout, layout.Update(new SourcedPanel("p9", "map", "cities")));

        layout = layout.WithFractions(new[] { 0.7, 0.3 }, Array.Empty<int>());
        Mosaic.Near(0.7, layout.Root!.Fractions[0]);

        layout = layout.Remove("p3");
        Assert.Equal(new[] { "p2", "p1" }, layout.Root!.PanelIds);
        Assert.Equal("p2", layout.Focused); // the focus goes to the first panel shown
        Assert.Equal(new[] { "p1", "p2" }, layout.Panels.Select(p => p.Id)); // the list keeps its order
        Assert.True(layout.IsValid());
        Assert.Equal("data", layout.Page);
    }

    [Fact]
    public void RepairAsPanelLayoutDoes()
    {
        var broken = new SourcedLayout
        {
            Version = 3,
            Root = Mosaic.H(new[] { 0.5, 0.5 }, Mosaic.P("p1"), Mosaic.P("ghost")),
            Panels = new[] { new SourcedPanel("p1", "table", "items"), new SourcedPanel("p1", "chart", "twice"), new SourcedPanel("p2", "chart", "items") },
            Pinned = new[] { "p2", "p2", "ghost" },
            Hidden = new[] { "ghost" },
            Focused = "ghost",
            Page = "data",
        };
        Assert.False(broken.IsValid());
        var repaired = broken.Normalized();
        Assert.True(repaired.IsValid());
        Assert.Equal(MosaicLayouts.CurrentVersion, repaired.Version);
        Assert.Equal(new[] { "p1", "p2" }, repaired.Root!.PanelIds);
        Assert.Equal("table", repaired.Panel("p1")!.Renderer); // the first of two with one id stays
        Assert.Equal(new[] { "p2" }, repaired.Pinned);
        Assert.Empty(repaired.Hidden);
        Assert.Equal("p1", repaired.Focused);
        Assert.Equal("data", repaired.Page);

        // The same repair as the module's own record, panel for panel.
        var record = new PanelLayout
        {
            Version = 3,
            Root = broken.Root,
            Panels = new[] { new WorkspacePanel("p1", "table"), new WorkspacePanel("p1", "chart"), new WorkspacePanel("p2", "chart") },
            Pinned = broken.Pinned,
            Hidden = broken.Hidden,
            Focused = broken.Focused,
        }.Normalized();
        Assert.Equal(record.Root, repaired.Root);
        Assert.Equal(record.Pinned, repaired.Pinned);
        Assert.Equal(record.Focused, repaired.Focused);
    }

    [Fact]
    public void HiddenPanelsKeepTheirPlace()
    {
        var layout = One();
        Assert.True(layout.TryAdd(new SourcedPanel("p2", "chart", "items"), out layout, "p1", MosaicEdge.Trailing));
        var root = layout.Root;
        Assert.True(layout.TrySetHidden("p2", true, out layout));
        Assert.Equal(new[] { "p2" }, layout.Hidden);
        Assert.Equal(root, layout.Root); // its place and share stay
        Assert.Equal("p1", layout.Focused); // the focus left it
        Assert.False(layout.IsShown("p2"));
        Assert.True(layout.IsShown("p1"));
        Assert.Contains("p2", layout.Hiding());
        Assert.False(layout.TrySetHidden("p1", true, out _)); // the last one shown stays
        Assert.False(layout.TrySetHidden("p2", true, out _)); // already hidden
        Assert.True(layout.TryToggleHidden("p2", out layout));
        Assert.Empty(layout.Hidden);
        Assert.Equal("data", layout.Page);
    }

    [Fact]
    public void ALayoutWithoutHiddenPanelsNeverHides()
    {
        var layout = new UnhiddenLayout
        {
            Root = Mosaic.H(new[] { 0.5, 0.5 }, Mosaic.P("p1"), Mosaic.P("p2")),
            Panels = new[] { new SourcedPanel("p1", "table", "items"), new SourcedPanel("p2", "chart", "items") },
            Focused = "p2",
        };
        Assert.True(layout.IsValid());
        Assert.False(layout.TrySetHidden("p2", true, out var same));
        Assert.Same(layout, same);
        Assert.Empty(((IMosaicLayout<SourcedPanel, UnhiddenLayout>)layout).Hidden);
        Assert.True(layout.IsShown("p2"));
        var step = layout.Apply(WorkspaceCommand.FocusNext, null);
        Assert.True(step.Changed);
        Assert.Equal("p1", step.Layout.Focused);
        Assert.Equal(new[] { "p1" }, layout.Remove("p2").Panels.Select(p => p.Id));
    }

    [Fact]
    public void CommandsRunOnTheAppsLayout()
    {
        var layout = Three();
        string? maximized = null;
        MosaicStep<SourcedLayout> Run(WorkspaceCommand command, Func<SourcedPanel, string, SourcedPanel>? maker = null)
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
        Assert.False(Run(WorkspaceCommand.SplitRight).Changed); // no new panel without a maker
        Assert.True(Run(WorkspaceCommand.SplitRight, (spec, id) => spec with { Id = id }).Changed);
        Assert.Null(maximized);
        Assert.Equal("p4", layout.Focused);
        Assert.Equal("places", layout.Panel("p4")!.Source); // the copy keeps the app's source
        layout = layout.WithFractions(new[] { 0.7, 0.3 }, Array.Empty<int>());
        Assert.True(Run(WorkspaceCommand.Equalize).Changed);
        Mosaic.Near(0.5, layout.Root!.Fractions[0]);
        Assert.True(Run(WorkspaceCommand.ClosePanel).Changed);
        Assert.Null(layout.Panel("p4"));
        Assert.True(layout.IsValid());
        Assert.Equal("data", layout.Page);

        // Hidden and folded panels are skipped as on a PanelLayout.
        Assert.True(layout.TrySetHidden("p2", true, out layout));
        layout = layout.Focus("p1");
        var skipped = layout.Apply(WorkspaceCommand.FocusNext, null, Mosaic.Set("p3"));
        Assert.False(skipped.Changed); // p2 hidden and p3 folded: p1 is the only one shown
    }

    [Fact]
    public void SameTreeAsPanelLayout()
    {
        var mine = Three();
        var record = PanelLayout.Single(new WorkspacePanel("p1", "table"));
        Assert.True(record.TryAdd(new WorkspacePanel("p2", "chart"), out record, "p1", MosaicEdge.Trailing));
        Assert.True(record.TryAdd(new WorkspacePanel("p3", "map"), out record, "p1", MosaicEdge.Bottom));
        record = record.Focus("p1");
        Assert.Equal(record.Root, mine.Root);
        foreach (var command in new[] { WorkspaceCommand.FocusRight, WorkspaceCommand.FocusDown, WorkspaceCommand.FocusPrevious, WorkspaceCommand.ClosePanel })
        {
            var theirs = record.Apply(command, null);
            var ours = mine.Apply(command, null);
            Assert.Equal(theirs.Changed, ours.Changed);
            Assert.Equal(theirs.Layout.Root, ours.Layout.Root);
            Assert.Equal(theirs.Layout.Focused, ours.Layout.Focused);
            record = theirs.Layout;
            mine = ours.Layout;
        }
    }
}
