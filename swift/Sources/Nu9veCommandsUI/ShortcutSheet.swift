import Foundation
import Nu9veCommands

// nu9ve-interaction-v1 §5: what the shortcuts panel shows, without views. The app gives its commands with the keys in
// use and says which ones answer now; the search is `CommandSearch`.

/// A command as the panel shows it: the catalog's, with the keys the person has now.
public struct ShortcutEntry: Identifiable, Hashable, Sendable {
    /// What the command's own keys do while a modifier is held, when it has a name of its own («⇧ Sin avanzar»).
    public struct Layer: Hashable, Sendable {
        public var modifiers: KeyModifiers
        public var title: String

        public init(_ modifiers: KeyModifiers, _ title: String) {
            self.modifiers = modifiers
            self.title = title
        }
    }

    public var command: Command
    /// The keys in use, as they are read (`⌘1`, `G`); a gesture's are its text. Empty: no keys.
    public var keys: [String]
    /// What it does, in a line, when the title does not say it.
    public var help: String?
    /// Whether it answers now in the window the panel speaks of; the app decides it, from its own scopes.
    public var isHere: Bool
    public var layers: [Layer]

    public var id: String { command.id }

    /// - Parameter keys: the ones in use; nil takes the catalog's.
    public init(_ command: Command, keys: [String]? = nil, help: String? = nil, isHere: Bool = true, layers: [Layer] = []) {
        self.command = command
        self.keys = keys ?? command.keys.map { [$0] } ?? []
        self.help = help == command.title ? nil : help
        self.isHere = isHere
        self.layers = layers
    }

    /// Every shortcut that runs it: its keys, and with each named layer the keys that have no modifier. The map puts it
    /// on exactly these.
    public var shortcuts: [KeyShortcut] {
        let own = keys.compactMap { KeyShortcut($0) }
        let plain = own.filter(\.modifiers.isEmpty)
        let held = layers.flatMap { layer in plain.compactMap { KeyShortcut($0.key, modifiers: layer.modifiers) } }
        return own + held.filter { !own.contains($0) }
    }

    /// The best rank over its keys, or nil when the search does not find it.
    func rank(_ search: CommandSearch) -> CommandSearch.Rank? {
        let texts = keys + shortcuts.map(\.text).filter { !keys.contains($0) }
        let also = [help ?? ""] + layers.map(\.title)
        return (texts.isEmpty ? [nil] : texts.map(Optional.some)).compactMap { keys in
            var command = command
            command.keys = keys
            return search.rank(command, also: also)
        }.min()
    }
}

/// The commands of the panel, in catalog order.
public struct ShortcutSheet: Hashable, Sendable {
    /// A key of the map in one layer, and what is on it: nothing when it is free, and more than one command only when
    /// they answer in different places.
    public struct KeyUse: Hashable, Sendable, Identifiable {
        public var shortcut: KeyShortcut
        public var entries: [ShortcutEntry]
        public var id: KeyShortcut { shortcut }
        public var isFree: Bool { entries.isEmpty }
    }

    public var entries: [ShortcutEntry]
    /// Also lists the commands without keys, with «Sin tecla».
    public var showsUnassigned: Bool

    public init(_ entries: [ShortcutEntry], showsUnassigned: Bool = false) {
        self.entries = entries
        self.showsUnassigned = showsUnassigned
    }

    /// A catalog whose keys nobody changes and that answers whole in every window.
    public init(_ catalog: CommandCatalog, showsUnassigned: Bool = false) {
        self.init(catalog.commands.map { ShortcutEntry($0) }, showsUnassigned: showsUnassigned)
    }

    /// Whether «sólo esta ventana» would leave something out.
    public var hasElsewhere: Bool { entries.contains { !$0.isHere } }

    private func listed(onlyHere: Bool) -> [ShortcutEntry] {
        entries.filter { (!onlyHere || $0.isHere) && (showsUnassigned || !$0.keys.isEmpty) }
    }

    /// What the search finds, in catalog order: the panel keeps its groups while searching.
    public func matching(_ query: String, onlyHere: Bool = false) -> [ShortcutEntry] {
        let search = CommandSearch(Self.glyphs(query))
        return listed(onlyHere: onlyHere).filter { $0.rank(search) != nil }
    }

    /// «Por tarea»: the groups in the order the catalog first names them, without the ones left empty.
    public func groups(_ query: String = "", onlyHere: Bool = false) -> [(name: String, entries: [ShortcutEntry])] {
        var order: [String] = []
        var groups: [String: [ShortcutEntry]] = [:]
        for entry in matching(query, onlyHere: onlyHere) {
            if groups[entry.command.group] == nil { order.append(entry.command.group) }
            groups[entry.command.group, default: []].append(entry)
        }
        return order.map { ($0, groups[$0] ?? []) }
    }

    /// The layers with something on them, the base first and then by how many modifiers they hold.
    public var layers: [KeyModifiers] {
        let used = Set(entries.flatMap(\.shortcuts).map(\.modifiers)).union([[]])
        return used.sorted { a, b in
            let x = a.names.count, y = b.names.count
            return x == y ? a.rawValue < b.rawValue : x < y
        }
    }

    /// The keys the map always draws, as they sit on a keyboard.
    static let rows: [[KeyShortcut.Key]] = [
        "1234567890-=".map { .character($0) } + [.delete],
        [.tab] + "qwertyuiop[]".map { .character($0) },
        "asdfghjkl;'\\".map { .character($0) } + [.return],
        "zxcvbnm,./".map { .character($0) },
        [.escape, .space, .left, .right, .up, .down]
    ]

    /// «Por teclado»: every key with exactly these modifiers. A key with a command that the rows do not draw goes in one
    /// more row, so nothing taken goes unseen.
    public func map(_ layer: KeyModifiers, onlyHere: Bool = false) -> [[KeyUse]] {
        var taken: [KeyShortcut: [ShortcutEntry]] = [:]
        for entry in listed(onlyHere: onlyHere) {
            for shortcut in Set(entry.shortcuts) where shortcut.modifiers == layer { taken[shortcut, default: []].append(entry) }
        }
        let rows = Self.rows.map { row in
            row.compactMap { KeyShortcut($0, modifiers: layer) }.map { KeyUse(shortcut: $0, entries: taken[$0] ?? []) }
        }
        let drawn = Set(rows.joined().map(\.shortcut))
        let rest = taken.keys.filter { !drawn.contains($0) }.sorted { $0.text.localizedStandardCompare($1.text) == .orderedAscending }
        return rows + (rest.isEmpty ? [] : [rest.map { KeyUse(shortcut: $0, entries: taken[$0] ?? []) }])
    }

    private static let modifierWords: [(word: String, modifier: KeyModifiers)] = [
        ("command", .command), ("comando", .command), ("cmd", .command), ("option", .option), ("opcion", .option),
        ("opt", .option), ("alt", .option), ("control", .control), ("ctrl", .control), ("shift", .shift), ("mayus", .shift)
    ]

    /// A search that names its modifiers in words (`cmd r`, `Mayús+Cmd+Z`) as its glyphs, so it finds those keys; any
    /// other text as it came («control de volumen»).
    static func glyphs(_ query: String) -> String {
        var rest = CommandSearch.fold(query.trimmingCharacters(in: .whitespacesAndNewlines))[...]
        var modifiers: KeyModifiers = []
        while let found = modifierWords.first(where: { rest.hasPrefix($0.word) }) {
            var after = rest.dropFirst(found.word.count)
            guard let next = after.first, " +-".contains(next) else { break }
            after = after.drop(while: \.isWhitespace)
            // `cmd -` is ⌘ and the minus key, not a separator.
            if let sign = after.first, "+-".contains(sign), after.count > 1 { after = after.dropFirst().drop(while: \.isWhitespace) }
            modifiers.insert(found.modifier)
            rest = after
        }
        guard !modifiers.isEmpty, let key = KeyShortcut.Key(text: String(rest)),
              let shortcut = KeyShortcut(key, modifiers: modifiers) else { return query }
        return shortcut.text
    }
}
