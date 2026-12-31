#if os(macOS)
import AppKit
import Combine

/// The steps of the installer. `StageFrame` and `StageSound` only follow it. An `ObservableObject` and not `@Observable`,
/// which asks for macOS 14: the target runs from macOS 12.
@MainActor
final class StageModel: ObservableObject {
    enum Page: Equatable { case welcome, installing, done, cancelled, failed(String) }
    let install: SelfInstall
    @Published private(set) var spec: StageSpec
    private var failure: SelfInstall.Failure?
    let sound = StageSound()
    let frame = StageFrame()
    let moves: Bool
    @Published private(set) var page = Page.welcome
    /// The welcome page as the app and its folder, for whoever prefers to drag.
    @Published private(set) var arranging = false
    /// The disk image to eject at the end, if it came from one.
    let disk: URL?
    @Published private(set) var percent = 0
    @Published private(set) var found: SelfInstall.Found
    @Published private(set) var muted: Bool
    @Published private(set) var wait: StageWait?
    /// What the page is doing about it, and why the last try could not.
    @Published private(set) var solving: StageWaitAct?
    @Published private(set) var problem: String?
    /// Until the copy takes the place of the one that was.
    @Published private(set) var canCancel = false
    /// Nobody sees the drawing: it rests, and in the Dock the music too.
    @Published private(set) var unseenDrawing = false
    private var inDock = false
    /// Aumentar contraste, and whether the Mac is dark then.
    @Published private(set) var contrast: (on: Bool, dark: Bool) = (false, false)
    /// Said by VoiceOver without moving from where it is.
    var tell: (String) -> Void = { _ in }
    @Published private(set) var style: StageStyle
    @Published private(set) var painter: StagePainter?
    /// Leaving: nothing else answers.
    @Published private(set) var leaving = false
    /// The entrance sound is driving the whole window, including its controls.
    @Published private(set) var departing = false
    /// What the files say; the drawing goes there smoothly.
    private(set) var progress = 0.0
    /// Closes the window; true when the entrance to the app is still sounding.
    var close: (_ entering: Bool) -> Void = { _ in }
    private var platter = StagePlatter(), onRecord = false, hand = CGPoint.zero, unseen = false
    private var painters: [String: StagePainter] = [:]
    private var copying: Task<URL?, any Error>?, stopped = false
    private let pictures: [String: NSImage]
    weak var window: NSWindow?

    init(install: SelfInstall, spec: StageSpec, moves: Bool, silent: Bool) {
        (self.install, self.spec, self.moves) = (install, spec, moves)
        pictures = spec.styles.reduce(into: [:]) { all, style in all[style.id] = style.picture.flatMap(NSImage.init(contentsOf:)) }
        found = install.found()
        disk = install.disk
        muted = silent
        style = spec.styles.first { $0.id == spec.first } ?? spec.styles[0]
        frame.sounds = { [weak self] in self?.effect($0, gain: Float($1)) }
        painter = paint(style)
        sound.set(insert: style.insert)
        look()
    }

    var version: String { SelfInstall.version(of: install.source) ?? "" }
    var canInstall: Bool { wait == nil && !leaving }

    func say(_ es: String, _ en: String) -> String { spec.language(es, en) }
    var installLabel: String {
        switch found {
        case .nothing: say("Instalar", "Install")
        case .older: say("Actualizar", "Update")
        case .same: say("Instalar de nuevo", "Install again")
        case .newer: say("Abrir la que tengo", "Open the one I have")
        }
    }

    var openLabel: String {
        let verb = say("Abrir", "Open")
        guard let label = style.open, !label.isEmpty, label != "Open", label != "Abrir" else { return verb }
        return "\(verb) \(install.app)"
    }

    var welcomeTitle: String {
        switch found {
        case .older: say("Actualizar \(install.app)", "Update \(install.app)")
        case .newer: say("Ya tienes \(install.app)", "You already have \(install.app)")
        default: say("Instalar \(install.app)", "Install \(install.app)")
        }
    }

    var windowTitle: String {
        welcomeTitle + (install.demo ? say(" (demostración)", " (demonstration)") : "")
    }

    /// Keep the painter, music, hand and current step. A translation must describe the same window and choices.
    func selectLanguage(_ language: StageLanguage) {
        guard !leaving, solving == nil, spec.language != language, let picker = spec.languagePicker else { return }
        var next = picker.translate(language)
        guard next.language == language, next.size == spec.size, next.styles.map(\.id) == spec.styles.map(\.id),
              let translated = next.styles.first(where: { $0.id == style.id }) else { return }
        next.languagePicker = picker
        spec = next
        style = translated
        window?.title = windowTitle
        if case .failed = page, let failure { page = .failed(failure.text(language)) }
        look()
        tell(language("Español", "English"))
    }

    /// The colors and letters of the page.
    var colors: StageLook { contrast.on ? style.look.contrasted(dark: contrast.dark) : style.look }
    func set(contrast on: Bool, dark: Bool) { if contrast != (on, dark) { contrast = (on, dark) } }

    /// What the last page says.
    var readyTitle: String { "\(install.app) \(style.ready ?? say("está listo", "is ready"))" }
    var readyText: String { say("Ya está en \(folder).", "It is in \(folder).") }
    /// The style the app opens with, when it is kept and there was a choice.
    var opensWith: String? {
        guard spec.keep != nil, spec.styles.count > 1 else { return nil }
        let opens = install.demo ? say("Abriría con el estilo \(style.label).", "It would open in the \(style.label) style.")
            : say("Abre con el estilo \(style.label).", "It opens in the \(style.label) style.")
        return opens + " " + (spec.later ?? say("Lo cambias cuando quieras en Ajustes.", "Change it any time in Settings."))
    }
    var folder: String {
        switch install.folder.path {
        case "/Applications": say("Aplicaciones", "Applications")
        case NSHomeDirectory() + "/Applications": say("Aplicaciones, en tu carpeta de inicio", "Applications, in your home folder")
        case let path: path
        }
    }

    func picture(of style: StageStyle) -> NSImage? { pictures[style.id] }
    /// The icon of the chosen style, or the one the app has.
    var icon: NSImage { picture(of: style) ?? NSWorkspace.shared.icon(forFile: install.source.path) }

    /// Where the mouse is over the drawing; nil when another window is there. Asked and not told: a view over the drawing
    /// keeps the mouse from the ones under it, and a window that is not in front hears nothing.
    func pointer() -> CGPoint? {
        // A hand that holds says it itself, also outside the window, and once more after a gesture shorter than a frame.
        if frame.down || unseen { return hand }
        guard moves, let window, window.isVisible else { return nil }
        let mouse = NSEvent.mouseLocation
        guard let at = Self.point(mouse, in: window.frame, of: spec.size),
              NSWindow.windowNumber(at: mouse, belowWindowWithWindowNumber: 0) == window.windowNumber else { return nil }
        return at
    }
    /// From the screen, where y goes up, to the units of the drawing.
    static func point(_ mouse: NSPoint, in frame: NSRect, of size: CGSize) -> CGPoint? {
        guard frame.width > 0, frame.height > 0, frame.contains(mouse) else { return nil }
        return CGPoint(x: (mouse.x - frame.minX) * size.width / frame.width, y: (frame.maxY - mouse.y) * size.height / frame.height)
    }

    // MARK: - The hand on the drawing

    func grab(at place: CGPoint) {
        guard moves, !leaving else { return }
        (frame.down, hand, unseen) = (true, place, true)
        onRecord = style.record?.has(place) == true && !style.pads.contains { $0.contains(place) }
        if onRecord, let record = style.record { platter.grab(record.angle(place)) } else { frame.pressed = place }
    }
    func drag(at place: CGPoint) {
        (hand, unseen) = (place, true)
        if onRecord, let record = style.record { platter.drag(record.angle(place)) }
    }
    func letGo() {
        frame.down = false
        if onRecord { platter.release() }
        onRecord = false
    }
    /// One frame of the scene, with its record and what it does to the music.
    func advance(to now: Double) {
        frame.pointer = pointer()
        unseen = false
        frame.advance(to: now, goal: progress, sound: sound, moves: moves)
        guard let record = style.record else { return sound.set(pace: 1) }
        platter.tick(frame.delta, motor: !muted || page == .installing ? record.speed(record.followsProgress ? frame.progress : frame.drive) : 0, full: record.full)
        frame.turn = platter.turn
        sound.set(pace: platter.rate)
    }

    func start() {
        if picture(of: style) != nil { NSApp.applicationIconImage = icon }
        hear()
        play(style)
        guard spec.before != nil, !install.demo else { return }
        Task { [weak self] in
            while let self, self.page != .done { self.look(); try? await Task.sleep(nanoseconds: 1_000_000_000) }
        }
    }
    private func look() {
        guard !install.demo, page == .welcome, solving == nil else { return }
        turn(spec.before?())
    }
    private func turn(_ now: StageWait?) {
        guard now != wait else { return }
        if now?.title != wait?.title { problem = nil }
        wait = now
        tell(now.map { "\($0.title). \(problem ?? $0.text)" } ?? say("Ya se puede instalar.", "It can be installed now."))
    }
    /// The button of what stands in the way. The page goes on by itself when it is solved.
    func solve() {
        guard let act = wait?.act, page == .welcome, solving == nil, !leaving else { return }
        effect("select")
        (solving, problem) = (act, nil)
        tell("\(act.title). \(act.text)")
        Task {
            let why = await act.run()
            solving = nil
            let now = spec.before?()
            // Solved, or another thing stands in the way now: why this one failed is no longer news.
            problem = now?.act?.label == act.label ? why : nil
            if now == wait, let problem { tell(problem) } else { turn(now) }
        }
    }

    // MARK: - Out of sight

    func rest(drawing: Bool, inDock: Bool) {
        if unseenDrawing != drawing { unseenDrawing = drawing }
        guard inDock != self.inDock else { return }
        self.inDock = inDock
        hear()
    }
    private func hear() { sound.turn(!muted && !inDock) }
    private func paint(_ style: StageStyle) -> StagePainter? {
        if painters[style.id] == nil { painters[style.id] = style.scene() }
        return painters[style.id]
    }
    private func play(_ style: StageStyle) {
        guard let track = style.track else { return sound.leave() }
        Task {
            await sound.load(track)
            // Another one was chosen, or the app opened, while this one was read.
            if self.style.id == style.id, !leaving { sound.play(track) }
        }
    }
    func effect(_ name: String, gain: Float = 1) { sound.effect(name, of: style.track, gain: gain) }
    func mute() { guard !leaving else { return }; muted.toggle(); platter.start(); hear() }

    func choose(_ next: StageStyle) {
        guard next.id != style.id, page == .welcome, !leaving, let painter = paint(next) else { return }
        letGo()
        platter.start()
        (style, self.painter) = (next, painter)
        sound.set(insert: next.insert)
        if picture(of: next) != nil { NSApp.applicationIconImage = icon }
        effect("shift")
        play(next)
    }

    func arrange(_ on: Bool) {
        guard page == .welcome, !leaving else { return }
        effect("select")
        arranging = on
    }

    func begin() {
        guard page != .installing, solving == nil, !leaving else { return }
        look()
        guard wait == nil else { return }
        arranging = false
        if !install.demo, let open = install.running() { open.terminate() }
        platter.start()
        effect("start")
        page = .installing
        frame.step = .installing
        (progress, percent, frame.progress) = (0, 0, 0)
        (canCancel, stopped) = (true, false)
        tell(say("Instalando \(install.app).", "Installing \(install.app)."))
        let install = install, box = ProgressBox()
        // The files take about a second; the scene rises with the music, in eight beats.
        let least = moves ? (style.track?.beat ?? 0.5) * 8 : 0
        Task {
            let work = Task.detached(priority: .userInitiated) { () -> URL? in
                defer { box.end() }
                for _ in 0..<40 where !install.demo {  // up to 10 s for the open one to save and quit
                    if install.running() == nil { break }
                    try await Task.sleep(nanoseconds: 250_000_000)
                }
                return try install.prepare { box.set($0) }
            }
            copying = work
            let begun = ProcessInfo.processInfo.systemUptime
            var tick = 0, quarter = 0
            while progress < 1, !stopped, !(box.ended && box.value < 1) {
                let shown = least == 0 ? 1 : min(1, (ProcessInfo.processInfo.systemUptime - begun) / least)
                progress = min(shown, box.value)
                percent = Int(progress * 100)
                sound.set(energy: 0.25 + 0.75 * progress)
                if tick < Int(progress * 10) { effect("tick\(tick)", gain: 0.8); tick += 1 }
                if quarter < percent / 25, percent < 100 { quarter = percent / 25; tell(say("\(quarter * 25) por ciento", "\(quarter * 25) percent")) }
                try? await Task.sleep(nanoseconds: 30_000_000)
            }
            do {
                let copy = try await work.value
                guard !stopped else { install.discard(copy); throw CancellationError() }
                canCancel = false
                try await Task.detached(priority: .userInitiated) { try install.place(copy) }.value
                finish()
            } catch is CancellationError { cancelled() } catch { fail(error) }
        }
    }
    /// Only while the copy waits beside: what was installed has not been touched.
    func cancel() {
        guard page == .installing, canCancel else { return }
        (canCancel, stopped) = (false, true)
        copying?.cancel()
    }
    private func cancelled() {
        rewind(to: .cancelled)
        tell(say("Cancelado. No se instaló nada.", "Cancelled. Nothing was installed."))
    }
    private func rewind(to page: Page) {
        self.page = page
        canCancel = false
        frame.step = .welcome
        (progress, percent) = (0, 0)
        sound.set(energy: 0)
        effect("back")
        found = install.found()
    }
    private func finish() {
        if !install.demo { spec.keep?(style) }
        platter.start()
        page = .done
        frame.step = .done
        frame.flash = moves ? 1 : 0
        (progress, percent) = (1, 100)
        sound.set(energy: 1)
        effect("done")
        tell([readyTitle + ".", readyText, opensWith].compactMap { $0 }.joined(separator: " "))
    }
    private func fail(_ error: any Error) {
        failure = error as? SelfInstall.Failure
        let why = failure?.text(spec.language) ?? error.localizedDescription
        rewind(to: .failed(why))
        tell(say("No se instaló. ", "It was not installed. ") + why)
    }
    func back() { effect("select"); page = .welcome; look() }

    /// The click and the entrance to the app: the music leaves, the window goes when the app is open, and the entrance
    /// ends by itself.
    func open() {
        guard !leaving else { return }
        leaving = true
        effect("open")
        sound.leave()
        if moves, spec.departure != nil, sound.playing, sound.entrance != nil {
            departing = true
            window?.ignoresMouseEvents = true
            window?.level = .floating
        }
        guard !install.demo else { close(true); return }
        Task {
            do { try await install.open(); close(true) } catch {
                if departing {
                    departing = false
                    window?.level = .normal
                    window?.ignoresMouseEvents = false
                }
                leaving = false
                play(style)
                fail(error)
            }
        }
    }
    /// While it installs, the way out is to cancel.
    func quit() {
        guard page != .installing else { return cancel() }
        guard !leaving else { return }
        leaving = true
        close(false)
    }

    /// A step as a still, for `StageInstaller.picture`.
    func pose(_ page: Page, progress: Double, arranging: Bool = false) {
        canCancel = page == .installing
        self.page = page
        self.arranging = arranging
        self.progress = progress
        percent = Int(progress * 100)
        switch page {
        case .installing: frame.step = .installing
        case .done: frame.step = .done
        default: frame.step = .welcome
        }
    }
}

/// What the copying thread says and the window reads.
private final class ProgressBox: @unchecked Sendable {
    private let lock = NSLock()
    private var last = 0.0, over = false
    var value: Double { lock.withLock { last } }
    /// The copy ended, well or not: nobody waits for more.
    var ended: Bool { lock.withLock { over } }
    func set(_ value: Double) { lock.withLock { last = value } }
    func end() { lock.withLock { over = true } }
}
#endif
