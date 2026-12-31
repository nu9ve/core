#if os(macOS)
import AppKit
import SwiftUI

/// The whole app while it installs itself: one window without a frame, with the shape of the drawing. A click outside
/// the drawing goes to what is behind it. The app calls it first thing in its `main`:
///
///     if let install = SelfInstall.offered(app: "App", variable: "APP_INSTALLER") { StageInstaller.run(install, spec) }
@MainActor
public final class StageInstaller: NSObject, NSApplicationDelegate {
    private let model: StageModel
    private var window: NSWindow?

    private init(_ model: StageModel) { self.model = model }

    /// Shows the installer until the person closes it or opens the app. `silent` starts without sound; with VoiceOver
    /// it always does, so its voice is heard first.
    public static func run(_ install: SelfInstall, _ spec: StageSpec, silent: Bool = false) {
        let app = NSApplication.shared, work = NSWorkspace.shared
        let delegate = StageInstaller(StageModel(install: install, spec: spec, moves: !work.accessibilityDisplayShouldReduceMotion,
                                                 silent: silent || work.isVoiceOverEnabled))
        app.delegate = delegate
        app.setActivationPolicy(.regular)
        // Every position of a fast scratch, and not one for each frame.
        NSEvent.isMouseCoalescingEnabled = false
        withExtendedLifetime(delegate) { app.run() }
    }

    public func applicationDidFinishLaunching(_ notification: Notification) {
        guard model.painter != nil else { NSApp.terminate(nil); return }
        let size = model.spec.size, room = (NSScreen.main?.visibleFrame ?? .zero).size
        let scale = room.height > 0 ? min(1, room.height * 0.97 / size.height, room.width * 0.97 / size.width) : 1
        let window = StageWindow(contentRect: NSRect(x: 0, y: 0, width: size.width * scale, height: size.height * scale),
                                 styleMask: [.borderless, .miniaturizable], backing: .buffered, defer: false)
        window.title = model.windowTitle
        (window.isOpaque, window.backgroundColor, window.hasShadow) = (false, .clear, false)
        window.isMovableByWindowBackground = true
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView: StageView(model: model, scale: scale))
        window.center()
        model.close = { [weak self] in self?.leave(entering: $0) }
        (self.window, model.window) = (window, window)
        model.tell = { [weak window] text in
            guard let window else { return }
            NSAccessibility.post(element: window, notification: .announcementRequested,
                                 userInfo: [.announcement: text, .priority: NSAccessibilityPriorityLevel.high.rawValue])
        }
        follow(window)
        window.alphaValue = model.moves ? 0 : 1
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        if model.moves { NSAnimationContext.runAnimationGroup { $0.duration = 0.5; window.animator().alphaValue = 1 } }
        model.start()
    }

    /// What macOS says of the window and of the person's choices, now and when it changes.
    private func follow(_ window: NSWindow) {
        let model = model
        let contrast: @MainActor @Sendable () -> Void = {
            model.set(contrast: NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast, dark: NSApp.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua)
        }
        contrast()
        let center = NotificationCenter.default
        let rest: @MainActor @Sendable () -> Void = {
            model.rest(drawing: window.isMiniaturized || NSApp.isHidden || !window.occlusionState.contains(.visible), inDock: window.isMiniaturized || NSApp.isHidden)
        }
        for (name, object) in [(NSWindow.didChangeOcclusionStateNotification, window as Any?), (NSWindow.didMiniaturizeNotification, window), (NSWindow.didDeminiaturizeNotification, window),
                               (NSApplication.didHideNotification, nil), (NSApplication.didUnhideNotification, nil)] {
            center.addObserver(forName: name, object: object, queue: .main) { _ in MainActor.assumeIsolated { rest() } }
        }
        NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated { contrast() }
        }
        appearance = NSApp.observe(\.effectiveAppearance) { _, _ in Task { @MainActor in contrast() } }
    }
    private var appearance: NSKeyValueObservation?

    private func leave(entering: Bool) {
        let model = model, window = window
        if !entering { model.sound.turn(false) }
        let fade = model.moves && !model.departing
        if fade { NSAnimationContext.runAnimationGroup { $0.duration = 0.45; window?.animator().alphaValue = 0 } }
        Task {
            if fade { try? await Task.sleep(nanoseconds: 480_000_000) }
            if !model.departing { window?.orderOut(nil) }
            // A stalled audio device must not keep a window over the app.
            for _ in 0..<160 {
                guard entering, model.sound.playing, model.departing ? model.sound.entrance != nil : model.sound.busy else { break }
                try? await Task.sleep(nanoseconds: 25_000_000)
            }
            if model.departing { window?.orderOut(nil) }
            model.sound.stop()
            NSApp.terminate(nil)
        }
    }

    public func applicationWillTerminate(_ notification: Notification) {
        if model.page == .done { model.install.ejectAfterQuitting() }
    }

    public func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        // Cancelling an install says so on its page; the next time it closes.
        if model.page == .installing { model.cancel(); return .terminateCancel }
        return .terminateNow
    }

    // MARK: - Stills

    public enum Still: Sendable { case welcome, drag, installing(Double), done, cancelled, failed(String) }

    /// A step as a picture at twice its size, without opening a window: to look at a scene, or to compare it in a test.
    @available(macOS 13, *)
    public static func picture(_ install: SelfInstall, _ spec: StageSpec, _ still: Still, contrast: Bool = false) -> CGImage? {
        let model = StageModel(install: install, spec: spec, moves: false, silent: true)
        guard model.painter != nil else { return nil }
        model.set(contrast: contrast, dark: model.style.look.dark)
        switch still {
        case .welcome: model.pose(.welcome, progress: 0)
        case .drag: model.pose(.welcome, progress: 0, arranging: true)
        case .installing(let progress): model.pose(.installing, progress: progress)
        case .done: model.pose(.done, progress: 1)
        case .cancelled: model.pose(.cancelled, progress: 0)
        case .failed(let why): model.pose(.failed(why), progress: 0)
        }
        model.frame.advance(to: 0, goal: model.progress, sound: nil, moves: false)
        let renderer = ImageRenderer(content: StageView(model: model, scale: 1, still: true))
        renderer.scale = 2
        return renderer.cgImage
    }
}

private final class StageWindow: NSWindow {
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { true }
}
#endif
