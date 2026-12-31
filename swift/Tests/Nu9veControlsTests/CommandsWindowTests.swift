#if os(macOS)
import AppKit
import Nu9veCommands
@testable import Nu9veCommandsUI
@testable import Nu9veControls
import Nu9vePeriod
import Nu9veTheme
import SwiftUI
import Testing

// The shortcuts panel and the help line in real windows. They are here, inside the suite of the keyboard after a slider,
// because with no window in front SwiftUI takes the focus from the other windows of the process: whatever uses the focus
// goes one at a time, and `.serialized` only orders what is in one suite.

/// Windows whose fields took the focus, kept until the process ends: macOS looks for a password to fill in such a field,
/// and does it later. A window already gone by then brings the whole run down.
@MainActor enum KeptWindows {
    private static var all: [NSWindow] = []
    static func keep(_ window: NSWindow) { all.append(window) }
}

private let save = ContextHelpEntry("Guardar", detail: "Escribe el archivo", keys: "⌘S", id: "file.save")

private func entry(_ id: String, _ title: String, _ group: String, _ keys: String, short: String? = nil, help: String? = nil,
                   isHere: Bool = true, layers: [ShortcutEntry.Layer] = []) -> ShortcutEntry {
    ShortcutEntry(Command(id: id, title: title, group: group, kind: .trigger, level: .show, short: short, keys: keys),
                  help: help, isHere: isHere, layers: layers)
}

private let sheet = ShortcutSheet([
    entry("file.export", "Exportar copia", "Archivo", "⇧⌘E", short: "Exportar", help: "Escribe un archivo nuevo"),
    entry("file.close", "Cerrar", "Archivo", "⌘W"),
    entry("rate.three", "Tres estrellas", "Calificar", "3", short: "3 ★", isHere: false, layers: [.init(.shift, "Sin avanzar")]),
    entry("view.grid", "Cuadrícula", "Vista", "G"),
    entry("view.zoom", "Ampliar", "Vista", "Pellizcar"),
    entry("view.help", "Ayuda", "Vista", "⌘?")
])

@MainActor private func eventually(_ done: () -> Bool) async -> Bool {
    for _ in 0..<200 where !done() { try? await Task.sleep(for: .milliseconds(10)) }
    return done()
}

@MainActor private func retire(_ window: NSWindow) {
    KeptWindows.keep(window)
    window.makeFirstResponder(nil)
    window.contentView = nil
    window.close()
}

extension KeyboardReturnTests {
    @MainActor
    @Suite("Context help and the focus")
    struct ContextHelpFocus {
        /// A real field in a window: its focus reaches the store through `.contextHelp`.
        @Test func theFocusOfAControlArrives() async throws {
            let help = ContextHelp()
            let host = NSHostingView(rootView: TextField("", text: .constant("")).contextHelp(save).environment(\.contextHelp, help))
            let window = NSWindow(contentRect: NSRect(x: -4000, y: -4000, width: 200, height: 40), styleMask: [.borderless],
                                  backing: .buffered, defer: false)
            window.isReleasedWhenClosed = false
            defer { retire(window) }
            window.contentView = host
            window.makeFirstResponder(nil)
            host.layoutSubtreeIfNeeded()
            func field(in view: NSView) -> NSTextField? { view as? NSTextField ?? view.subviews.lazy.compactMap { field(in: $0) }.first }
            let found: NSTextField = try #require(field(in: host))
            // SwiftUI may still be laying out the view, and take the focus away once: it is asked for again.
            #expect(await eventually {
                if help.current != save, found.currentEditor() == nil { window.makeFirstResponder(found) }
                return help.current == save
            })
            window.makeFirstResponder(nil)
            #expect(await eventually { help.current == nil })
        }
    }

    @MainActor
    @Suite("Panel and help line, drawn")
    struct PanelDrawing {
        static let folder = ProcessInfo.processInfo.environment["NU9VE_CONTROL_SHOTS"]

        /// In a window, as the scroll view and the field need one.
        private func draw(_ view: some View, _ name: String, size: NSSize) throws {
            let host = NSHostingView(rootView: view.frame(width: size.width, height: size.height))
            let window = NSWindow(contentRect: NSRect(origin: NSPoint(x: -4000, y: -4000), size: size), styleMask: [.borderless],
                                  backing: .buffered, defer: false)
            window.isReleasedWhenClosed = false
            defer { retire(window) }
            window.contentView = host
            host.layoutSubtreeIfNeeded()
            #expect(host.fittingSize == size, "\(name)")
            guard let folder = Self.folder else { return }
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05))
            let image = try #require(host.bitmapImageRepForCachingDisplay(in: host.bounds))
            host.cacheDisplay(in: host.bounds, to: image)
            try image.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: folder).appendingPathComponent("\(name).png"))
        }

        private func footer(_ help: ContextHelp, dimmed: Bool = false) -> some View {
            HStack(spacing: 8) {
                Nu9veHelpLine(help, idle: Text("Apunta a un control para leer qué hace."))
                Nu9veShortcutsButton(help, keys: { $0.keys.map { ContextHelpKeys($0, dimmed: dimmed) } }) {}
            }
        }

        /// `NU9VE_CONTROL_SHOTS=<folder>` saves the panel and the line in every skin, light and dark.
        @Test(arguments: ThemeSkin.allCases, [false, true])
        func inEverySkin(_ skin: ThemeSkin, _ system: Bool) throws {
            let dark = skin.forcedDark ?? system // a skin that fixes its mode sets the window's too
            let colors = SkinControlColors(skin: skin, roles: ThemeRoles(skin: skin, dark: dark, base: ThemeColor(0.2, 0.4, 0.9)))
            let idle = ContextHelp(), pointed = ContextHelp(), refused = ContextHelp()
            pointed.enter("save", save)
            refused.unavailable("Dividir", reason: "No hay nada elegido")
            let view = VStack(alignment: .leading, spacing: 10) {
                Nu9veShortcutsPanel(sheet).frame(height: 300)
                Divider()
                Nu9veShortcutsPanel(sheet, mode: .keyboard, query: "cuadr").frame(height: 330)
                Divider()
                footer(idle)
                footer(pointed)
                footer(pointed, dimmed: true)
                footer(refused)
            }
            .padding(14).background(colors.canvas).environment(\.skinControls, colors)
            .environment(\.colorScheme, dark ? .dark : .light)
            try draw(view, "commands-\(skin.rawValue)-\(system ? "dark" : "light")", size: NSSize(width: 660, height: 860))
        }
    }
}
#endif
