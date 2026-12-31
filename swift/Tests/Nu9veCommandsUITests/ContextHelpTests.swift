#if os(macOS)
import Nu9veCommands
@testable import Nu9veCommandsUI
import Testing

private let save = ContextHelpEntry("Guardar", detail: "Escribe el archivo", keys: "⌘S", id: "file.save")
private let play = ContextHelpEntry("Reproducir", keys: "Espacio")
private let grid = ContextHelpEntry("Cuadrícula")

/// Waits for something that happens on its own, up to two seconds.
@MainActor private func eventually(_ done: () -> Bool) async -> Bool {
    for _ in 0..<200 where !done() { try? await Task.sleep(for: .milliseconds(10)) }
    return done()
}

@MainActor
@Suite("Context help", .serialized)
struct ContextHelpTests {
    @Test func thePointerWinsOverTheFocusAndTheFocusOverTheArea() async {
        let help = ContextHelp(linger: .milliseconds(10))
        help.area(grid)
        #expect(help.current == grid)
        help.focus("play", play)
        help.enter("save", save)
        #expect(help.current == save)
        help.leave("save")
        #expect(help.current == save)
        #expect(await eventually { help.current == play })
        help.blur("play")
        #expect(help.current == grid)
        help.area(nil)
        #expect(help.current == nil)
    }

    @Test func overTheLineItStaysAsLongAsItTakes() async throws {
        let help = ContextHelp(linger: .milliseconds(20))
        help.enter("save", save)
        help.leave("save")
        help.hold(true)
        try await Task.sleep(for: .milliseconds(80))
        #expect(help.current == save)
        help.hold(false)
        #expect(await eventually { help.current == nil })
    }

    @Test func fromOneControlToAnotherInAnyOrder() async throws {
        let help = ContextHelp(linger: .milliseconds(10))
        // Two controls of one command: the first says that it was left after the second was entered.
        help.enter("a", save)
        help.enter("b", save)
        help.leave("a")
        try await Task.sleep(for: .milliseconds(60))
        #expect(help.current == save)
        // From the line straight to a control.
        help.leave("b")
        help.hold(true)
        help.enter("c", play)
        help.hold(false)
        try await Task.sleep(for: .milliseconds(60))
        #expect(help.current == play)
    }

    @Test func aControlThatGoesTakesItsHelp() {
        let help = ContextHelp()
        help.enter("play", play)
        help.update("play", ContextHelpEntry("Pausar", keys: "Espacio"))
        #expect(help.current?.title == "Pausar")
        help.remove("other")
        #expect(help.current != nil)
        help.remove("play")
        #expect(help.current == nil)
    }

    @Test func aShortcutThatDoesNotApplySaysItForAMoment() async {
        let help = ContextHelp(noticeTime: .milliseconds(20))
        help.unavailable("Dividir", reason: "No hay nada elegido")
        #expect(help.notice == ContextHelp.Notice(title: "Dividir", reason: "No hay nada elegido"))
        #expect(await eventually { help.notice == nil })
    }

    @Test func theTooltipSaysWhatItDoesAndItsKeys() {
        #expect(save.tooltip == "Escribe el archivo · ⌘S" && play.tooltip == "Reproducir · Espacio" && grid.tooltip == "Cuadrícula")
        let command = Command(id: "a.b", title: "Algo", group: "Uno", kind: .trigger, level: .show, keys: "⌘K")
        #expect(ContextHelpEntry(command, detail: "Algo") == ContextHelpEntry("Algo", keys: "⌘K", id: "a.b"))
        #expect(ContextHelpEntry(command, keys: "⌘J").keys == "⌘J")
    }
}
#endif
