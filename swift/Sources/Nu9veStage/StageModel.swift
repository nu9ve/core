#if os(macOS)
import AppKit
import Combine

/// The steps of the installer. `StageFrame` and `StageSound` only follow it. An `ObservableObject` and not `@Observable`,
/// which asks for macOS 14: the target runs from macOS 12.
@MainActor
final class StageModel: ObservableObject {
    enum Page: Equatable { case welcome, installing, done, failed(String) }
    let install: SelfInstall
    let spec: StageSpec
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
    @Published private(set) var style: StageStyle
    @Published private(set) var painter: StagePainter?
    /// Leaving: nothing else answers.
    @Published private(set) var leaving = false
    /// What the files say; the drawing goes there smoothly.
    private(set) var progress = 0.0
    /// Closes the window; true when the entrance to the app is still sounding.
    var close: (_ entering: Bool) -> Void = { _ in }
    private var platter = StagePlatter(), onRecord = false, hand = CGPoint.zero, unseen = false
    private var painters: [String: StagePainter] = [:]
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
        platter.tick(frame.delta, motor: !muted || page == .installing ? record.speed(frame.drive) : 0, full: record.full)
        frame.turn = platter.turn
        sound.set(pace: platter.rate)
    }

    func start() {
        if picture(of: style) != nil { NSApp.applicationIconImage = icon }
        sound.turn(!muted)
        play(style)
        guard spec.before != nil, !install.demo else { return }
        Task { [weak self] in
            while let self, self.page != .done { self.look(); try? await Task.sleep(nanoseconds: 1_000_000_000) }
        }
    }
    private func look() {
        guard !install.demo, page == .welcome else { return }
        let now = spec.before?()
        if now != wait { wait = now }
    }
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
    func mute() { muted.toggle(); platter.start(); sound.turn(!muted) }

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
        guard page != .installing, !leaving else { return }
        look()
        guard wait == nil else { return }
        arranging = false
        if !install.demo, let open = install.running() { open.terminate() }
        platter.start()
        effect("start")
        page = .installing
        frame.step = .installing
        (progress, percent, frame.progress) = (0, 0, 0)
        let install = install, box = ProgressBox()
        // The files take about a second; the scene rises with the music, in eight beats.
        let least = moves ? (style.track?.beat ?? 0.5) * 8 : 0
        Task {
            let work = Task.detached(priority: .userInitiated) {
                defer { box.end() }
                for _ in 0..<40 where !install.demo {  // up to 10 s for the open one to save and quit
                    if install.running() == nil { break }
                    try await Task.sleep(nanoseconds: 250_000_000)
                }
                try install.run { box.set($0) }
            }
            let begun = ProcessInfo.processInfo.systemUptime
            var tick = 0
            while progress < 1, !(box.ended && box.value < 1) {
                let shown = least == 0 ? 1 : min(1, (ProcessInfo.processInfo.systemUptime - begun) / least)
                progress = min(shown, box.value)
                percent = Int(progress * 100)
                sound.set(energy: 0.25 + 0.75 * progress)
                if tick < Int(progress * 10) { effect("tick\(tick)", gain: 0.8); tick += 1 }
                try? await Task.sleep(nanoseconds: 30_000_000)
            }
            do { try await work.value; finish() } catch { fail(error) }
        }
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
    }
    private func fail(_ error: any Error) {
        page = .failed((error as? SelfInstall.Failure)?.text(spec.language) ?? error.localizedDescription)
        frame.step = .welcome
        (progress, percent) = (0, 0)
        sound.set(energy: 0)
        effect("back")
        found = install.found()
    }
    func back() { effect("select"); page = .welcome; look() }

    /// The click and the entrance to the app: the music leaves, the window goes when the app is open, and the entrance
    /// ends by itself.
    func open() {
        guard !leaving else { return }
        leaving = true
        effect("open")
        sound.leave()
        guard !install.demo else { close(true); return }
        Task {
            do { try await install.open(); close(true) } catch { leaving = false; play(style); fail(error) }
        }
    }
    func quit() {
        guard page != .installing, !leaving else { return }
        leaving = true
        close(false)
    }

    /// A step as a still, for `StageInstaller.picture`.
    func pose(_ page: Page, progress: Double, arranging: Bool = false) {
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
