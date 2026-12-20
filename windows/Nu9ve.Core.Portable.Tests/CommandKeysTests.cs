using System.Text.Json.Nodes;
using Nu9ve.Commands;
using Nu9ve.Shell;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>
/// The reader's side of the catalog (nu9ve-commands-v1 §1 <c>keys</c>, interaction §1, §5 and §6, windows-app-v1 §4): the
/// cases of ReaderTests in swift/Tests/Nu9veCommandsTests for keys and search, then what only Windows has (the chords,
/// their text and the bindings), and every key of data/commands-examples-v1.json.
/// </summary>
public class CommandKeysTests
{
    static CatalogCommand C(string id, string title, string group, string? keys = null, string? shortText = null,
        string kind = "trigger", string? help = null)
    {
        var command = CatalogCommand.Make(id, title, group, keys, shortText, kind);
        if (help is not null) command = command with { Fields = new JsonObject { ["help"] = help } };
        return command;
    }

    static readonly CatalogCommand[] Catalog =
    {
        C("app.settings", "Ajustes…", "App", "⌘,"),
        C("app.quit", "Salir", "App", "⌘Q"),
        C("file.open", "Abrir…", "Archivo", "⌘O"),
        C("file.open_recent", "Abrir reciente", "Archivo"),
        C("file.clear_recent", "Borrar menú", "Archivo"),
        C("file.export", "Exportar…", "Archivo", "⇧⌘E"),
        C("edit.undo", "Deshacer", "Edición", "⌘Z"),
        C("edit.redo", "Rehacer", "Edición", "⇧⌘Z"),
        C("edit.copy", "Copiar", "Edición", "⌘C"),
        C("edit.copy_settings", "Copiar ajustes", "Edición", "⇧⌘C"),
        C("photo.rate_3", "Tres estrellas", "Foto", "3", "★3", help: "Califica con tres estrellas"),
        C("photo.pick", "Elegir", "Foto", "P", help: "Marca la foto como elegida"),
        C("nav.zoom", "Zoom 100 %", "Navegar", "Espacio"),
        C("nav.back", "Volver", "Navegar", "Esc"),
        C("canvas.zoom", "Pellizcar para acercar", "Navegar", "Pellizcar", kind: "gesture"),
        C("help.shortcuts", "Atajos de teclado", "Ayuda", "⌘/"),
    };

    static CatalogCommand Command(string id) => Catalog.First(command => command.Id == id);
    static string[] Ids(IEnumerable<CatalogCommand> commands) => commands.Select(command => command.Id).ToArray();
    static KeyShortcut S(string text) => KeyShortcut.Read(text) ?? throw new InvalidOperationException(text);
    static ShortcutKey Char(string c) => ShortcutKey.Char(c) ?? throw new InvalidOperationException(c);

    // MARK: Keys, as in Swift

    [Fact]
    public void ModifiersAndOneKey()
    {
        var quit = S("⌘Q");
        Assert.Equal(KeyModifiers.Command, quit.Modifiers);
        Assert.Equal(Char("q"), quit.Key);
        var all = S("⌃⌥⇧⌘F");
        Assert.Equal(KeyModifiers.Control | KeyModifiers.Option | KeyModifiers.Shift | KeyModifiers.Command, all.Modifiers);
        Assert.Equal(Char("f"), all.Key);
        Assert.Equal(Char(","), S("⌘,").Key);
        Assert.True(S("↑").Key.IsArrow);
        Assert.Equal(KeyModifiers.None, S("↑").Modifiers);
        Assert.False(S("⌘/").Key.IsArrow);
    }

    [Fact]
    public void AnythingElseIsNoShortcut()
    {
        foreach (var text in new[] { "", "⌘", "⌘QQ", "Cmd+Q", "⌘ Q", " ", "⌘⌘Q", "⌥⌥", "F0", "F36", "F01", "Pellizcar", "\u0007" })
            Assert.True(KeyShortcut.Read(text) is null, text);
    }

    [Fact]
    public void AShortcutIsWrittenAsTheCatalogWritesIt()
    {
        Assert.Equal("⇧⌘Z", new KeyShortcut(Char("z"), KeyModifiers.Command | KeyModifiers.Shift).Text);
        Assert.Equal("⌥S", new KeyShortcut(Char("s"), KeyModifiers.Option).Text);
        Assert.Equal("↑", new KeyShortcut(Char("↑"), KeyModifiers.None).Text);
        Assert.Equal("⌘Espacio", new KeyShortcut(Char(" "), KeyModifiers.Command).Text);
        Assert.Null(ShortcutKey.Char("\u0008"));
        Assert.Null(ShortcutKey.Char("⌘"));
        Assert.Null(ShortcutKey.F(36));
    }

    [Fact]
    public void NamedKeysAndTheirNames()
    {
        var export = S("⇧⌘E");
        Assert.Equal(KeyModifiers.Shift | KeyModifiers.Command, export.Modifiers);
        foreach (var name in new[] { "left", "right", "up", "down", "space", "return", "escape", "delete", "home", "tab", "q", "=", "f5" })
            Assert.Equal(name, (ShortcutKey.FromName(name) ?? throw new InvalidOperationException(name)).Name);
        Assert.Null(ShortcutKey.FromName("nope"));
        var glyphs = new Dictionary<string, string>
        {
            ["left"] = "←", ["right"] = "→", ["up"] = "↑", ["down"] = "↓", ["space"] = "Espacio", ["return"] = "↩",
            ["escape"] = "⎋", ["delete"] = "⌫", ["home"] = "↖", ["tab"] = "⇥", ["q"] = "Q", ["f5"] = "F5",
        };
        foreach (var (name, glyph) in glyphs) Assert.Equal(glyph, ShortcutKey.FromName(name)?.Text);
        Assert.Equal(KeyModifiers.Shift | KeyModifiers.Command, KeyModifierText.FromNames(new[] { "shift", "command", "hyper" }));
        Assert.Equal(new[] { "shift", "command" }, (KeyModifiers.Shift | KeyModifiers.Command).Names());
        Assert.Equal("⇧⌘", (KeyModifiers.Command | KeyModifiers.Shift).Text());
        Assert.Equal(KeyModifiers.Option, KeyModifierText.FromGlyph('⌥'));
    }

    [Fact]
    public void OtherSpellingsAndOrdersReadTheSame()
    {
        var pairs = new (string Text, string Canonical)[]
        {
            ("⌘⇧z", "⇧⌘Z"), ("⌘⌥←", "⌥⌘←"), ("Space", "Espacio"), ("space", "Espacio"), ("␣", "Espacio"),
            ("Esc", "⎋"), ("ESC", "⎋"), ("escape", "⎋"), ("Tab", "⇥"), ("⏎", "↩"), ("Return", "↩"), ("Intro", "↩"),
            ("⌘Backspace", "⌘⌫"), ("Inicio", "↖"), ("Fin", "↘"), ("page up", "⇞"), ("⌃f5", "⌃F5"), ("⇧⌥⌃⌘k", "⌃⌥⇧⌘K"),
        };
        foreach (var (text, canonical) in pairs) Assert.True(canonical == KeyShortcut.Canonical(text), text);
    }

    [Fact]
    public void TextToShortcutToTextIsTheSame()
    {
        var texts = new List<string> { "⇧⌘Z", "⌥⌘←", "Espacio", "⌘,", "⌘?", "⌘+", "⌥⇧⌘E", "⌃⌘F", "⇧↓", "⌘[", "⌘1", "⌘/", "⌫", "⌘\\", "⇧⌘Espacio", "Ñ", "⌘É" };
        var modifierSets = new[] { KeyModifiers.None, KeyModifiers.Command, KeyModifiers.Shift | KeyModifiers.Command,
            KeyModifiers.Control | KeyModifiers.Option | KeyModifiers.Shift | KeyModifiers.Command };
        foreach (var key in ShortcutKey.AllNamed())
            foreach (var modifiers in modifierSets) texts.Add(modifiers.Text() + key.Text);
        foreach (var text in texts)
        {
            var shortcut = KeyShortcut.Read(text);
            Assert.True(shortcut is not null, text);
            Assert.Equal(text, shortcut!.Value.Text);
            Assert.Equal(shortcut, KeyShortcut.Read(shortcut.Value.Text));
            Assert.True(ShortcutKey.FromName(shortcut.Value.Key.Name) == shortcut.Value.Key, text);
        }
    }

    [Fact]
    public void ACommandsKeysAreItsShortcut()
    {
        Assert.Equal(S("⇧⌘Z"), Command("edit.redo").Shortcut);
        Assert.Equal("⎋", Command("nav.back").Shortcut?.Text);
        Assert.Null(Command("file.open_recent").Shortcut);
        Assert.Null(Command("canvas.zoom").Shortcut);
    }

    // MARK: Windows

    [Fact]
    public void WindowsPressesTheCatalogsKeysWithItsOwnModifiers()
    {
        Assert.Equal(new KeyChord(Modifiers.Ctrl, "Comma"), WindowsKeys.Chord("⌘,"));
        Assert.Equal(new KeyChord(Modifiers.Ctrl | Modifiers.Shift, "E"), WindowsKeys.Chord("⇧⌘E"));
        Assert.Equal(new KeyChord(Modifiers.Ctrl | Modifiers.Alt, "S"), WindowsKeys.Chord("⌥⌘S"));
        Assert.Equal(new KeyChord(Modifiers.Ctrl | Modifiers.Alt, "Left"), WindowsKeys.Chord("⌃⌥←"));
        Assert.Equal(new KeyChord(Modifiers.Ctrl, "Tab"), WindowsKeys.Chord("⌃⇥"));
        Assert.Equal(new KeyChord(Modifiers.None, "Space"), WindowsKeys.Chord("Espacio"));
        Assert.Equal(new KeyChord(Modifiers.None, "Escape"), WindowsKeys.Chord("⎋"));
        Assert.Equal(new KeyChord(Modifiers.Ctrl, "Back"), WindowsKeys.Chord("⌘⌫"));
        Assert.Equal(new KeyChord(Modifiers.None, "P"), WindowsKeys.Chord("P"));
        Assert.Equal(new KeyChord(Modifiers.Ctrl, "1"), WindowsKeys.Chord("⌘1"));
    }

    [Fact]
    public void TheTableOfWindowsHasItsOwnCases()
    {
        Assert.Equal(new KeyChord(Modifiers.None, "F11"), WindowsKeys.Chord("⌃⌘F"));
        Assert.Equal(new[] { new KeyChord(Modifiers.Ctrl, "Y"), new KeyChord(Modifiers.Ctrl | Modifiers.Shift, "Z") }, WindowsKeys.Chords(S("⇧⌘Z")));
        Assert.Equal(new KeyChord(Modifiers.None, "F1"), WindowsKeys.Chord("⌘?"));
        Assert.Null(WindowsKeys.Chord("⌘Q"));
        // Both ⌃ and ⌘ would be Ctrl; a function key past F24 has no virtual key; a gesture is no shortcut.
        Assert.Null(WindowsKeys.Chord("⌃⌘K"));
        Assert.Null(WindowsKeys.Chord("F30"));
        Assert.Null(WindowsKeys.Chord("Pellizcar"));
        Assert.Null(WindowsKeys.Chord((string?)null));
    }

    [Fact]
    public void WindowsWritesTheKeysInItsLanguage()
    {
        Assert.Equal("Ctrl+Mayús+Z", WindowsKeys.Text(new KeyChord(Modifiers.Ctrl | Modifiers.Shift, "Z")));
        Assert.Equal("Ctrl+Shift+Z", WindowsKeys.Text(new KeyChord(Modifiers.Ctrl | Modifiers.Shift, "Z"), english: true));
        Assert.Equal("Ctrl+,", WindowsKeys.Text("⌘,"));
        Assert.Equal("Ctrl+Mayús+Alt+E", WindowsKeys.Text("⌥⇧⌘E"));
        Assert.Equal("Ctrl+Alt+←", WindowsKeys.Text("⌃⌥←"));
        Assert.Equal("Espacio", WindowsKeys.Text("Espacio"));
        Assert.Equal("Space", WindowsKeys.Text("Espacio", english: true));
        Assert.Equal("Ctrl+Retroceso", WindowsKeys.Text("⌘⌫"));
        Assert.Equal("F11", WindowsKeys.Text("⌃⌘F"));
        Assert.Equal("Ctrl+Y", WindowsKeys.Text("⇧⌘Z"));
        Assert.Null(WindowsKeys.Text("⌘Q"));
        // KeyChord.Label, the English text the shell already used, knows the same punctuation.
        Assert.Equal("Ctrl+.", new KeyChord(Modifiers.Ctrl, "Period").Label);
    }

    [Fact]
    public void TheWindowsWayOfWritingKeysIsReadBack()
    {
        Assert.Equal(new KeyChord(Modifiers.Ctrl | Modifiers.Shift, "Z"), WindowsKeys.ParseChord("Ctrl+Shift+Z"));
        Assert.Equal(new KeyChord(Modifiers.Ctrl | Modifiers.Shift, "Z"), WindowsKeys.ParseChord("ctrl+mayús+z"));
        Assert.Equal(new KeyChord(Modifiers.Ctrl, "Plus"), WindowsKeys.ParseChord("Ctrl++"));
        Assert.Equal(new KeyChord(Modifiers.Alt, "Left"), WindowsKeys.ParseChord("Alt+Left"));
        Assert.Equal(new KeyChord(Modifiers.None, "F11"), WindowsKeys.ParseChord("F11"));
        Assert.Equal(new KeyChord(Modifiers.Ctrl, "Comma"), WindowsKeys.ParseChord("Ctrl+,"));
        Assert.Null(WindowsKeys.ParseChord("Ctrl+Ctrl+Z"));
        Assert.Null(WindowsKeys.ParseChord("Cmd+Q"));
        Assert.Null(WindowsKeys.ParseChord("Ctrl+"));
        foreach (var keys in new[] { "⌘,", "⇧⌘E", "⌃⌥←", "Espacio", "⌘⌫", "⌘1", "P" })
        {
            var chord = WindowsKeys.Chord(keys)!.Value;
            Assert.Equal(chord, WindowsKeys.ParseChord(WindowsKeys.Text(chord)));
            Assert.Equal(chord, WindowsKeys.ParseChord(WindowsKeys.Text(chord, english: true)));
            Assert.True(WindowsKeys.IsTypable(chord.Key), keys);
        }
        Assert.False(WindowsKeys.IsTypable("Ñ"));
    }

    // MARK: Bindings and conflicts

    [Fact]
    public void BindingsFollowTheCatalogAndThePersonsChanges()
    {
        var bindings = CommandKeys.Bindings(Catalog);
        Assert.Equal(Catalog.Length, bindings.Length);
        Assert.Equal(new KeyChord(Modifiers.Ctrl, "Y"), bindings.First(b => b.Id == "edit.redo").Chord);
        Assert.Empty(bindings.First(b => b.Id == "canvas.zoom").Chords);
        Assert.Empty(bindings.First(b => b.Id == "app.quit").Chords);
        Assert.Equal("Ctrl+Mayús+E", bindings.First(b => b.Id == "file.export").Text());

        var overrides = new Dictionary<string, string?> { ["file.export"] = "⌥⌘E", ["nav.back"] = null };
        var changed = CommandKeys.Bindings(Catalog, overrides);
        var export = changed.First(b => b.Id == "file.export");
        Assert.True(export.IsRemapped);
        Assert.Equal("⇧⌘E", export.DefaultKeys);
        Assert.Equal(new KeyChord(Modifiers.Ctrl | Modifiers.Alt, "E"), export.Chord);
        Assert.Null(changed.First(b => b.Id == "nav.back").Chord);
        Assert.Equal(new[] { "file.export", "nav.back" }, CommandKeys.Changed(changed).Keys.OrderBy(id => id, StringComparer.Ordinal).ToArray());
        Assert.Empty(CommandKeys.Changed(bindings));
    }

    [Fact]
    public void ACatalogWithoutRepeatsHasNoConflicts()
    {
        Assert.Empty(CommandKeys.Conflicts(CommandKeys.Bindings(Catalog)));
    }

    [Fact]
    public void TheSameChordConflictsInTheSameScopeOrWithAGlobal()
    {
        var commands = new[] { C("a.one", "Uno", "G", "⌘1"), C("b.two", "Dos", "G", "⌘1"), C("c.three", "Tres", "G", "⌥F4") };
        var global = CommandKeys.Bindings(commands);
        var conflicts = CommandKeys.Conflicts(global);
        Assert.Contains(new CommandKeyConflict("c.three", null, new KeyChord(Modifiers.Alt, "F4")), conflicts);
        Assert.Contains(new CommandKeyConflict("a.one", "b.two", new KeyChord(Modifiers.Ctrl, "1")), conflicts);

        ShortcutScope Scope(CatalogCommand command) => command.Id == "a.one" ? ShortcutScope.View : ShortcutScope.Panel;
        var apart = CommandKeys.Bindings(commands.Take(2), scope: Scope);
        Assert.Empty(CommandKeys.Conflicts(apart));
    }

    [Fact]
    public void AReassignmentIsCheckedBeforeItIsMade()
    {
        var bindings = CommandKeys.Bindings(Catalog);
        Assert.Equal(new[] { new CommandKeyConflict("photo.pick", "file.open", new KeyChord(Modifiers.Ctrl, "O")) },
            CommandKeys.Check(bindings, "photo.pick", "⌘O"));
        Assert.Equal(new[] { new CommandKeyConflict("photo.pick", null, new KeyChord(Modifiers.Alt, "F4")) },
            CommandKeys.Check(bindings, "photo.pick", "⌥F4"));
        Assert.Empty(CommandKeys.Check(bindings, "photo.pick", "⌘K"));
        Assert.Empty(CommandKeys.Check(bindings, "photo.pick", null));
        // Giving a command its own keys again is no conflict.
        Assert.Empty(CommandKeys.Check(bindings, "file.open", "⌘O"));
        Assert.Equal("file.open", CommandKeys.Find(bindings, new KeyChord(Modifiers.Ctrl, "O"))?.Id);
    }

    // MARK: Search, as in Swift

    [Fact]
    public void TitlesKeysAndEmpty()
    {
        Assert.Contains("file.open", Ids(CommandSearch.Matching(Catalog, "abrir")));
        Assert.Equal(new[] { "app.quit" }, Ids(CommandSearch.Matching(Catalog, "⌘Q")));
        Assert.Equal(Catalog.Length, CommandSearch.Matching(Catalog, "").Length);
        Assert.Equal(Ids(Catalog), Ids(CommandSearch.Matching(Catalog, "   ")));
    }

    [Fact]
    public void HelpLinesAreSearchedWhenTheAppGivesThem()
    {
        IEnumerable<string> Help(CatalogCommand command) => command.Extra("help") is { } help ? new[] { help } : Array.Empty<string>();
        Assert.Empty(CommandSearch.Matching(Catalog, "califica"));
        Assert.Equal(new[] { "photo.rate_3" }, Ids(CommandSearch.Matching(Catalog, "califica", Help)));
        Assert.Equal(new[] { "photo.pick" }, Ids(CommandSearch.Matching(Catalog, "elegida", Help)));
    }

    [Fact]
    public void AccentsAndCaseDoNotMatter()
    {
        Assert.Equal(new[] { "edit.undo", "edit.redo", "edit.copy", "edit.copy_settings" }, Ids(CommandSearch.Matching(Catalog, "EDICION")));
        Assert.Equal(new[] { "file.clear_recent" }, Ids(CommandSearch.Matching(Catalog, "menu")));
        Assert.Equal(new[] { "help.shortcuts" }, Ids(CommandSearch.Matching(Catalog, "atajos teclado")));
        Assert.Equal(new[] { "help.shortcuts" }, Ids(CommandSearch.Matching(Catalog, "teclado atajos")));
        Assert.Equal("ano edicion", CommandSearch.Fold("Ａño Édición"));
    }

    [Fact]
    public void TheBestMatchGoesFirst()
    {
        Assert.Equal(new[] { "edit.copy", "edit.copy_settings" }, Ids(CommandSearch.Matching(Catalog, "copiar")));
        Assert.Equal(new[] { "app.settings", "edit.copy_settings" }, Ids(CommandSearch.Matching(Catalog, "ajustes")));
        Assert.Equal(CommandMatchRank.Title, new CommandSearch("copiar").Rank(Command("edit.copy")));
        Assert.Equal(CommandMatchRank.TitlePrefix, new CommandSearch("cop").Rank(Command("edit.copy")));
        Assert.Equal(CommandMatchRank.TitlePrefix, new CommandSearch("export").Rank(Command("file.export")));
        Assert.Equal(CommandMatchRank.ShortOrId, new CommandSearch("★").Rank(Command("photo.rate_3")));
        Assert.Equal(CommandMatchRank.ShortOrId, new CommandSearch("settings").Rank(Command("edit.copy_settings")));
        Assert.Equal(CommandMatchRank.Contains, new CommandSearch("ellas").Rank(Command("photo.rate_3")));
        Assert.Equal(CommandMatchRank.Elsewhere, new CommandSearch("archivo").Rank(Command("file.export")));
    }

    [Fact]
    public void AKeyIsFoundByItsKeys()
    {
        Assert.Equal(new[] { "edit.redo" }, Ids(CommandSearch.Matching(Catalog, "⇧⌘z")));
        Assert.Equal(new[] { "edit.redo" }, Ids(CommandSearch.Matching(Catalog, "⌘⇧Z")));
        Assert.Equal(new[] { "nav.zoom" }, Ids(CommandSearch.Matching(Catalog, "space")));
        Assert.Equal("photo.pick", CommandSearch.Matching(Catalog, "p").First().Id);
        Assert.True(CommandSearch.Matching(Catalog, "p").Length > 1);
        Assert.Equal(new[] { "file.export", "edit.redo", "edit.copy_settings" }, Ids(CommandSearch.Matching(Catalog, "⇧⌘")));
    }

    [Fact]
    public void OnWindowsAKeyCanBeWrittenAsWindowsWritesIt()
    {
        Assert.Equal(new[] { "file.export" }, Ids(CommandSearch.Matching(Catalog, "Ctrl+Mayús+E")));
        Assert.Equal(new[] { "edit.redo" }, Ids(CommandSearch.Matching(Catalog, "ctrl+y")));
        Assert.Equal(new[] { "edit.redo" }, Ids(CommandSearch.Matching(Catalog, "Ctrl+Shift+Z")));
        Assert.Empty(CommandSearch.Matching(Catalog, "Ctrl+K"));
    }

    // MARK: The contract's examples

    [Fact]
    public void EveryKeyOfTheContractsExamplesIsAShortcutButAGesture()
    {
        var seen = 0;
        foreach (var example in Examples.Load("commands-examples-v1.json")["valid"]!.AsArray())
        {
            Assert.True(CatalogCommands.TryRead(example!["text"]!.GetValue<string>(), out var commands, out var problem), problem);
            foreach (var command in commands.Where(command => command.Keys is not null))
            {
                seen++;
                Assert.True((command.Shortcut is not null) == !command.IsGesture, $"{command.Id}: {command.Keys}");
            }
            Assert.Empty(CommandKeys.Conflicts(CommandKeys.Bindings(commands)));
        }
        Assert.True(seen >= 4);
    }

    [Fact]
    public void ACatalogIsReadWithItsFieldsAndGroups()
    {
        var text = Examples.Load("commands-examples-v1.json")["valid"]!.AsArray()[0]!["text"]!.GetValue<string>();
        Assert.True(CatalogCommands.TryRead(text, out var commands, out _));
        var stems = commands.First(command => command.Id == "track.separate_stems");
        Assert.Equal("⌥⌘S", stems.Keys);
        Assert.True(stems.Long);
        Assert.Equal("track_separate_stems", stems.RunMethod);
        Assert.Equal("Ctrl+Alt+S", WindowsKeys.Text(stems.Keys));
        var groups = CatalogCommands.Groups(commands);
        Assert.Equal(commands.Select(command => command.Group).Distinct().ToArray(), groups.Select(group => group.Name).ToArray());
        Assert.Equal(commands.Length, groups.Sum(group => group.Commands.Length));
        Assert.False(CatalogCommands.TryRead("[]", out _, out var problem));
        Assert.Equal(CommandProblems.NotObject, problem);
    }
}

/// <summary>The shared examples of data/, found from the test's folder up.</summary>
static class Examples
{
    public static string Path(string name)
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(System.IO.Path.Combine(dir.FullName, "data", name))) dir = dir.Parent;
        Assert.NotNull(dir);
        return System.IO.Path.Combine(dir!.FullName, "data", name);
    }

    public static JsonNode Load(string name) => JsonNode.Parse(File.ReadAllText(Path(name)))!;
}
