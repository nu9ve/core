#if os(macOS)
import AppKit
import Nu9veCommands
import Nu9vePeriod
import SwiftUI

// nu9ve-interaction-v1 §4: one store for what the pointer or the focus is on. A control writes in it and never reads
// it; only the line and its button watch it, so going over the controls does not evaluate the window again.

/// What the help says of a control.
public struct ContextHelpEntry: Equatable, Sendable {
    /// The command it runs, for the keys of the held layer; nil for a control without one.
    public var id: String?
    public var title: String
    /// What it does, when the title does not say it.
    public var detail: String?
    /// Its keys in the base layer, as they are read.
    public var keys: String?

    public init(_ title: String, detail: String? = nil, keys: String? = nil, id: String? = nil) {
        self.id = id
        self.title = title
        self.detail = detail == title ? nil : detail
        self.keys = keys
    }

    /// A command of the catalog. `keys`: the ones in use, when the person may have changed them.
    public init(_ command: Command, detail: String? = nil, keys: String? = nil) {
        self.init(command.title, detail: detail, keys: keys ?? command.keys, id: command.id)
    }

    /// The control's `help`, which VoiceOver reads as its hint: what it does and its keys.
    public var tooltip: String { [detail ?? title, keys].compactMap(\.self).joined(separator: " · ") }
}

/// The keys of a control in the layer being held. Which ones light up is the app's to decide.
public struct ContextHelpKeys: Equatable, Sendable {
    public var text: String
    /// It does nothing in this layer.
    public var dimmed: Bool
    /// What it does in this layer, when it has a name of its own («Sin avanzar»).
    public var note: String?

    public init(_ text: String, dimmed: Bool = false, note: String? = nil) {
        self.text = text
        self.dimmed = dimmed
        self.note = note
    }
}

/// The control under the pointer, or else the one with the focus, or else the area that has the keys. One per window,
/// given with `.environment(\.contextHelp, store)`.
///
/// After the pointer leaves, the control stays a moment so the pointer can get to the line and read it; over the line
/// it stays as long as it takes. A control that goes away takes its help with it.
///
/// Views report with `.contextHelp(_:)`. An AppKit view calls `enter` and `leave`, and `area` when it takes the keys.
@MainActor @Observable
public final class ContextHelp {
    /// A shortcut that does not apply now (§7).
    public struct Notice: Equatable, Sendable {
        public var title: String
        public var reason: String?
    }

    public private(set) var current: ContextHelpEntry?
    public private(set) var notice: Notice?

    private struct Source {
        var id: AnyHashable
        var entry: ContextHelpEntry
        var left = false
    }

    @ObservationIgnored private var pointed: Source?
    @ObservationIgnored private var focused: Source?
    @ObservationIgnored private var area: ContextHelpEntry?
    @ObservationIgnored private var held = false
    @ObservationIgnored private var clearing: Task<Void, Never>?
    @ObservationIgnored private var expiring: Task<Void, Never>?
    @ObservationIgnored private let linger: Duration
    @ObservationIgnored private let noticeTime: Duration

    public init(linger: Duration = .milliseconds(1500), noticeTime: Duration = .milliseconds(2500)) {
        self.linger = linger
        self.noticeTime = noticeTime
    }

    /// The pointer entered a control. `id` is the control's, not the command's: two of them may run the same one.
    public func enter(_ id: AnyHashable, _ entry: ContextHelpEntry) {
        clearing?.cancel()
        pointed = Source(id: id, entry: entry)
        refresh()
    }

    /// The pointer left it.
    public func leave(_ id: AnyHashable) {
        guard pointed?.id == id else { return }
        pointed?.left = true
        clearLater()
    }

    /// The control took the focus.
    public func focus(_ id: AnyHashable, _ entry: ContextHelpEntry) {
        focused = Source(id: id, entry: entry)
        refresh()
    }

    /// The control lost it.
    public func blur(_ id: AnyHashable) {
        guard focused?.id == id else { return }
        focused = nil
        refresh()
    }

    /// The control says something else now («Reproducir», «Pausar»).
    public func update(_ id: AnyHashable, _ entry: ContextHelpEntry) {
        if pointed?.id == id { pointed?.entry = entry }
        if focused?.id == id { focused?.entry = entry }
        refresh()
    }

    /// The control is gone; it never says that the pointer left.
    public func remove(_ id: AnyHashable) {
        if pointed?.id == id { pointed = nil }
        if focused?.id == id { focused = nil }
        refresh()
    }

    /// The area that has the keys while no control has the focus: a grid, a canvas, the search. Nil: none.
    public func area(_ entry: ContextHelpEntry?) {
        area = entry
        refresh()
    }

    /// The pointer is over the help itself.
    public func hold(_ inside: Bool) {
        held = inside
        if inside { clearing?.cancel() } else if pointed?.left == true { clearLater() }
    }

    /// §7: a shortcut that does nothing now says so in the line, for a moment, and to VoiceOver. `reason` is the app's.
    public func unavailable(_ title: String, reason: String? = nil) {
        expiring?.cancel()
        notice = Notice(title: title, reason: reason)
        let spoken = [String(localized: "\(title) no está disponible"), reason].compactMap(\.self).joined(separator: ". ")
        NSAccessibility.post(element: NSApplication.shared, notification: .announcementRequested, userInfo: [
            .announcement: spoken, .priority: NSAccessibilityPriorityLevel.medium.rawValue
        ])
        expiring = Task { [weak self, noticeTime] in
            try? await Task.sleep(for: noticeTime)
            if !Task.isCancelled { self?.notice = nil }
        }
    }

    private func clearLater() {
        clearing?.cancel()
        guard !held else { return }
        clearing = Task { [weak self, linger] in
            try? await Task.sleep(for: linger)
            guard !Task.isCancelled, let self else { return }
            pointed = nil
            refresh()
        }
    }

    private func refresh() {
        let next = pointed?.entry ?? focused?.entry ?? area
        if current != next { current = next }
    }
}

extension EnvironmentValues {
    /// The window's help. Without one, `.contextHelp(_:)` still gives the control its `help`.
    @Entry public var contextHelp: ContextHelp?
}

extension View {
    /// A control's help: its tooltip and VoiceOver hint with the keys, and the help line while the pointer or the focus
    /// is on it.
    public func contextHelp(_ entry: ContextHelpEntry) -> some View { modifier(ReportsHelp(entry: entry)) }

    /// The same for a command of the catalog.
    public func contextHelp(_ command: Command, detail: String? = nil, keys: String? = nil) -> some View {
        contextHelp(ContextHelpEntry(command, detail: detail, keys: keys))
    }
}

private struct ReportsHelp: ViewModifier {
    let entry: ContextHelpEntry
    @Environment(\.contextHelp) private var store
    @State private var id = UUID()
    @FocusState private var focused: Bool

    func body(content: Content) -> some View {
        content
            .help(Text(verbatim: entry.tooltip))
            .onHover { inside in inside ? store?.enter(id, entry) : store?.leave(id) }
            .focused($focused)
            .onChange(of: focused) { _, now in now ? store?.focus(id, entry) : store?.blur(id) }
            .onChange(of: entry) { _, now in store?.update(id, now) }
            .onDisappear { store?.remove(id) }
    }
}

/// The help line of a window's footer (§4): the control's name, what it does and the name of the held layer, or that a
/// shortcut is not available. Its keys go in `Nu9veShortcutsButton`, beside it.
///
/// ```swift
/// HStack {
///     Nu9veHelpLine(help, idle: Text("Apunta a un control para leer qué hace."))
///     Nu9veShortcutsButton(help) { showShortcuts() }
/// }
/// ```
public struct Nu9veHelpLine: View {
    let store: ContextHelp
    let idle: Text?
    let fills: Bool
    let truncation: Text.TruncationMode
    let keys: ((ContextHelpEntry) -> ContextHelpKeys?)?
    @Environment(\.skinControls) private var colors

    /// - Parameters:
    ///   - idle: what it says with nothing pointed: a hint, or the window's status.
    ///   - fills: takes the room that is left, so what follows it stays at the edge. False takes only what it says, for a
    ///     line beside a status of its own.
    ///   - truncation: where a text that does not fit is cut.
    ///   - keys: the keys in the held layer. It runs in the line's body, so it follows what it observes; nil takes the
    ///     entry's.
    public init(_ store: ContextHelp, idle: Text? = nil, fills: Bool = true, truncation: Text.TruncationMode = .tail,
                keys: ((ContextHelpEntry) -> ContextHelpKeys?)? = nil) {
        self.store = store
        self.idle = idle
        self.fills = fills
        self.truncation = truncation
        self.keys = keys
    }

    public var body: some View {
        let c = colors
        let found = store.current.flatMap { store.keys(of: $0, keys) }
        HStack(spacing: 6) {
            if let notice = store.notice {
                Image(systemName: "nosign").foregroundStyle(c.warning).accessibilityHidden(true)
                Text("\(notice.title) no está disponible").fontWeight(.medium).foregroundStyle(c.ink).layoutPriority(1)
                if let reason = notice.reason { Text(verbatim: reason).foregroundStyle(c.muted) }
            } else if let entry = store.current {
                Text(verbatim: entry.title).fontWeight(.medium).foregroundStyle(c.ink).layoutPriority(1)
                if let note = found?.note { Text(verbatim: note).foregroundStyle(c.accentText).layoutPriority(1) }
                if let detail = entry.detail { Text(verbatim: detail).foregroundStyle(c.muted) }
            } else {
                idle?.foregroundStyle(c.muted)
            }
        }
        .font(.caption).lineLimit(1).truncationMode(truncation)
        .frame(maxWidth: fills ? .infinity : nil, alignment: .leading)
        .contentShape(Rectangle())
        .onHover { store.hold($0) }
        .accessibilityElement(children: .combine)
    }
}

/// The footer's keyboard button (§5): the keycap of the control pointed at, or «Atajos»; a click opens the panel.
public struct Nu9veShortcutsButton: View {
    let store: ContextHelp
    let compact: Bool
    let panelKeys: String?
    let keys: ((ContextHelpEntry) -> ContextHelpKeys?)?
    let open: () -> Void
    @Environment(\.skinControls) private var colors

    /// - Parameters:
    ///   - compact: only the icon when nothing is pointed, for a narrow window.
    ///   - panelKeys: the keys that open the panel, for its `help`.
    ///   - keys: as in `Nu9veHelpLine`.
    public init(_ store: ContextHelp, compact: Bool = false, panelKeys: String? = "⌘/",
                keys: ((ContextHelpEntry) -> ContextHelpKeys?)? = nil, open: @escaping () -> Void) {
        self.store = store
        self.compact = compact
        self.panelKeys = panelKeys
        self.keys = keys
        self.open = open
    }

    public var body: some View {
        let found = store.current.flatMap { store.keys(of: $0, keys) }
        Button(action: open) {
            HStack(spacing: 4) {
                if let found {
                    Nu9veKeycap(found.text, dimmed: found.dimmed, size: .row)
                } else {
                    Image(systemName: "keyboard")
                    if !compact { Text("Atajos") }
                }
            }
            .font(.caption).foregroundStyle(colors.muted).lineLimit(1)
            .padding(.horizontal, 5)
            // The same room with a keycap or without: the line beside it does not move.
            .frame(minWidth: compact ? 26 : 62, minHeight: 22)
        }
        .buttonStyle(FooterButtonStyle())
        .fixedSize()
        .onHover { store.hold($0) }
        .help(panelKeys.map { Text("Atajos de teclado · \($0)") } ?? Text("Atajos de teclado"))
        .accessibilityLabel(Text("Atajos de teclado"))
    }
}

/// A button without a border: its background shows under the pointer, and more while pressed.
private struct FooterButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View { Face(configuration: configuration) }

    private struct Face: View {
        let configuration: ButtonStyleConfiguration
        @State private var hovering = false
        @Environment(\.skinControls) private var colors
        @Environment(\.isEnabled) private var enabled

        var body: some View {
            let strength = !enabled ? 0 : configuration.isPressed ? 0.16 : hovering ? 0.08 : 0
            configuration.label
                .contentShape(Rectangle())
                .background(colors.ink.opacity(strength), in: colors.control)
                .opacity(enabled ? 1 : 0.4)
                .onHover { hovering = $0 }
        }
    }
}

extension ContextHelp {
    fileprivate func keys(of entry: ContextHelpEntry, _ resolve: ((ContextHelpEntry) -> ContextHelpKeys?)?) -> ContextHelpKeys? {
        if let resolve { return resolve(entry) }
        return entry.keys.map { ContextHelpKeys($0) }
    }
}
#endif
