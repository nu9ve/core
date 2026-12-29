import SwiftUI
#if os(macOS)
import AppKit
#endif

// A press on a control that takes the focus would leave a text half written without its keys, and an arrow pressed later
// would move the value. The system's slider never took them; ours gives them back when the pointer lets go.

struct GivesKeyboardBack: ViewModifier {
    @FocusState.Binding var focused: Bool

    #if os(macOS)
    func body(content: Content) -> some View {
        content.background { PressProbe(focused: focused) { focused = false }.accessibilityHidden(true) }
    }
    #else
    func body(content: Content) -> some View { content }
    #endif
}

#if os(macOS)
/// Who had the keyboard before a press on one of those controls. One for the app: a page may have many sliders.
@MainActor
final class KeyboardReturn {
    static let shared = KeyboardReturn()

    private let probes = NSHashTable<PressProbeView>.weakObjects()
    private var monitor: Any?
    private weak var pressed: PressProbeView?
    private var home: KeyboardHome?

    func add(_ probe: PressProbeView) {
        probes.add(probe)
        guard monitor == nil else { return }
        monitor = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .leftMouseUp]) { [weak self] event in
            MainActor.assumeIsolated {
                if event.type == .leftMouseDown { self?.press(in: event.window, at: event.locationInWindow) } else { self?.release() }
            }
            return event
        }
    }

    /// Before the control has the press.
    func press(in window: NSWindow?, at point: NSPoint) {
        pressed = nil
        home = nil
        guard let window, let probe = probes.allObjects.first(where: { $0.window === window && $0.holds(point) }),
              !probe.isFocused else { return }
        pressed = probe
        home = KeyboardHome(window)
    }

    /// Before the control has the release: it goes back once it had it.
    func release() {
        guard pressed != nil else { return }
        DispatchQueue.main.async { self.giveBack() }
    }

    func giveBack() {
        defer { pressed = nil; home = nil }
        // Not focused: the press was of something in front, or the app already moved the keyboard.
        guard let probe = pressed, probe.isFocused, let window = probe.window, let home else { return }
        let control = window.firstResponder
        home.restore()
        // Only when nobody else took it: SwiftUI lets go later, and would leave the text without it again.
        if window.firstResponder === control { probe.letGo() }
    }
}

/// Who had the keyboard in a window, to give it back as it was.
@MainActor
struct KeyboardHome {
    private weak var window: NSWindow?
    private weak var view: NSView?
    /// Of a text field: focused again it would select everything, and the next key would erase it.
    private var selection: NSRange?

    init(_ window: NSWindow) {
        self.window = window
        if let editor = window.firstResponder as? NSTextView, editor.isFieldEditor {
            view = editor.delegate as? NSView
            selection = editor.selectedRange()
        } else {
            view = window.firstResponder as? NSView
        }
    }

    func restore() {
        guard let window else { return }
        guard let view, view.window === window, !view.isHiddenOrHasHiddenAncestor else {
            window.makeFirstResponder(nil)
            return
        }
        window.makeFirstResponder(view)
        guard let selection, let editor = (view as? NSTextField)?.currentEditor() else { return }
        let length = (editor.string as NSString).length
        let start = min(selection.location, length)
        editor.selectedRange = NSRange(location: start, length: min(selection.length, length - start))
    }
}

/// Behind a control: which window it is in, where, and whether it has the focus.
final class PressProbeView: NSView {
    var isFocused = false
    var letGo: () -> Void = {}

    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    func holds(_ point: NSPoint) -> Bool {
        // `visibleRect` alone goes past a view that does not clip.
        !isHiddenOrHasHiddenAncestor && visibleRect.intersection(bounds).contains(convert(point, from: nil))
    }
}

private struct PressProbe: NSViewRepresentable {
    let focused: Bool
    let letGo: () -> Void

    func makeNSView(context: Context) -> PressProbeView {
        let view = PressProbeView()
        KeyboardReturn.shared.add(view)
        return view
    }

    func updateNSView(_ view: PressProbeView, context: Context) {
        view.isFocused = focused
        view.letGo = letGo
    }
}
#endif
