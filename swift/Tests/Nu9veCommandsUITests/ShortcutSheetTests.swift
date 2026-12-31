import Foundation
import Nu9veCommands
@testable import Nu9veCommandsUI
import Testing

private func command(_ id: String, _ title: String, _ group: String, _ keys: String?, short: String? = nil,
                     kind: CommandKind = .trigger) -> Command {
    Command(id: id, title: title, group: group, kind: kind, level: .show, short: short, keys: keys)
}

let sampleSheet = ShortcutSheet([
    ShortcutEntry(command("file.export", "Exportar copia", "Archivo", "⇧⌘E", short: "Exportar"), help: "Escribe un archivo nuevo"),
    ShortcutEntry(command("rate.three", "Tres estrellas", "Calificar", "3", short: "3 ★"), isHere: false,
                  layers: [.init(.shift, "Sin avanzar")]),
    ShortcutEntry(command("view.grid", "Cuadrícula", "Vista", "G"), keys: ["⌘1", "G"]),
    ShortcutEntry(command("file.close", "Cerrar", "Archivo", "⌘W")),
    ShortcutEntry(command("view.zoom", "Ampliar", "Vista", "Pellizcar", kind: .gesture)),
    ShortcutEntry(command("view.help", "Ayuda", "Vista", "⌘?")),
    ShortcutEntry(command("pad.play", "Tocar un pad", "Vista", nil))
])

private func ids(_ query: String, onlyHere: Bool = false) -> [String] {
    sampleSheet.matching(query, onlyHere: onlyHere).map(\.id)
}

@Suite("Shortcut sheet")
struct ShortcutSheetTests {
    @Test func groupsKeepTheCatalogsOrderAlsoWhileSearching() {
        #expect(sampleSheet.groups().map(\.name) == ["Archivo", "Calificar", "Vista"])
        #expect(sampleSheet.groups()[0].entries.map(\.id) == ["file.export", "file.close"])
        #expect(sampleSheet.groups("ar").map(\.name).first == "Archivo")
        #expect(sampleSheet.groups("nada de esto").isEmpty)
    }

    @Test func withoutKeysItIsLeftOutUnlessAsked() {
        #expect(!ids("").contains("pad.play") && ids("pad").isEmpty)
        var all = sampleSheet
        all.showsUnassigned = true
        #expect(all.matching("pad").map(\.id) == ["pad.play"])
    }

    @Test func itFindsByAnyKeyInUseNameOrHelp() {
        #expect(ids("⌘1") == ["view.grid"])
        #expect(ids("cuadricula") == ["view.grid"])
        #expect(ids("escribe") == ["file.export"])
        #expect(ids("pellizcar") == ["view.zoom"])
        // Exactly those keys: ⌘E is not ⇧⌘E.
        #expect(ids("⌘E").isEmpty)
        // The keys a held layer gives, and its name.
        #expect(ids("⇧3") == ["rate.three"] && ids("sin avanzar") == ["rate.three"])
    }

    @Test func aRemappedKeyReplacesTheCatalogs() {
        let sheet = ShortcutSheet([ShortcutEntry(command("a.b", "Algo", "Uno", "⌘K"), keys: ["⌘J"])])
        #expect(sheet.matching("⌘K").isEmpty && sheet.matching("⌘J").count == 1)
        #expect(sheet.map(.command).joined().filter { !$0.isFree }.map(\.shortcut.text) == ["⌘J"])
    }

    @Test func onlyThisWindow() {
        #expect(sampleSheet.hasElsewhere && !ids("", onlyHere: true).contains("rate.three"))
        #expect(sampleSheet.map([], onlyHere: true).joined().first { $0.shortcut.text == "3" }?.isFree == true)
        #expect(!ShortcutSheet(CommandCatalog(commands: [command("a.b", "Algo", "Uno", "⌘K")])).hasElsewhere)
    }

    @Test func modifiersInWords() {
        #expect(ShortcutSheet.glyphs("cmd r") == "⌘R")
        #expect(ShortcutSheet.glyphs("Mayús+Cmd+Z") == "⇧⌘Z")
        #expect(ShortcutSheet.glyphs("opción - espacio") == "⌥Espacio")
        #expect(ShortcutSheet.glyphs("cmd -") == "⌘-" && ShortcutSheet.glyphs("cmd+-") == "⌘-")
        for text in ["control de volumen", "cmd", "cmd shift", "alternar", "Exportar", "⌘R", ""] {
            #expect(ShortcutSheet.glyphs(text) == text)
        }
        #expect(ids("shift cmd e") == ["file.export"])
    }

    @Test func theMapPutsEachCommandOnExactlyItsKeys() {
        func taken(_ layer: KeyModifiers) -> [String: [String]] {
            Dictionary(uniqueKeysWithValues: sampleSheet.map(layer).joined().filter { !$0.isFree }
                .map { ($0.shortcut.text, $0.entries.map(\.id)) })
        }
        #expect(taken([]) == ["3": ["rate.three"], "G": ["view.grid"]])
        #expect(taken(.shift) == ["⇧3": ["rate.three"]])
        // ⌘? is not on a row of the map, and still shows.
        #expect(taken(.command) == ["⌘1": ["view.grid"], "⌘W": ["file.close"], "⌘?": ["view.help"]])
        #expect(sampleSheet.map(.command).count == ShortcutSheet.rows.count + 1)
        #expect(sampleSheet.map(.option).count == ShortcutSheet.rows.count && taken(.option).isEmpty)
    }

    @Test func theRowsHaveEveryKeyOnce() {
        let keys = ShortcutSheet.rows.flatMap(\.self)
        #expect(Set(keys).count == keys.count)
        #expect(keys.allSatisfy { KeyShortcut($0)?.key == $0 })
    }

    @Test func layersTheBaseFirst() {
        #expect(sampleSheet.layers == [[], .shift, .command, [.shift, .command]])
        #expect(ShortcutSheet([]).layers == [[]])
    }

    @Test func columnsKeepTheOrderAndAreEven() {
        #expect(Nu9veShortcutsPanel.columnCount(0) == 1 && Nu9veShortcutsPanel.columnCount(660) == 1)
        #expect(Nu9veShortcutsPanel.columnCount(874) == 2 && Nu9veShortcutsPanel.columnCount(5000) == 3)
        #expect(Nu9veShortcutsPanel.columns([3, 4, 5], 1) == [0..<3])
        #expect(Nu9veShortcutsPanel.columns([10, 2, 3, 4], 2) == [0..<1, 1..<4])
        #expect(Nu9veShortcutsPanel.columns([1, 1, 20], 2) == [0..<2, 2..<3])
        #expect(Nu9veShortcutsPanel.columns([4], 3) == [0..<1] && Nu9veShortcutsPanel.columns([], 2) == [0..<0])
        for count in 1...3 {
            let columns = Nu9veShortcutsPanel.columns([7, 13, 19, 14, 4, 11, 4, 11], count)
            #expect(columns.count <= count && Array(columns.joined()) == Array(0..<8))
        }
    }

    @Test func theKeysGrowWithTheRoom() {
        #expect(Nu9veShortcutsPanel.keySize(CGSize(width: 300, height: 100), rows: 5) == CGSize(width: 42, height: 36))
        #expect(Nu9veShortcutsPanel.keySize(CGSize(width: 3000, height: 3000), rows: 5) == CGSize(width: 66, height: 50))
        let size = Nu9veShortcutsPanel.keySize(CGSize(width: 874, height: 300), rows: 6)
        // The widest row still fits.
        #expect(size.width > 60 && size.width * 13 + 12 * 4 + 20 + 4 <= 874 && size.height >= Nu9veShortcutsPanel.twoLines)
    }
}
