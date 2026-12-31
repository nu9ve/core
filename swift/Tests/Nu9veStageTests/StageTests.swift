import AppKit
import AVFoundation
import Darwin
import SwiftUI
import Testing
@testable import Nu9veStage

/// A temporary folder with small signed apps: a system tool as the executable, and a link inside, as frameworks have.
private final class Bench {
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Stage-\(UUID().uuidString)", isDirectory: true)
    var to: URL { folder.appendingPathComponent("Aplicaciones") }
    init() throws { try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true) }
    deinit { try? FileManager.default.removeItem(at: folder) }

    func app(_ place: String, version: String, name: String = "Muestra", id: String = "app.nu9ve.stage-test") throws -> URL {
        let files = FileManager.default, app = folder.appendingPathComponent(place + "/\(name).app")
        try files.createDirectory(at: app.appendingPathComponent("Contents/MacOS"), withIntermediateDirectories: true)
        try files.createDirectory(at: app.appendingPathComponent("Contents/Resources"), withIntermediateDirectories: true)
        try files.copyItem(atPath: "/usr/bin/true", toPath: app.path + "/Contents/MacOS/Muestra")
        try Data(repeating: 7, count: 200_000).write(to: app.appendingPathComponent("Contents/Resources/uno"))
        try files.createSymbolicLink(atPath: app.path + "/Contents/Resources/dos", withDestinationPath: "uno")
        let info: NSDictionary = ["CFBundleIdentifier": id, "CFBundleExecutable": "Muestra",
                                  "CFBundleShortVersionString": version, "CFBundlePackageType": "APPL"]
        #expect(info.write(to: app.appendingPathComponent("Contents/Info.plist"), atomically: true))
        try run("/usr/bin/codesign", "--force", "--sign", "-", app.path)
        return app
    }
    func install(_ source: URL, demo: Bool = false) -> SelfInstall { SelfInstall(app: "Muestra", source: source, folder: to, demo: demo) }
    func run(_ tool: String, _ arguments: String...) throws {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: tool)
        process.arguments = arguments
        process.standardError = FileHandle.nullDevice
        try process.run(); process.waitUntilExit()
        #expect(process.terminationStatus == 0, "\(tool) \(arguments.first ?? "")")
    }
}

private final class Last: @unchecked Sendable { var value = 0.0 }

/// One at a time: checking a signature blocks its thread until others work for it, and several at once leave none in the pool.
@Suite(.serialized) struct StageTests {
    @Test func installsReplacesAndTellsWhatIsThere() throws {
        let bench = try Bench(), files = FileManager.default
        let first = bench.install(try bench.app("a", version: "0.9.0"))
        #expect(first.found() == .nothing)
        setxattr(first.source.path + "/Contents/Resources/uno", "com.apple.quarantine", "0081;0;x;", 9, 0, 0)
        let last = Last()
        try first.run { last.value = $0 }
        #expect(last.value == 1)
        #expect(first.found() == .same("0.9.0"))
        #expect(try files.destinationOfSymbolicLink(atPath: first.target.path + "/Contents/Resources/dos") == "uno")
        #expect(getxattr(first.target.path + "/Contents/Resources/uno", "com.apple.quarantine", nil, 0, 0, 0) == -1)

        // By number, not by letters: 0.10 comes after 0.9.
        let second = bench.install(try bench.app("b", version: "0.10.0"))
        #expect(second.found() == .older("0.9.0"))
        try second.run { _ in }
        #expect(first.found() == .newer("0.10.0"))
        #expect(try files.contentsOfDirectory(atPath: bench.to.path) == ["Muestra.app"], "nothing left behind")
    }

    /// A download that was changed does not replace the good one.
    @Test func aBrokenSignatureLeavesThePreviousOne() throws {
        let bench = try Bench()
        try bench.install(try bench.app("a", version: "1.0")).run { _ in }
        let broken = bench.install(try bench.app("b", version: "2.0"))
        try Data("otra cosa".utf8).write(to: broken.source.appendingPathComponent("Contents/Resources/uno"))
        #expect(throws: SelfInstall.Failure(app: "Muestra", reason: .signature)) { try broken.run { _ in } }
        #expect(SelfInstall.version(of: broken.target) == "1.0")
        #expect(try FileManager.default.contentsOfDirectory(atPath: bench.to.path) == ["Muestra.app"])
    }

    /// Never a second one: it goes where the one there is.
    @Test func itGoesWhereItAlreadyIs() throws {
        let bench = try Bench(), files = FileManager.default
        let shared = bench.folder.appendingPathComponent("todos"), own = bench.folder.appendingPathComponent("mia")
        for place in [shared, own] { try files.createDirectory(at: place, withIntermediateDirectories: true) }
        func place() -> String { SelfInstall.applications(for: "Muestra", shared: shared, own: own).lastPathComponent }
        let app = try bench.app("a", version: "1.0")
        #expect(place() == "todos")
        try SelfInstall(app: "Muestra", source: app, folder: own, demo: false).run { _ in }
        #expect(place() == "mia")
        try SelfInstall(app: "Muestra", source: app, folder: shared, demo: false).run { _ in }
        #expect(place() == "todos")
        try files.setAttributes([.posixPermissions: 0o555], ofItemAtPath: shared.path)
        defer { try? files.setAttributes([.posixPermissions: 0o755], ofItemAtPath: shared.path) }
        #expect(place() == "mia", "an account that cannot write in Aplicaciones")
    }

    /// An app that changed its name takes the place of its previous self; one of somebody else with that name stays.
    @Test func aNewNameReplacesTheFormerOne() throws {
        let bench = try Bench(), files = FileManager.default
        _ = try bench.app("Aplicaciones", version: "1.0", name: "Antes")
        _ = try bench.app("Aplicaciones", version: "5.0", name: "Otra", id: "com.example.otra")
        let source = try bench.app("a", version: "2.0"), names = ["Antes", "Otra", "Nunca"]
        let install = SelfInstall(app: "Muestra", source: source, folder: bench.to, demo: false, formerly: names)
        #expect(install.found() == .older("1.0"))
        let shared = bench.folder.appendingPathComponent("todos")
        try files.createDirectory(at: shared, withIntermediateDirectories: true)
        func place(_ names: [String]) -> String {
            SelfInstall.applications(for: "Muestra", formerly: names, identifier: "app.nu9ve.stage-test", shared: shared, own: bench.to).lastPathComponent
        }
        #expect(place(names) == "Aplicaciones" && place(["Otra"]) == "todos")
        // One that fails leaves the previous one under its former name.
        try Data("otra cosa".utf8).write(to: source.appendingPathComponent("Contents/Resources/uno"))
        #expect(throws: SelfInstall.Failure(app: "Muestra", reason: .signature)) { try install.run { _ in } }
        #expect(try files.contentsOfDirectory(atPath: bench.to.path).sorted() == ["Antes.app", "Otra.app"])
        let good = SelfInstall(app: "Muestra", source: try bench.app("b", version: "2.0"), folder: bench.to, demo: false, formerly: names)
        try good.run { _ in }
        #expect(try files.contentsOfDirectory(atPath: bench.to.path).sorted() == ["Muestra.app", "Otra.app"])
        #expect(good.found() == .same("2.0"))
    }

    /// The name a person reads and the one on the disk may differ: the copy goes where it was, and only one stays.
    @Test func aNameWithAccentsKeepsItsFile() throws {
        let bench = try Bench(), source = try bench.app("a", version: "2.0")
        _ = try bench.app("Aplicaciones", version: "1.0")
        let install = SelfInstall(app: "Müestra", file: "Muestra", source: source, folder: bench.to, demo: false)
        #expect(install.found() == .older("1.0"))
        try install.run { _ in }
        #expect(try FileManager.default.contentsOfDirectory(atPath: bench.to.path) == ["Muestra.app"])
        #expect(install.found() == .same("2.0"))
        let failure = SelfInstall.Failure(app: install.app, reason: .running)
        #expect(failure.errorDescription?.hasPrefix("Müestra está") == true)
        #expect(failure.text(.en).hasPrefix("Müestra is open"))
        #expect(SelfInstall.offered(app: "Müestra", file: "Muestra", variable: "X", bundle: source, arguments: [], environment: ["X": bench.to.path])?.target == install.target)
    }

    @Test func theDemoChangesNothing() throws {
        let bench = try Bench()
        try bench.install(try bench.app("a", version: "1.0"), demo: true).run { _ in }
        #expect(!FileManager.default.fileExists(atPath: bench.to.path))
    }

    @Test func onlyAReadOnlyPlaceOffersIt() throws {
        let bench = try Bench(), app = try bench.app("a", version: "1.0")
        func offered(_ bundle: URL, _ arguments: [String] = [], _ environment: [String: String] = [:]) -> SelfInstall? {
            SelfInstall.offered(app: "Muestra", variable: "MUESTRA_INSTALLER", bundle: bundle, arguments: arguments, environment: environment)
        }
        #expect(offered(app) == nil, "a folder of this Mac opens the app")
        #expect(offered(app, [], ["MUESTRA_INSTALLER": "demo"])?.demo == true)
        #expect(offered(app, [], ["MUESTRA_INSTALLER": "/x"])?.folder.path == "/x")
        // An installed copy launched by the installer can inherit the very same destination.
        for inherited in [app.deletingLastPathComponent().path, "demo"] {
            #expect(offered(app, ["--no-install"], ["MUESTRA_INSTALLER": inherited]) == nil)
        }
        #expect(offered(bench.folder, [], ["MUESTRA_INSTALLER": "demo"]) == nil, "swift run has no bundle")
        // A real disk image, as the one a person downloads.
        let image = bench.folder.appendingPathComponent("disco.dmg").path, mount = bench.folder.appendingPathComponent("disco").path
        try bench.run("/usr/bin/hdiutil", "create", "-quiet", "-srcfolder", app.deletingLastPathComponent().path, "-volname", "Prueba", image)
        try bench.run("/usr/bin/hdiutil", "attach", "-quiet", "-nobrowse", "-noautoopen", "-readonly", "-mountpoint", mount, image)
        defer { try? bench.run("/usr/bin/hdiutil", "detach", "-quiet", "-force", mount) }
        let there = URL(fileURLWithPath: mount + "/Muestra.app")
        #expect(offered(there)?.demo == false)
        #expect(offered(there, ["--no-install"]) == nil)
    }

    /// The disk is found from the app on it, and from the copy macOS runs elsewhere; it goes when the installer ends.
    @Test func theDiskItCameFromIsEjectedAtTheEnd() throws {
        let bench = try Bench(), app = try bench.app("a", version: "1.0"), other = try bench.app("b", version: "2.0")
        let image = bench.folder.appendingPathComponent("disco.dmg").path, mount = bench.folder.appendingPathComponent("disco")
        try bench.run("/usr/bin/hdiutil", "create", "-quiet", "-srcfolder", app.deletingLastPathComponent().path, "-volname", "Prueba", image)
        try bench.run("/usr/bin/hdiutil", "attach", "-quiet", "-nobrowse", "-noautoopen", "-readonly", "-mountpoint", mount.path, image)
        var ejected = false
        defer { if !ejected { try? bench.run("/usr/bin/hdiutil", "detach", "-quiet", "-force", mount.path) } }
        let there = mount.appendingPathComponent("Muestra.app"), volumes = [URL(fileURLWithPath: "/"), bench.folder, mount]
        #expect(SelfInstall.disk(of: there, among: volumes) == mount)
        #expect(SelfInstall.disk(of: app, among: volumes) == mount, "the same app, run from another place")
        #expect(SelfInstall.disk(of: other, among: volumes) == nil, "another version is another disk")
        #expect(SelfInstall.disk(of: app, among: [URL(fileURLWithPath: "/"), bench.folder]) == nil, "never a folder that can be written")
        #expect(bench.install(there).disk?.resolvingSymlinksInPath() == mount.resolvingSymlinksInPath())
        #expect(bench.install(there, demo: true).disk == nil)

        // It waits for the one that runs from there.
        let running = Process()
        running.executableURL = URL(fileURLWithPath: "/bin/sleep")
        running.arguments = ["60"]
        try running.run()
        defer { running.terminate() }
        let eject = try #require(SelfInstall.eject(mount, after: running.processIdentifier))
        Thread.sleep(forTimeInterval: 0.6)
        #expect(FileManager.default.fileExists(atPath: there.path) && eject.isRunning)
        running.terminate(); running.waitUntilExit(); eject.waitUntilExit()
        ejected = eject.terminationStatus == 0
        #expect(ejected && !FileManager.default.fileExists(atPath: there.path))
        #expect(FileManager.default.fileExists(atPath: image), "what was downloaded stays")
    }

    /// A press lasts one frame, and with Reducir movimiento there is no hand on the drawing.
    @MainActor @Test func aHandOnTheDrawing() {
        let frame = StageFrame()
        var heard: [String] = []
        frame.sounds = { name, _ in heard.append(name) }
        (frame.pointer, frame.pressed) = (CGPoint(x: 3, y: 4), CGPoint(x: 3, y: 4))
        frame.advance(to: 1, goal: 0, sound: nil, moves: true)
        #expect(frame.press == CGPoint(x: 3, y: 4))
        frame.advance(to: 1.1, goal: 0, sound: nil, moves: true)
        #expect(frame.press == nil && frame.pointer == CGPoint(x: 3, y: 4))
        frame.pressed = .zero
        frame.advance(to: 1.2, goal: 0, sound: nil, moves: false)
        #expect(frame.press == nil && frame.pointer == nil)
        frame.sound("hover")
        #expect(heard == ["hover"])
        #expect(StageSound.variants("hover", in: StageTrack.suite) == ["hover0", "hover1", "hover2"])
        #expect(StageSound.variants("s", in: StageTrack.suite).isEmpty)
        // The drawing at half its size, and the screen's y going up.
        let window = NSRect(x: 100, y: 200, width: 380, height: 385), size = CGSize(width: 760, height: 770)
        #expect(StageModel.point(NSPoint(x: 110, y: 575), in: window, of: size) == CGPoint(x: 20, y: 20))
        #expect(StageModel.point(NSPoint(x: 90, y: 575), in: window, of: size) == nil)
        let pad = StagePadView(frame: NSRect(x: 0, y: 0, width: 10, height: 10))
        #expect(!pad.mouseDownCanMoveWindow)
    }

    /// Only the parts of the drawing take the mouse: a ring leaves its middle, where the page is, and its corners.
    @MainActor @Test func aHandTakesOnlyWhatItCanGrab() throws {
        let ring = StageRecord(x: 100, y: 100, inner: 40, outer: 80) { _ in 0.1 }
        #expect(ring.has(CGPoint(x: 160, y: 100)) && !ring.has(CGPoint(x: 100, y: 100)) && !ring.has(CGPoint(x: 170, y: 170)))
        #expect(ring.angle(CGPoint(x: 160, y: 100)) == 0.5 && ring.angle(CGPoint(x: 100, y: 160)) == 0.75)
        let hand = StageHandView(frame: NSRect(x: 0, y: 0, width: 200, height: 200)), around = NSView(frame: hand.frame)
        around.addSubview(hand)
        hand.place([CGRect(x: 0, y: 0, width: 10, height: 10)] + ring.strips(), 1)
        // The one that holds it has y going up.
        func hit(_ x: Double, _ y: Double) -> Bool { hand.hitTest(NSPoint(x: x, y: 200 - y)) is StagePadView }
        #expect(hit(5, 5) && hit(160, 100) && hit(100, 30) && hit(100, 170))
        #expect(!hit(100, 100) && !hit(190, 190) && !hit(30, 5))
        #expect(hand.hitTest(NSPoint(x: 100, y: 100)) == nil, "the page and the window get what is not the hand's")
    }

    /// The whole window, at its size and in a small screen: the record under the page, and the page over it.
    @MainActor @Test(arguments: [1.0, 0.5]) func theRecordIsUnderThePage(scale: Double) async throws {
        let bench = try Bench(), install = bench.install(try bench.app("disco", version: "1.0"))
        let ring = StageRecord(x: 200, y: 200, inner: 120, outer: 180) { _ in 0.1 }
        let look = StageLook(ink: 0, paper: 0xFFFFFF, accent: 0, line: 0, selected: 0xCCCCCC, go: (0, 0, 0xFFFFFF))
        let style = StageStyle(id: "a", label: "a", look: look, track: nil, record: ring) { { _ in AnyView(Color.gray) } }
        let spec = StageSpec(styles: [style], size: CGSize(width: 400, height: 400), page: CGRect(x: 120, y: 120, width: 160, height: 160), what: "Muestra.", details: [], doing: "Copio.")
        let model = StageModel(install: install, spec: spec, moves: true, silent: true)
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 400 * scale, height: 400 * scale), styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView: StageView(model: model, scale: scale))
        model.window = window
        func at(_ x: Double, _ y: Double) -> NSPoint { NSPoint(x: x * scale, y: (400 - y) * scale) }
        func grabs(_ x: Double, _ y: Double) -> Bool { window.contentView?.hitTest(at(x, y)) is StagePadView }
        window.layoutIfNeeded()
        try await until { grabs(350, 200) }
        #expect(grabs(200, 50) && grabs(200, 350) && grabs(50, 200))
        #expect(!grabs(200, 200) && !grabs(250, 270) && !grabs(5, 5) && !grabs(395, 395), "the page, its button and the corners")
        // A window nobody sees gets no events: they go to the part that takes them.
        let part = try #require(window.contentView?.hitTest(at(350, 200)) as? StagePadView)
        func send(_ kind: NSEvent.EventType, _ x: Double, _ y: Double) throws {
            let event = try #require(NSEvent.mouseEvent(with: kind, location: at(x, y), modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
            switch kind { case .leftMouseDown: part.mouseDown(with: event); case .leftMouseDragged: part.mouseDragged(with: event); default: part.mouseUp(with: event) }
        }
        // A quarter of a turn by hand, from the right to the bottom.
        let before = model.frame.turn
        try send(.leftMouseDown, 350, 200)
        #expect(model.frame.down)
        try send(.leftMouseDragged, 306, 306)
        try send(.leftMouseDragged, 200, 350)
        model.advance(to: 1); model.advance(to: 1.02)
        #expect(abs(model.frame.turn - before - 0.25) < 0.01 && model.frame.held)
        let last = try #require(model.frame.pointer)
        #expect(hypot(last.x - 200, last.y - 350) < 0.01, "the mouse is where the hand says")
        try send(.leftMouseUp, 200, 350)
        #expect(!model.frame.down)
        // A gesture that starts and ends between two frames is not lost.
        try send(.leftMouseDown, 350, 200)
        try send(.leftMouseDragged, 380, 120)
        try send(.leftMouseUp, 380, 120)
        model.advance(to: 1.04)
        let end = try #require(model.frame.pointer)
        #expect(hypot(end.x - 380, end.y - 120) < 0.01 && !model.frame.held)
        model.advance(to: 1.06)
        #expect(model.frame.pointer != end)
    }

    @MainActor @Test func theHandHoldsUntilItLetsGo() {
        let frame = StageFrame()
        (frame.down, frame.pressed) = (true, .zero)
        frame.advance(to: 1, goal: 0, sound: nil, moves: true)
        #expect(frame.held && frame.press == .zero)
        frame.down = false
        frame.advance(to: 1.1, goal: 0, sound: nil, moves: true)
        #expect(!frame.held)
        frame.down = true
        frame.advance(to: 1.2, goal: 0, sound: nil, moves: false)
        #expect(!frame.held, "with Reducir movimiento there is no hand")
    }

    // MARK: - The record. The cases of StagePlatterTests in windows/.

    private static let tick = 1 / 60.0, full = 100 / 180.0
    private func run(_ record: inout StagePlatter, _ seconds: Double, motor: Double = 0.1) {
        for _ in 0..<Int((seconds / Self.tick).rounded()) { record.tick(Self.tick, motor: motor, full: Self.full) }
    }

    @Test func aRecordNobodyTouchesKeepsTheExactSpeedOfItsMusic() {
        var record = StagePlatter()
        for _ in 0..<600 { run(&record, Self.tick); #expect(record.rate == 1) }
        #expect(abs(record.speed - 0.1) < 1e-4 && (0.95...0.99).contains(record.turn))
        run(&record, 4, motor: 0)
        let rest = record.turn
        run(&record, 1, motor: 0)
        #expect(abs(record.turn - rest) < 1e-4 && record.rate == 1, "the motor off is not the music's business")
    }

    @Test func aTouchStopsTheRecordAndAnotherStartsIt() {
        var record = StagePlatter()
        run(&record, 1)
        record.grab(0.2)
        run(&record, 0.1)
        let touch1 = record.release()
        #expect(touch1 && record.stopped)
        run(&record, 3)
        #expect(record.rate == 0 && abs(record.speed) < 1e-3)
        record.grab(0.7)
        let touch2 = record.release()
        #expect(touch2)
        run(&record, 3)
        #expect(record.rate == 1 && abs(record.speed - 0.1) < 1e-3)
        record.grab(0.5)
        run(&record, 1)
        let touch3 = record.release()
        #expect(abs(record.rate) < 1e-6 && !touch3 && !record.stopped, "holding it only brakes it")
        record.grab(0.1); record.drag(0.13); record.drag(0.1)
        let touch4 = record.release()
        #expect(!touch4, "a scratch that ends where it started is not a touch")
    }

    @Test(arguments: [1.0, -1]) func draggingTheRecordPlaysAtTheSpeedOfTheHand(way: Double) {
        var record = StagePlatter(), angle = 0.95
        record.grab(angle)
        for _ in 0..<60 {
            angle += way * Self.full * Self.tick
            record.drag(angle - angle.rounded(.down))
            run(&record, Self.tick)
        }
        #expect(abs(record.rate - way) < 1e-3)
        #expect(abs(record.turn - (way * Self.full + 1).truncatingRemainder(dividingBy: 1)) < 1e-3)
        let touch5 = record.release()
        #expect(!touch5 && !record.stopped)
        record.grab(0)
        for i in 1..<60 { record.drag((Double(i) * 0.4).truncatingRemainder(dividingBy: 1)); run(&record, Self.tick); #expect(abs(record.rate) <= 4) }
    }

    @Test func aLoopTurnsBothWays() {
        #expect([0, 99, 100, 149, -1, -50].map { StagePace.around($0, end: 100, loop: 50) } == [0, 99, 50, 99, 49, 0])
        #expect(StagePace.between(1, 2, 3, 4, 0) == 2 && StagePace.between(1, 2, 3, 4, 0.5) == 2.5)
    }

    @Test func theDrawingFollowsTheInstall() {
        #expect(StagePace.drive(.welcome, 1) == StagePace.idle)
        #expect(abs(StagePace.drive(.installing, 1) - 0.62) < 1e-9)
        #expect(StagePace.drive(.done, 0) == 1)
        // A tone lights its band and no other far from it.
        let tone = (0..<StageSound.listen).map { Float(sin(2 * .pi * 76 * Double($0) / Double(StageSound.listen))) }
        let bands = StagePace.bands(StagePace.spectrum(tone))
        #expect(bands.firstIndex(of: bands.max()!) == 12)
        #expect(bands[4] < 0.2)
    }

    /// English only when that is what the app shows: one that declares nothing shows its Spanish words.
    @MainActor @Test func itSpeaksTheLanguageOfTheApp() throws {
        let bench = try Bench()
        for (tables, language) in [([], StageLanguage.es), (["es"], .es), (["en"], .en)] {
            let app = bench.folder.appendingPathComponent("idioma-\(tables.joined()).bundle", isDirectory: true)
            for one in tables {
                let table = app.appendingPathComponent("Contents/Resources/\(one).lproj", isDirectory: true)
                try FileManager.default.createDirectory(at: table, withIntermediateDirectories: true)
                try Data("\"a\" = \"a\";".utf8).write(to: table.appendingPathComponent("Localizable.strings"))
            }
            try FileManager.default.createDirectory(at: app, withIntermediateDirectories: true)
            #expect(StageLanguage.of(try #require(Bundle(url: app))) == language, "\(tables)")
        }
        #expect(StageLanguage.en("hola", "hello") == "hello" && StageLanguage.es("hola", "hello") == "hola")
        #expect(spec().language == .es, "an app that says nothing has only Spanish words")
        var english = spec()
        english.language = .en
        let install = bench.install(URL(fileURLWithPath: "/nowhere/Muestra.app"), demo: true)
        #expect(StageModel(install: install, spec: english, moves: false, silent: true).say("Volver", "Back") == "Back")
    }

    @MainActor @Test func aThemeCannotHideTheAction() throws {
        let bench = try Bench(), install = bench.install(try bench.app("a", version: "1.0"), demo: true)
        for language in StageLanguage.allCases {
            var page = spec()
            page.language = language
            page.styles[0].install = "Go!"
            page.styles[0].open = "Go!"
            page.first = page.styles[0].id
            let model = StageModel(install: install, spec: page, moves: false, silent: true)
            #expect(model.installLabel == language("Instalar", "Install"))
            #expect(model.openLabel == language("Abrir Muestra", "Open Muestra"))
        }
    }

    @MainActor @Test func switchingLanguagesPreservesTheSceneAndProgress() throws {
        let bench = try Bench(), install = bench.install(try bench.app("a", version: "1.0"), demo: true)
        func words(_ language: StageLanguage) -> StageSpec {
            var page = spec()
            page.language = language
            page.styles[1].label = language("Claro", "Light")
            page.styles[1].open = language("Abrir", "Open")
            page.centered = true
            page.main = CGRect(x: 600, y: 500, width: 130, height: 100)
            return page
        }
        var page = words(.es)
        page.languagePicker = (CGPoint(x: 660, y: 445), words)
        let model = StageModel(install: install, spec: page, moves: true, silent: true)
        model.choose(page.styles[1])
        model.pose(.installing, progress: 0.5)
        model.selectLanguage(.en)
        #expect(model.style.id == "s1" && model.style.label == "Light")
        #expect(model.page == .installing && model.percent == 50 && model.muted)
        #expect(model.windowTitle == "Install Muestra (demonstration)")
        model.pose(.done, progress: 1)
        model.selectLanguage(.es)
        #expect(model.page == .done && model.style.open == "Abrir")
        #expect(model.spec.centered && model.spec.main == page.main)
        #expect(StageInstaller.picture(install, model.spec, .done) != nil)
    }

    @MainActor @Test func aRecordCanFollowTheInstallDirectly() throws {
        let bench = try Bench(), install = bench.install(try bench.app("a", version: "1.0"), demo: true)
        var page = spec()
        page.styles[0].record = StageRecord(x: 200, y: 200, inner: 120, outer: 180, followsProgress: true) { $0 * 0.55 }
        let model = StageModel(install: install, spec: page, moves: true, silent: true)
        model.advance(to: 0)
        model.pose(.installing, progress: 0.5)
        for tick in 1...60 { model.advance(to: Double(tick) / 60) }
        #expect((0.14...0.20).contains(model.frame.turn))
        model.grab(at: CGPoint(x: 350, y: 200))
        let angle = model.frame.turn
        model.drag(at: CGPoint(x: 200, y: 350))
        model.advance(to: 1.02)
        #expect(abs(model.frame.turn - angle - 0.25) < 0.001)
    }

    // MARK: - The steps

    @MainActor private func spec(styles: Int = 2, before: (@MainActor () -> StageWait?)? = nil, keep: (@MainActor (StageStyle) -> Void)? = nil) -> StageSpec {
        let look = StageLook(ink: 0xFFFFFF, paper: 0x101010, accent: 0xFF4A4A, line: 0x606060, selected: 0x303030, go: (0xFF7A72, 0xE23030, 0x100000))
        return StageSpec(styles: (0..<styles).map { i in
            StageStyle(id: "s\(i)", label: "Estilo \(i)", look: look, track: nil) { { _ in AnyView(Color.black) } }
        }, page: CGRect(x: 144, y: 356, width: 474, height: 304), what: "Una muestra.", details: [], doing: "Copiando.", before: before, keep: keep)
    }
    @MainActor private func until(_ done: () -> Bool) async throws {
        for _ in 0..<500 where !done() { try await Task.sleep(for: .milliseconds(20)) }
        #expect(done())
    }

    @MainActor @Test func itWaitsForWhatHasToEndAndKeepsTheStyleOnlyAtTheEnd() async throws {
        let bench = try Bench()
        var busy: StageWait? = StageWait(title: "Está grabando", text: "Espero."), kept: [String] = []
        let model = StageModel(install: bench.install(try bench.app("a", version: "1.0")),
                               spec: spec(before: { busy }, keep: { kept.append($0.id) }), moves: false, silent: true)
        #expect(model.wait == busy)
        model.begin()
        #expect(model.page == .welcome, "nothing is touched while it waits")
        busy = nil
        model.choose(model.spec.styles[1])
        model.begin()
        #expect(model.page == .installing)
        #expect(kept.isEmpty)
        try await until { model.page == .done }
        #expect(kept == ["s1"])
        #expect(model.found == .nothing && model.install.found() == .same("1.0"))
    }

    @MainActor private final class Busy {
        var wait: StageWait?
        init(wait: StageWait?) { self.wait = wait }
    }

    /// Dragging inside the page is the main button by another way: the same wait, the same copy.
    @MainActor @Test func draggingItOntoTheFolderInstalls() async throws {
        let bench = try Bench()
        let recording = Busy(wait: StageWait(title: "Está grabando", text: "Espero."))
        let model = StageModel(install: bench.install(try bench.app("a", version: "1.0")), spec: spec(before: { recording.wait }), moves: false, silent: true)
        model.arrange(true)
        #expect(model.arranging && model.page == .welcome)
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 300, height: 130), styleMask: [.borderless], backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        let handle = HandleView(frame: NSRect(x: 0, y: 0, width: 150, height: 130)), place = PlaceView(frame: NSRect(x: 150, y: 0, width: 150, height: 130))
        (handle.model, place.model) = (model, model)
        window.contentView?.addSubview(handle); window.contentView?.addSubview(place)
        #expect(!handle.mouseDownCanMoveWindow, "it moves the app, not the window")
        #expect(!place.takes(handle), "nothing is touched while it waits")
        recording.wait = nil
        model.back()
        #expect(place.takes(handle))
        #expect(!place.takes(HandleView()) && !place.takes(nil), "only what this window brings")
        model.begin()
        #expect(model.page == .installing && !model.arranging)
        try await until { model.page == .done }
        #expect(model.install.found() == .same("1.0"))
        model.arrange(true)
        #expect(!model.arranging, "only before installing")
    }

    @MainActor @Test func aFailureSaysWhyAndKeepsNothing() async throws {
        let bench = try Bench(), app = try bench.app("a", version: "1.0")
        try Data("otra cosa".utf8).write(to: app.appendingPathComponent("Contents/Resources/uno"))
        var kept = 0
        let model = StageModel(install: bench.install(app), spec: spec(keep: { _ in kept += 1 }), moves: false, silent: true)
        model.begin()
        try await until { model.page != .installing }
        guard case .failed(let why) = model.page else { Issue.record("it had to fail"); return }
        #expect(why.contains("firma de Muestra"))
        #expect(kept == 0)
        model.back()
        #expect(model.page == .welcome)
    }

    /// The copy is ready in an instant and the scene lasts longer: until it ends, cancelling leaves the previous one.
    @MainActor @Test func cancellingLeavesThePreviousOne() async throws {
        let bench = try Bench(), files = FileManager.default
        try bench.install(try bench.app("a", version: "1.0")).run { _ in }
        var kept = 0, said: [String] = [], slow = spec(keep: { _ in kept += 1 })
        let nowhere = bench.folder.appendingPathComponent("nada.m4a")
        for i in slow.styles.indices { slow.styles[i].track = StageTrack(calm: nowhere, full: nowhere, effects: nowhere, intro: 1, loop: 1, beat: 0.4, slot: 1, names: []) }
        let model = StageModel(install: bench.install(try bench.app("b", version: "2.0")), spec: slow, moves: true, silent: true)
        model.tell = { said.append($0) }
        model.cancel()
        #expect(model.page == .welcome, "nothing to cancel")
        model.begin()
        #expect(model.canCancel)
        // The copy waits beside, whole.
        try await until { model.percent >= 30 }
        #expect(try files.contentsOfDirectory(atPath: bench.to.path).count == 2)
        #expect(SelfInstall.version(of: model.install.target) == "1.0")
        model.quit()
        #expect(!model.canCancel && !model.leaving, "closing while it installs is cancelling")
        try await until { model.page == .cancelled }
        #expect(SelfInstall.version(of: model.install.target) == "1.0" && kept == 0)
        #expect(try files.contentsOfDirectory(atPath: bench.to.path) == ["Muestra.app"], "nothing left behind")
        model.back()
        model.begin()
        try await until { model.page == .done }
        #expect(SelfInstall.version(of: model.install.target) == "2.0" && kept == 1)
        #expect(try files.contentsOfDirectory(atPath: bench.to.path) == ["Muestra.app"])
        // What VoiceOver says: the steps, each quarter once, and the end.
        #expect(said.first == "Instalando Muestra." && said.contains("Cancelado. No se instaló nada."))
        #expect(Array(said.suffix(4)) == ["25 por ciento", "50 por ciento", "75 por ciento", "Muestra está listo. Ya está en \(bench.to.path). Abre con el estilo Estilo 0. Lo cambias cuando quieras en Ajustes."])
    }

    /// The button does its one thing, says why it could not, and the page goes on when it could.
    @MainActor @Test func whatStandsInTheWayHasAButton() async throws {
        let bench = try Bench(), open = Busy(wait: nil), tries = Busy(wait: nil)
        let act = StageWaitAct("Cerrar Muestra", title: "Cerrando Muestra", text: "Guarda lo suyo.") {
            if tries.wait == nil { tries.wait = StageWait(title: "", text: ""); return "No contestó." }
            open.wait = nil
            return nil
        }
        open.wait = StageWait(title: "Muestra está abierta", text: "Ciérrala.", act: act)
        let model = StageModel(install: bench.install(try bench.app("a", version: "1.0")), spec: spec(before: { open.wait }), moves: false, silent: true)
        #expect(model.wait?.act?.label == "Cerrar Muestra" && !model.canInstall)
        model.solve()
        #expect(model.solving == act)
        model.begin()
        #expect(model.page == .welcome, "not while it works on it")
        try await until { model.solving == nil }
        #expect(model.problem == "No contestó." && model.wait != nil)
        model.solve()
        try await until { model.solving == nil }
        #expect(model.problem == nil && model.canInstall)
        model.solve()
        #expect(model.solving == nil, "nothing left to solve")
    }

    /// In the Dock nobody hears it; behind another window only the drawing rests.
    @MainActor @Test func outOfSightItRests() throws {
        let bench = try Bench(), model = StageModel(install: bench.install(try bench.app("a", version: "1.0")), spec: spec(), moves: true, silent: true)
        model.rest(drawing: true, inDock: false)
        #expect(model.unseenDrawing)
        model.rest(drawing: true, inDock: true)
        #expect(!model.sound.on && model.muted, "it does not change what the person chose")
        model.rest(drawing: false, inDock: false)
        #expect(!model.unseenDrawing && !model.sound.on, "it was silent before")
    }

    /// Only an app that keeps the style promises it.
    @MainActor @Test func theLastPageSaysTheStyleItOpensWith() throws {
        let bench = try Bench(), install = bench.install(URL(fileURLWithPath: "/nowhere/Muestra.app"), demo: true)
        func says(_ spec: StageSpec) -> String? { StageModel(install: install, spec: spec, moves: false, silent: true).opensWith }
        #expect(says(spec()) == nil && says(spec(styles: 1, keep: { _ in })) == nil)
        var own = spec(keep: { _ in })
        #expect(says(own) == "Abriría con el estilo Estilo 0. Lo cambias cuando quieras en Ajustes.")
        (own.language, own.later) = (.en, "Change it in Look.")
        #expect(says(own) == "It would open in the Estilo 0 style. Change it in Look.")
    }

    @MainActor @Test(arguments: [true, false]) func contrastIsBlackOnWhiteOrWhiteOnBlack(dark: Bool) throws {
        let bench = try Bench(), model = StageModel(install: bench.install(try bench.app("a", version: "1.0")), spec: spec(), moves: false, silent: true)
        #expect(!model.colors.contrast && model.colors.accent == 0xFF4A4A)
        model.set(contrast: true, dark: dark)
        let look = model.colors
        #expect(look.contrast && look.dark == dark && [look.ink, look.paper] == (dark ? [0xFFFFFF, 0] : [0, 0xFFFFFF]))
        #expect(look.go.text == look.paper && look.go.top == look.ink)
        model.set(contrast: false, dark: dark)
        #expect(!model.colors.contrast)
    }

    @MainActor @Test func aDemonstrationNeverAsksNorKeeps() async throws {
        let bench = try Bench()
        let model = StageModel(install: bench.install(try bench.app("a", version: "1.0"), demo: true),
                               spec: spec(before: { StageWait(title: "x", text: "y") }, keep: { _ in Issue.record("kept") }), moves: false, silent: true)
        #expect(model.canInstall)
        model.begin()
        try await until { model.page == .done }
        #expect(!FileManager.default.fileExists(atPath: bench.to.path))
    }

    @MainActor @Test func everyPageIsDrawn() throws {
        let bench = try Bench(), install = bench.install(try bench.app("a", version: "1.0"))
        for still in [StageInstaller.Still.welcome, .drag, .installing(0.4), .done, .cancelled, .failed("No hay espacio.")] {
            let picture = try #require(StageInstaller.picture(install, spec(), still))
            #expect(picture.width == 1520 && picture.height == 1540)
        }
    }

    /// The mix without a device: a track that is read plays, changes for another and leaves.
    @Test func aTrackIsReadAtItsRateOnly() async throws {
        let bench = try Bench()
        func write(_ name: String, rate: Double, seconds: Double) throws -> URL {
            let url = bench.folder.appendingPathComponent(name), format = AVAudioFormat(standardFormatWithSampleRate: rate, channels: 2)!
            let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(rate * seconds))!
            buffer.frameLength = buffer.frameCapacity
            for i in 0..<Int(buffer.frameLength) { for c in 0..<2 { buffer.floatChannelData![c][i] = 0.3 * sinf(Float(i) * 0.06) } }
            try AVAudioFile(forWriting: url, settings: format.settings).write(from: buffer)
            return url
        }
        func track(_ url: URL) -> StageTrack { StageTrack(calm: url, full: url, effects: url, intro: 0.1, loop: 0.4, beat: 0.1, slot: 0.2, names: ["a", "b", "open"]) }
        let good = track(try write("bien.wav", rate: 44_100, seconds: 1)), slow = track(try write("mal.wav", rate: 48_000, seconds: 1))
        let sound = StageSound()
        await sound.load(good); await sound.load(slow)
        #expect(sound.peak(1000) == 0)
        sound.play(slow)
        sound.turnForTest()
        #expect(sound.peak(44_100) == 0, "at another rate it stays silent")
        sound.play(good)
        #expect(sound.peak(88_200) > 0.05, "past the jump of the loop too")
        // Under a hand: stopped it is silent, back it plays, and at its own speed it is the file's again.
        sound.set(pace: 0); _ = sound.peak(8_820)
        #expect(sound.peak(4_410) == 0)
        sound.set(pace: -2); _ = sound.peak(8_820)
        #expect(sound.peak(88_200) > 0.05, "past the start of the loop too")
        sound.set(pace: 1); _ = sound.peak(8_820)
        // What the scene does to its music, sample by sample.
        sound.set(insert: { left, right in (left, right) = (0, 0) })
        #expect(sound.peak(4_410) == 0)
        sound.set(insert: nil)
        #expect(sound.peak(4_410) > 0.05)
        sound.leave()
        _ = sound.peak(88_200)
        #expect(sound.peak(4_410) < 0.001)
        sound.effect("open", of: good)
        #expect(sound.entrance?.seconds == 0)
        _ = sound.peak(4_410)
        let cursor = try #require(sound.entrance)
        #expect(abs(cursor.seconds - 0.1) < 0.0001 && abs(cursor.duration - 0.2) < 0.001)
        sound.effect("b", of: good)
        _ = sound.peak(4_411)
        #expect(sound.entrance == nil && sound.busy, "another sound cannot extend the exit")
    }
}
