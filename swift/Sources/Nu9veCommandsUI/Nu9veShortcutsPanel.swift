#if os(macOS)
import Nu9veCommands
import Nu9veControls
import Nu9vePeriod
import Nu9veTheme
import NuMacShell
import SwiftUI

/// The shortcuts panel (nu9ve-interaction-v1 §5), drawn by the skin: by task, the catalog's groups, and by keyboard, a
/// map of the taken and the free keys in each layer. The window, its title and its background are the app's. With room,
/// the groups go in columns, read down each one, and the keys of the map grow.
///
/// The search has the focus when it opens and finds by name or by keys (`⌘E`, `cmd e`). ↑ and ↓ go through the list
/// from the search; Esc clears it, and then closes. While a modifier is held the map shows its layer.
///
/// ```swift
/// Nu9veShortcutsPanel(ShortcutSheet(catalog)) { window.close() }
/// ```
public struct Nu9veShortcutsPanel: View {
    public enum Mode: Sendable, Hashable { case task, keyboard }

    let sheet: ShortcutSheet
    let here: LocalizedStringKey
    let shared: ModifierLayer?
    let focusesSearch: Bool
    let close: (() -> Void)?
    @State private var mode: Mode
    @State private var query: String
    @State private var onlyHere = false
    @State private var picked: KeyModifiers = []
    @State private var current: String?
    @State private var hovered: KeyShortcut?
    @State private var chosen: KeyShortcut?
    @State private var own = ModifierLayer()
    @State private var width: CGFloat = 0
    @FocusState private var searching: Bool
    @Environment(\.skinControls) private var colors

    /// - Parameters:
    ///   - here: the name of the filter, shown when some command does not answer in this window.
    ///   - layer: the app's `ModifierLayer`; without one the panel listens by itself while it is open.
    ///   - mode: the view it opens with.
    ///   - query: the search it opens with.
    ///   - focusesSearch: false inside a page, such as Help, where the keyboard is still the page's.
    ///   - close: Esc with nothing to clear. Nil leaves the key to the window.
    public init(_ sheet: ShortcutSheet, here: LocalizedStringKey = "Sólo esta ventana", layer: ModifierLayer? = nil,
                mode: Mode = .task, query: String = "", focusesSearch: Bool = true,
                close: (() -> Void)? = nil) {
        self.sheet = sheet
        self.here = here
        shared = layer
        self.focusesSearch = focusesSearch
        self.close = close
        _mode = State(initialValue: mode)
        _query = State(initialValue: query)
    }

    /// The map's layer: the one held, if the catalog uses it, or else the one picked.
    private var layer: KeyModifiers {
        let held = (shared ?? own).held
        return !held.isEmpty && sheet.layers.contains(held) ? held : picked
    }

    private var filtersHere: Bool { onlyHere && sheet.hasElsewhere }

    public var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 10) {
                Nu9veSegments("Vista", selection: $mode, options: [.init(.task, "Por tarea"), .init(.keyboard, "Por teclado")])
                    .fixedSize()
                TextField("Buscar por nombre o tecla", text: $query)
                    .textFieldStyle(Nu9veTextFieldStyle())
                    .focused($searching)
                    .onKeyPress(keys: [.upArrow, .downArrow], phases: [.down, .repeat]) { move($0.key == .downArrow ? 1 : -1) }
                    .frame(minWidth: 120, maxWidth: 260)
                Spacer(minLength: 0)
                if sheet.hasElsewhere { Toggle(here, isOn: $onlyHere).toggleStyle(.checkbox).fixedSize() }
            }
            switch mode {
            case .task: byTask
            case .keyboard: byKeyboard
            }
        }
        .foregroundStyle(colors.ink)
        .onKeyPress(.escape) {
            if !query.isEmpty { query = ""; return .handled }
            guard let close else { return .ignored }
            close()
            return .handled
        }
        .onChange(of: query) { current = nil }
        .onChange(of: onlyHere) { current = nil }
        .onAppear {
            if focusesSearch { searching = true }
            if shared == nil { own.start() }
        }
        .onDisappear { own.stop() }
    }

    // MARK: By task

    @ViewBuilder private var byTask: some View {
        let groups = sheet.groups(query, onlyHere: filtersHere)
        if groups.isEmpty {
            Nu9veEmptyState("Ningún atajo coincide.", systemImage: "magnifyingglass")
        } else {
            ScrollViewReader { scroll in
                ScrollView {
                    let columns = Self.columns(groups.map(\.entries.count), Self.columnCount(width))
                    HStack(alignment: .top, spacing: Self.columnGap) {
                        ForEach(columns, id: \.lowerBound) { column in
                            LazyVStack(alignment: .leading, spacing: 14) {
                                ForEach(groups[column], id: \.name) { group in
                                    VStack(alignment: .leading, spacing: 2) {
                                        Nu9veSectionHeader(verbatim: group.name)
                                        ForEach(group.entries) { row($0) }
                                    }
                                }
                            }
                            .frame(maxWidth: .infinity, alignment: .topLeading)
                        }
                    }
                }
                .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
                .onChange(of: current) { _, now in if let now { scroll.scrollTo(now) } }
            }
        }
    }

    nonisolated private static let columnGap: CGFloat = 24

    /// How many columns fit: a row needs its name and its keys side by side.
    nonisolated static func columnCount(_ width: CGFloat) -> Int { min(3, max(1, Int((width + columnGap) / (360 + columnGap)))) }

    /// Which groups go in each column, whole and in the catalog's order, so ↑ and ↓ go down one and then the next. The
    /// tallest column is as short as it can be. `sizes`: the commands of each group.
    nonisolated static func columns(_ sizes: [Int], _ count: Int) -> [Range<Int>] {
        guard count > 1, sizes.count > 1 else { return [0..<sizes.count] }
        // A header and the space before it take about two rows.
        let heights = sizes.map { $0 + 2 }
        func split(_ limit: Int) -> [Range<Int>] {
            var out: [Range<Int>] = [], start = 0, height = 0
            for (index, next) in heights.enumerated() {
                if index > start, height + next > limit {
                    out.append(start..<index)
                    start = index
                    height = 0
                }
                height += next
            }
            return out + [start..<heights.count]
        }
        var limit = heights.max() ?? 0
        while split(limit).count > count { limit += 1 }
        return split(limit)
    }

    private func row(_ entry: ShortcutEntry) -> some View {
        let c = colors
        return HStack(alignment: .firstTextBaseline, spacing: 8) {
            VStack(alignment: .leading, spacing: 1) {
                Text(verbatim: entry.command.title).fixedSize(horizontal: false, vertical: true)
                if let help = entry.help {
                    Text(verbatim: help).font(.caption).foregroundStyle(c.muted).fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 12)
            ForEach(entry.layers, id: \.self) { layer in
                Text(verbatim: "\(layer.modifiers.text) \(layer.title)").font(.caption).foregroundStyle(c.muted).lineLimit(1)
            }
            if entry.keys.isEmpty {
                Text("Sin tecla").font(.caption).foregroundStyle(c.muted)
            } else {
                ForEach(entry.keys, id: \.self) { Nu9veKeycap($0, size: .row) }
            }
        }
        .font(.callout)
        .padding(.horizontal, 6).padding(.vertical, 3)
        .background(entry.id == current ? c.accentSoft : .clear, in: c.control)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(entry.id == current ? .isSelected : [])
        .id(entry.id)
    }

    private func move(_ by: Int) -> KeyPress.Result {
        guard mode == .task else { return .ignored }
        let ids = sheet.groups(query, onlyHere: filtersHere).flatMap(\.entries).map(\.id)
        guard !ids.isEmpty else { return .ignored }
        let now = current.flatMap { ids.firstIndex(of: $0) }
        current = ids[now.map { min(ids.count - 1, max(0, $0 + by)) } ?? 0]
        return .handled
    }

    // MARK: By keyboard

    private var byKeyboard: some View {
        let layer = layer
        let rows = sheet.map(layer, onlyHere: filtersHere)
        let found = query.isEmpty ? nil : Set(sheet.matching(query, onlyHere: filtersHere).map(\.id))
        let free = rows.joined().filter(\.isFree).count
        return VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 10) {
                layerPicker(layer)
                Text("\(free) libres. Mantén un modificador para ver su capa.").font(.caption).foregroundStyle(colors.muted)
            }
            GeometryReader { room in
                let size = Self.keySize(room.size, rows: rows.count)
                ScrollView([.horizontal, .vertical]) {
                    VStack(alignment: .leading, spacing: Self.keyGap) {
                        ForEach(rows.indices, id: \.self) { index in
                            HStack(spacing: Self.keyGap) {
                                ForEach(rows[index]) { use in
                                    key(use, size, lit: found.map { found in use.entries.contains { found.contains($0.id) } } ?? true)
                                }
                            }
                            // Each row a bit further in, as on a keyboard; the last ones start at the edge.
                            .padding(.leading, index < 4 ? CGFloat(index) * Self.keyIndent : 0)
                        }
                    }
                    .padding(2)
                    // A map smaller than the room stays at its top; a two-way scroll would center it.
                    .frame(minWidth: room.size.width, minHeight: room.size.height, alignment: .topLeading)
                }
                .scrollBounceBehavior(.basedOnSize, axes: [.horizontal, .vertical])
            }
            detail(rows.joined().first { $0.shortcut == hovered } ?? rows.joined().first { $0.shortcut.key == chosen?.key })
        }
    }

    /// Not `ViewThatFits`: with the focus of both choices to follow, it made the map several times slower to open.
    @ViewBuilder private func layerPicker(_ layer: KeyModifiers) -> some View {
        let selection = Binding { layer } set: { picked = $0 }, layers = sheet.layers
        if layers.count <= 6 {
            Nu9veSegments("Capa", selection: selection, options: layers.map { .init($0, Self.name($0)) }).fixedSize()
        } else {
            Picker("Capa", selection: selection) { ForEach(layers, id: \.self) { Text(Self.name($0)).tag($0) } }.fixedSize()
        }
    }

    private static func name(_ layer: KeyModifiers) -> LocalizedStringKey {
        layer.isEmpty ? "Sin modificador" : LocalizedStringKey(layer.text)
    }

    nonisolated private static let keyGap: CGFloat = 4
    nonisolated private static let keyIndent: CGFloat = 10
    /// The height from which a key has its letter and a name in two lines.
    nonisolated static let twoLines: CGFloat = 44

    /// The keys fill the room, from the smallest a name reads in to the size of a real one.
    nonisolated static func keySize(_ room: CGSize, rows: Int) -> CGSize {
        // The widest row, the third: 13 keys and two indents.
        let across = (room.width - 4 - keyIndent * 2 - keyGap * 12) / 13
        let count = CGFloat(max(1, rows))
        let down = (room.height - 4 - keyGap * (count - 1)) / count
        return CGSize(width: min(66, max(42, across.rounded(.down))), height: min(50, max(36, down.rounded(.down))))
    }

    private func key(_ use: ShortcutSheet.KeyUse, _ size: CGSize, lit: Bool) -> some View {
        let c = colors, label = use.shortcut.key.text
        let shape = RoundedRectangle(cornerRadius: min(c.controlRadius, 5), style: .continuous)
        let titles = use.entries.map(\.command.title).joined(separator: ", ")
        let isChosen = chosen?.key == use.shortcut.key
        return Button { chosen = isChosen ? nil : use.shortcut } label: {
            VStack(spacing: 1) {
                Text(verbatim: label).font(.system(size: 12, weight: .semibold, design: c.skin == .terminal ? .monospaced : .rounded))
                    .foregroundStyle(use.isFree ? c.muted : c.ink).lineLimit(1)
                if let first = use.entries.first {
                    let name = name(first, use.shortcut)
                    // A single word never breaks: it shrinks a little instead.
                    Text(verbatim: name).font(.system(size: 9)).foregroundStyle(c.ink)
                        .lineLimit(size.height >= Self.twoLines && name.contains(" ") ? 2 : 1)
                        .minimumScaleFactor(0.8).multilineTextAlignment(.center)
                }
            }
            .padding(.horizontal, 2)
            .frame(width: use.shortcut.key == .space ? size.width * 3 + Self.keyGap * 2 : size.width, height: size.height)
            .background(use.isFree ? .clear : c.accentSoft, in: shape)
            .overlay {
                if c.skin == .win9x, !use.isFree {
                    Win9xBevel(isRaised: !isChosen, palette: c.bevel)
                } else {
                    shape.strokeBorder(use.isFree ? c.line : c.skin == .classicMac ? c.ink : c.accentText, lineWidth: 1)
                }
            }
            .overlay { if isChosen { shape.strokeBorder(c.accentText, lineWidth: 2) } }
            .opacity(lit ? 1 : 0.35)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { inside in
            if inside { hovered = use.shortcut } else if hovered == use.shortcut { hovered = nil }
        }
        .accessibilityLabel(use.isFree ? Text("\(use.shortcut.text), libre") : Text(verbatim: "\(use.shortcut.text), \(titles)"))
        .accessibilityAddTraits(isChosen ? .isSelected : [])
    }

    /// What fits on the key: the layer's own name, or the command's.
    private func name(_ entry: ShortcutEntry, _ shortcut: KeyShortcut) -> String {
        let ownKeys = entry.keys.contains { KeyShortcut($0) == shortcut }
        let layer = ownKeys ? nil : entry.layers.first { $0.modifiers == shortcut.modifiers }
        return layer?.title ?? entry.command.short ?? entry.command.title
    }

    /// What the key pointed at or chosen does, always in the same room.
    private func detail(_ use: ShortcutSheet.KeyUse?) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            if let use, !use.isFree {
                ForEach(use.entries) { entry in
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Nu9veKeycap(use.shortcut.text, size: .row)
                        Text(verbatim: entry.command.title)
                        let layer = name(entry, use.shortcut)
                        if entry.layers.contains(where: { $0.title == layer }) { Text(verbatim: layer).foregroundStyle(colors.accentText) }
                        Text(verbatim: entry.command.group).font(.caption).foregroundStyle(colors.muted)
                    }
                    .accessibilityElement(children: .combine)
                }
            } else if let use {
                Text("\(use.shortcut.text) está libre.").foregroundStyle(colors.muted)
            } else {
                Text("Elige una tecla para ver qué hace.").foregroundStyle(colors.muted)
            }
        }
        .font(.callout).lineLimit(1)
        .frame(maxWidth: .infinity, minHeight: 44, alignment: .topLeading)
    }
}
#endif
