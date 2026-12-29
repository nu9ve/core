import Nu9veFormat
import Nu9vePeriod
import Nu9veTheme
import SwiftUI
#if os(macOS)
import AppKit
#endif

/// The slider of a declared value (nu9ve-controls-v1 §3), horizontal, drawn by the skin: the track in `line`, what
/// goes from `origin` to the value in `accent` and the thumb in `raised`.
///
/// It is drawn, not the system's, because the system's cannot start its fill at `origin`, refine with ⌥ or reset.
/// Drag, ⌥ to refine, a click on the track, the arrows with the focus (⌥ fine, ⇧ large, Page Up and Page Down), Home
/// or a double click to reset, End for the maximum, and the wheel once the pointer has rested on it.
///
/// `value` changes live. `editing(true)` comes before the first change of a gesture and `editing(false)` after the
/// last: save there, and make there the one undo entry.
///
/// Used with the pointer, on a Mac it gives the keyboard back to who had it, so a text half written goes on. Reached
/// with Tab, it keeps the arrows until it is left.
///
/// ```swift
/// Nu9veSlider(value: $gain, spec: gainSpec) { editing in if !editing { model.commit("Deshacer Ganancia") } }
/// ```
public struct Nu9veSlider: View {
    @Binding var value: Double
    let spec: ParamSpec
    let editing: ((Bool) -> Void)?
    @State private var gesture = ParamGesture()
    @State private var travelled: CGFloat = 0
    @FocusState private var focused: Bool
    @Environment(\.skinControls) private var colors
    @Environment(\.isEnabled) private var enabled
    @Environment(\.locale) private var locale

    public init(value: Binding<Double>, spec: ParamSpec, editing: ((Bool) -> Void)? = nil) {
        _value = value
        self.spec = spec
        self.editing = editing
    }

    static let thumb = CGSize(width: 12, height: 18)
    static let trackHeight: CGFloat = 5

    public var body: some View {
        let _ = gesture.update(spec, value: value, write: { value = $0 }, editing: editing)
        let words = spec.text(value, decimalSeparator: locale.decimalSeparator ?? ",")
        let start = spec.text(spec.defaultValue, decimalSeparator: locale.decimalSeparator ?? ",")
        GeometryReader { room in
            let travel = max(1, room.size.width - Self.thumb.width)
            let x = Self.thumb.width / 2 + spec.position(of: value) * travel
            track(room.size, x: x, zero: spec.origin <= spec.min ? 0 : Self.thumb.width / 2 + spec.position(of: spec.origin) * travel)
                .contentShape(Rectangle())
                .gesture(DragGesture(minimumDistance: 1).onChanged { drag in
                    if !gesture.isDragging {
                        travelled = 0
                        // Taken by the thumb it moves from where it is; anywhere else the thumb comes to the pointer first.
                        let away = abs(drag.startLocation.x - x) > Self.thumb.width / 2 + 3
                        gesture.grab(at: away ? (drag.startLocation.x - Self.thumb.width / 2) / travel : nil)
                    }
                    gesture.drag(by: (drag.translation.width - travelled) / travel, fine: Self.isFine)
                    travelled = drag.translation.width
                }.onEnded { _ in gesture.finish() })
                .gesture(TapGesture(count: 2).onEnded { gesture.reset() }
                    .exclusively(before: SpatialTapGesture().onEnded { tap in
                        if abs(tap.location.x - x) > Self.thumb.width / 2 {
                            gesture.jump(to: (tap.location.x - Self.thumb.width / 2) / travel)
                        }
                    }))
        }
        .frame(minWidth: 40)
        .frame(height: Self.thumb.height + 4)
        .compositingGroup()
        .opacity(enabled ? 1 : 0.4)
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
        .contextMenu { Button("Restablecer a \(start)") { gesture.reset() }.disabled(spec.isDefault(value)) }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(LocalizedStringKey(spec.label)))
        .accessibilityValue(Text(verbatim: words))
        .accessibilityAdjustableAction { direction in
            gesture.step(.normal, count: direction == .increment ? 1 : -1)
            gesture.finish()
        }
        .accessibilityAction(named: Text("Restablecer a \(start)")) { gesture.reset() }
    }

    private func track(_ size: CGSize, x: CGFloat, zero: CGFloat) -> some View {
        let c = colors, mid = size.height / 2
        let square = c.controlRadius < 2
        let groove = RoundedRectangle(cornerRadius: square ? 0 : Self.trackHeight / 2)
        let cap = RoundedRectangle(cornerRadius: square ? 0 : min(c.controlRadius, 4), style: .continuous)
        return ZStack(alignment: .topLeading) {
            groove.fill(c.line).frame(width: size.width, height: Self.trackHeight).position(x: size.width / 2, y: mid)
            Rectangle().fill(c.accent).frame(width: abs(x - zero), height: Self.trackHeight)
                .position(x: (x + zero) / 2, y: mid)
                .mask { groove.frame(width: size.width, height: Self.trackHeight).position(x: size.width / 2, y: mid) }
            if zero > 0 {
                Rectangle().fill(c.muted).frame(width: 1, height: Self.trackHeight + 6).position(x: zero, y: mid)
            }
            Group {
                if c.skin == .win9x {
                    Rectangle().fill(c.canvas).overlay(Win9xBevel(isRaised: true, palette: c.bevel))
                } else {
                    cap.fill(c.raised).overlay(cap.strokeBorder(c.skin == .classicMac ? c.ink : c.line, lineWidth: 1))
                }
            }
            // `raised` barely shows on a dark canvas: the mark in the middle says where the thumb is.
            .overlay { Rectangle().fill(c.ink).frame(width: 1.5, height: Self.thumb.height / 2) }
            .overlay { if focused { cap.inset(by: -2.5).stroke(c.accentText, lineWidth: 2) } }
            .frame(width: Self.thumb.width, height: Self.thumb.height)
            .position(x: x, y: mid)
        }
        .accessibilityHidden(true)
    }

    private func press(_ press: KeyPress) -> KeyPress.Result {
        if press.phase == .up { gesture.finish(); return .ignored }
        guard enabled, press.modifiers.isDisjoint(with: [.command, .control]) else { return .ignored }
        guard let move = ParamKey(press.key) else { return .ignored }
        switch move {
        case .step(let kind, let count):
            gesture.step(press.modifiers.contains(.option) ? .fine : press.modifiers.contains(.shift) ? .large : kind, count: count)
        case .reset: gesture.reset()
        case .maximum: gesture.toMaximum()
        }
        return .handled
    }

    private static var isFine: Bool {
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
