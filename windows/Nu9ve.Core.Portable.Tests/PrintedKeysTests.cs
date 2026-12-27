using Nu9ve.Commands;
using Nu9ve.Shell;
using Xunit;

namespace Nu9ve.Core.Tests;

/// <summary>The keyboard is one for the whole process: these tests run alone.</summary>
[CollectionDefinition(nameof(PrintedKeysTests), DisableParallelization = true)]
public sealed class PrintedKeysCollection;

/// <summary>Keys written as the keyboard prints them (<see cref="WindowsKeys.Printed"/>), here a Latin American one.</summary>
[Collection(nameof(PrintedKeysTests))]
public sealed class PrintedKeysTests : IDisposable
{
    static string? LatinAmerican(string key) => key switch
    {
        "Equal" => "+", "Minus" => "-", "Comma" => ",", "Period" => ".", "Slash" => "}", "Backquote" => "Ñ",
        "Semicolon" => "´", "BracketLeft" => "'", "Backslash" => "|", "BracketRight" => "¿", "Quote" => "{",
        _ => null,
    };

    static KeyChord Ctrl(string key) => new(Modifiers.Ctrl, key);

    public PrintedKeysTests() => WindowsKeys.Printed = LatinAmerican;

    public void Dispose() => WindowsKeys.Printed = null;

    [Fact]
    public void AKeyIsWrittenAsTheKeyboardPrintsIt()
    {
        Assert.Equal("Ctrl+Mayús+|", WindowsKeys.Text(new KeyChord(Modifiers.Ctrl | Modifiers.Shift, "Backslash")));
        Assert.Equal("Ctrl++", WindowsKeys.Text("⌘="));
        Assert.Equal("Ctrl+'", WindowsKeys.Text("⌘[", english: true));
        Assert.Equal("Ctrl+}", Ctrl("Slash").Label);
        // What the keyboard does not change stays: letters, named keys and their words.
        Assert.Equal("Ctrl+Mayús+E", WindowsKeys.Text("⇧⌘E"));
        Assert.Equal("Espacio", WindowsKeys.KeyText("Space"));
        Assert.Equal("Alt+Left", new KeyChord(Modifiers.Alt, "Left").Label);
    }

    [Fact]
    public void WithoutAKeyboardTheTextIsTheUsOne()
    {
        WindowsKeys.Printed = null;
        Assert.Equal("Ctrl+=", WindowsKeys.Text("⌘="));
        Assert.Equal("Ctrl+[", WindowsKeys.Text("⌘["));
        Assert.Equal("Ctrl+/", Ctrl("Slash").Label);
        Assert.Equal(Ctrl("Plus"), WindowsKeys.ParseChord("Ctrl++"));
        Assert.Equal(Ctrl("Quote"), WindowsKeys.ParseChord("Ctrl+'"));
        // An empty answer is no answer.
        WindowsKeys.Printed = _ => "";
        Assert.Equal("Ctrl+=", WindowsKeys.Text("⌘="));
        Assert.Equal("Ctrl+/", Ctrl("Slash").Label);
    }

    [Fact]
    public void WhatIsWrittenIsReadBack()
    {
        foreach (var keys in new[] { "⌘=", "⌘-", "⌘,", "⌘.", "⌘/", "⌘\\", "⌘;", "⌘'", "⌘[", "⌘]", "⌘`", "⌘K" })
        {
            var chord = WindowsKeys.Chord(keys)!.Value;
            Assert.Equal(chord, WindowsKeys.ParseChord(WindowsKeys.Text(chord)));
        }
        Assert.Equal(Ctrl("Backquote"), WindowsKeys.ParseChord("ctrl+ñ"));
        // A sign no key prints is still the US one, as in the catalog.
        Assert.Equal(Ctrl("Slash"), WindowsKeys.ParseChord("Ctrl+/"));
    }

    [Fact]
    public void ThePaletteFindsTheKeyThePersonSees()
    {
        CatalogCommand[] commands =
        [
            CatalogCommand.Make("view.zoom_in", "Acercar", "Vista", keys: "⌘="), CatalogCommand.Make("view.grow", "Agrandar", "Vista", keys: "⌘+"),
            CatalogCommand.Make("nav.back", "Atrás", "Ir", keys: "⌘["), CatalogCommand.Make("edit.quote", "Citar", "Edición", keys: "⌘'"),
        ];
        string[] Found(string query) => [.. CommandSearch.Matching(commands, query).Select(command => command.Id)];
        Assert.Equal(["view.zoom_in", "view.grow"], Found("ctrl++"));
        Assert.Equal(["nav.back"], Found("Ctrl+'"));
    }

    [Fact]
    public void TheCatalogsKeyDoesNotDependOnTheKeyboard()
    {
        foreach (var keys in new[] { "=", "+", "[", "`", ",", "e", "1", "←", "Espacio", "⌫", "F5", "ñ" })
        {
            var key = ShortcutKey.FromText(keys)!.Value;
            Assert.Equal(key, WindowsKeys.CatalogKey(WindowsKeys.KeyName(key)!));
        }
        Assert.Null(WindowsKeys.CatalogKey("Nada"));
    }
}
