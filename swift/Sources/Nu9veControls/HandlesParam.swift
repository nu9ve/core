import Nu9veFormat
import SwiftUI
#if os(macOS)
import AppKit
#endif

// nu9ve-controls-v1 §3.2 and §10: what the slider and the knob share once drawn. Each one adds only its drag.

extension EnvironmentValues {
    @Entry var paramReturnFocus: (@MainActor () -> Void)?
}

extension View {
    /// Where Escape moves focus from a parameter, for example back to the document canvas.
    public func onParamEscape(_ restore: @escaping @MainActor () -> Void) -> some View {
        environment(\.paramReturnFocus, restore)
    }

    /// The common handling around a control of one value that the app draws, such as a fader: the focus and its keys, the
    /// wheel, the reset menu, the haptic notch and VoiceOver. The drag is the control's own, with `gesture.grab`, `drag`
    /// and `finish`, and `focused` is there to draw the focus.
    ///
    /// ```swift
    /// let _ = gesture.update(spec, value: level, write: { level = $0 }, editing: editing)
    /// Rail(level).gesture(…).handlesParam(gesture, spec: spec, value: level, focused: $focused)
    /// ```
    public func handlesParam(_ gesture: ParamGesture, spec: ParamSpec, value: Double, text: ParamText? = nil,
                             focused: FocusState<Bool>.Binding) -> some View {
        modifier(HandlesParam(gesture: gesture, spec: spec, value: value, text: text, focused: focused))
    }
}

/// The focus and its keys, the wheel, the reset menu, the haptic notch and VoiceOver of a control of one value.
struct HandlesParam: ViewModifier {
    let gesture: ParamGesture
    let spec: ParamSpec
    let value: Double
    var text: ParamText?
    @FocusState.Binding var focused: Bool
    @Environment(\.isEnabled) private var enabled
    @Environment(\.locale) private var locale
    @Environment(\.paramReturnFocus) private var restore
    @State private var entering = false
    @State private var draft = ""
    @FocusState private var typing: Bool

    func body(content: Content) -> some View {
        let words = spec.text(value, as: text, decimalSeparator: locale.decimalSeparator ?? ",")
        let start = spec.text(spec.defaultValue, as: text, decimalSeparator: locale.decimalSeparator ?? ",")
        content
            .focusable(enabled)
            .focused($focused)
            .focusEffectDisabled()
            .onKeyPress(phases: .all, action: press)
            .onChange(of: focused) { _, now in if !now, !gesture.isDragging { gesture.finish() } }
            .onDisappear { gesture.finish() }
            // Turned off halfway, it still ends.
            .onChange(of: enabled) { _, now in if !now { gesture.finish() } }
            .modifier(WheelOnRest(gesture: gesture, enabled: enabled))
            .modifier(GivesKeyboardBack(focused: $focused))
            .sensoryFeedback(.alignment, trigger: gesture.notches)
            .contextMenu {
                Button("Escribir valor…") { enter(words) }
                Button("Restablecer a \(start)") { gesture.reset() }.disabled(spec.isDefault(value))
            }
            .popover(isPresented: $entering) {
                TextField(LocalizedStringKey(spec.label), text: $draft)
                    .frame(width: 120).padding().focused($typing)
                    .onAppear { typing = true }
                    .onSubmit {
                        if enabled, draft != words, let next = spec.parsed(draft, as: text) { gesture.set(next) }
                        entering = false
                    }
                    .onKeyPress(.escape) { entering = false; return .handled }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(LocalizedStringKey(spec.label)))
            .accessibilityValue(Text(verbatim: words))
            .accessibilityAdjustableAction { direction in
                gesture.step(.normal, count: direction == .increment ? 1 : -1)
                gesture.finish()
            }
            .accessibilityAction(named: Text("Restablecer a \(start)")) { gesture.reset() }
    }

    private func enter(_ words: String) {
        gesture.finish()
        draft = words
        entering = true
    }

    private func press(_ press: KeyPress) -> KeyPress.Result {
        guard enabled, !entering else { return .ignored }
        if press.phase == .up {
            if ParamKey(press.key) != nil && !gesture.isDragging { gesture.finish() }
            return .ignored
        }
        if press.modifiers.isDisjoint(with: [.command, .control, .option, .shift]) {
            if press.key == .escape {
                gesture.finish()
                focused = false
                restore?()
                return .handled
            }
            if press.key == .return {
                enter(spec.text(value, as: text, decimalSeparator: locale.decimalSeparator ?? ","))
                return .handled
            }
        }
        return gesture.press(press.key, press.modifiers) ? .handled : .ignored
    }
}

extension ParamGesture {
    /// A key with the focus on the control: whether it is one of the value's. With ⌘ or ⌃ it is a shortcut's.
    func press(_ key: KeyEquivalent, _ modifiers: EventModifiers) -> Bool {
        if modifiers.contains(.command) { finish(); return false }
        guard modifiers.isDisjoint(with: [.command, .control]), let move = ParamKey(key) else { return false }
        switch move {
        case .step(let kind, let count):
            step(modifiers.contains(.option) ? .fine : modifiers.contains(.shift) ? .large : kind, count: count)
        case .reset: reset()
        case .maximum: toMaximum()
        }
        return true
    }

    /// Whether ⌥ is down: a drag goes a tenth as far.
    public static var isFine: Bool {
        #if os(macOS)
        NSEvent.modifierFlags.contains(.option)
        #else
        false
        #endif
    }
}

/// What a key does to a value with the focus on its control (§3.2).
enum ParamKey: Equatable {
    case step(ParamStep, Int), reset, maximum

    init?(_ key: KeyEquivalent) {
        switch key {
        case .rightArrow, .upArrow: self = .step(.normal, 1)
        case .leftArrow, .downArrow: self = .step(.normal, -1)
        case .pageUp: self = .step(.large, 1)
        case .pageDown: self = .step(.large, -1)
        case .home: self = .reset
        case .end: self = .maximum
        default: return nil
        }
    }
}

/// Whose a turn of the wheel is, and how many steps it makes. Without this a page that scrolls would change every
/// value that passes under the pointer: a control only takes a turn that starts after the pointer rested on it.
struct WheelTurn: Equatable {
    /// How long the pointer has to be over the control before the turn.
    static let rest = 0.35
    /// Without events this long, the next one starts another turn.
    static let pause = 0.25
    /// What a trackpad scrolls for one step.
    static let points = 8.0

    private var last = -Double.infinity
    private var mine = false
    private var travel = 0.0

    /// Whether this event, at `now`, is the control's. `over`: since when the pointer is on it.
    mutating func takes(now: Double, over: Double?) -> Bool {
        if now - last > Self.pause {
            mine = over.map { now - $0 >= Self.rest } ?? false
            travel = 0
        }
        last = now
        return mine
    }

    /// The steps of a movement: one per notch of a wheel, one per `points` of a trackpad.
    mutating func steps(_ delta: Double, precise: Bool) -> Int {
        guard delta.isFinite, delta != 0 else { return 0 }
        guard precise else { return delta > 0 ? 1 : -1 }
        travel += delta / Self.points
        let whole = travel.rounded(.towardZero)
        travel -= whole
        return Int(max(-100, min(100, whole)))
    }
}

/// The wheel over a control that the pointer rests on; elsewhere the page scrolls as always.
private struct WheelOnRest: ViewModifier {
    let gesture: ParamGesture
    let enabled: Bool
    #if os(macOS)
    @State private var watcher = WheelWatcher()

    func body(content: Content) -> some View {
        content
            .onHover { inside in inside && enabled ? watcher.enter(gesture) : watcher.leave() }
            .onChange(of: enabled) { _, now in if !now { watcher.leave() } }
            .onDisappear { watcher.leave() }
    }
    #else
    func body(content: Content) -> some View { content }
    #endif
}

#if os(macOS)
@MainActor private final class WheelWatcher {
    private var monitor: Any?
    private var turn = WheelTurn()
    private var since = 0.0
    private var closing: Task<Void, Never>?
    private weak var gesture: ParamGesture?

    func enter(_ gesture: ParamGesture) {
        self.gesture = gesture
        since = ProcessInfo.processInfo.systemUptime
        guard monitor == nil else { return }
        monitor = NSEvent.addLocalMonitorForEvents(matching: .scrollWheel) { [weak self] event in
            MainActor.assumeIsolated { self?.took(event) ?? false } ? nil : event
        }
    }

    func leave() {
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
        turn = WheelTurn()
        close()
    }

    private func close() {
        closing?.cancel()
        closing = nil
        if let gesture, !gesture.isDragging { gesture.finish() }
    }

    private func took(_ event: NSEvent) -> Bool {
        guard let gesture, !gesture.isDragging, event.modifierFlags.isDisjoint(with: [.command, .control]),
              turn.takes(now: event.timestamp, over: since) else { return false }
        // The inertia neither moves the value nor scrolls the page.
        guard event.momentumPhase.isEmpty else { return true }
        // Away from the person raises it, whichever way the system scrolls.
        let vertical = abs(event.scrollingDeltaY) >= abs(event.scrollingDeltaX)
        var delta = vertical ? event.scrollingDeltaY : -event.scrollingDeltaX
        if event.isDirectionInvertedFromDevice { delta = -delta }
        gesture.step(event.modifierFlags.contains(.option) ? .fine : .normal,
                     count: turn.steps(delta, precise: event.hasPreciseScrollingDeltas))
        closing?.cancel()
        closing = Task { [weak self] in
            try? await Task.sleep(for: .seconds(WheelTurn.pause))
            if !Task.isCancelled { self?.close() }
        }
        return true
    }
}
#endif
