#if os(macOS)
import SwiftUI

/// Where a hand touches the drawing: the pads of a style and its record, over the scene and under the page. Nobody sees
/// it and VoiceOver skips it: nothing of an install depends on it.
struct StageHand: NSViewRepresentable {
    let model: StageModel, style: StageStyle, scale: Double

    func makeNSView(context: Context) -> StageHandView { StageHandView() }
    func updateNSView(_ view: StageHandView, context: Context) {
        view.taken = { [weak model] in model?.grab(at: $0) }
        view.moved = { [weak model] in model?.drag(at: $0) }
        view.left = { [weak model] in model?.letGo() }
        view.place(style.pads + (style.record?.strips() ?? []), scale)
    }
}

/// It is not there itself, only its parts are: the window goes on moving from everything else.
final class StageHandView: NSView {
    var taken: (CGPoint) -> Void = { _ in }, moved: (CGPoint) -> Void = { _ in }, left: () -> Void = {}
    private var parts: [CGRect] = [], scale = 1.0, down = false

    override var isFlipped: Bool { true }
    override func isAccessibilityElement() -> Bool { false }
    override func hitTest(_ point: NSPoint) -> NSView? {
        let hit = super.hitTest(point)
        return hit === self ? nil : hit
    }

    func place(_ parts: [CGRect], _ scale: Double) {
        guard parts != self.parts || scale != self.scale else { return }
        (self.parts, self.scale) = (parts, scale)
        leave()
        subviews = parts.map { StagePadView(frame: $0) }
    }

    func press(_ event: NSEvent) { down = true; taken(place(event)) }
    func follow(_ event: NSEvent) { if down { moved(place(event)) } }
    func leave() { if down { down = false; left() } }
    override func viewWillMove(toWindow window: NSWindow?) { if window == nil { leave() } }

    /// In the units of the drawing, which fills the window.
    private func place(_ event: NSEvent) -> CGPoint {
        CGPoint(x: event.locationInWindow.x / scale, y: ((window?.frame.height ?? 0) - event.locationInWindow.y) / scale)
    }
}

/// A part of the drawing to press. The window moves with its background, and this part of it must not.
final class StagePadView: NSView {
    private var hand: StageHandView? { superview as? StageHandView }
    override var mouseDownCanMoveWindow: Bool { false }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func isAccessibilityElement() -> Bool { false }
    override func resetCursorRects() { addCursorRect(bounds, cursor: .pointingHand) }
    override func mouseDown(with event: NSEvent) { hand?.press(event) }
    override func mouseDragged(with event: NSEvent) { hand?.follow(event) }
    override func mouseUp(with event: NSEvent) { hand?.leave() }
}
#endif
