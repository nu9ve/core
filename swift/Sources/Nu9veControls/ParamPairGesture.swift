import Nu9veFormat
import SwiftUI

/// Two axes of a pad. Each uses its own range, steps and scale. Both are written together in one undo gesture.
/// Positive Y raises the second value. The view converts its own coordinates to fractions of travel.
@MainActor @Observable
public final class ParamPairGesture {
    private let edit = ParamEdit()
    @ObservationIgnored private var axes: (ParamSpec, ParamSpec)?
    @ObservationIgnored private var drag: (ParamDrag, ParamDrag)?
    @ObservationIgnored private var values = (0.0, 0.0)
    @ObservationIgnored private var write: (Double, Double) -> Void = { _, _ in }
    @ObservationIgnored private var editing: ((Bool) -> Void)?

    public init() {}
    public var isOpen: Bool { edit.isOpen }
    public var isDragging: Bool { drag != nil }

    public func update(x: ParamSpec, y: ParamSpec, values: (Double, Double),
                       write: @escaping (Double, Double) -> Void, editing: ((Bool) -> Void)? = nil) {
        self.axes = (x, y)
        self.values = values
        self.write = write
        self.editing = editing
    }

    public func grab() {
        guard let (x, y) = axes else { return }
        drag = (ParamDrag(x, from: values.0), ParamDrag(y, from: values.1))
    }

    public func drag(dx: Double, dy: Double, fine: Bool = false) {
        guard var (x, y) = drag else { return }
        let a = dx == 0 ? values.0 : x.move(by: dx, fine: fine)
        let b = dy == 0 ? values.1 : y.move(by: dy, fine: fine)
        drag = (x, y)
        put(a, b)
    }

    public func step(_ kind: ParamStep, x: Int, y: Int) {
        guard let axes else { return }
        put(x == 0 ? values.0 : axes.0.stepped(values.0, kind, count: x),
            y == 0 ? values.1 : axes.1.stepped(values.1, kind, count: y))
    }

    public func set(x: Double, y: Double) {
        guard let axes, x.isFinite, y.isFinite else { return }
        finish()
        put(axes.0.taken(x), axes.1.taken(y))
        finish()
    }

    public func reset() {
        guard let axes else { return }
        set(x: axes.0.defaultValue, y: axes.1.defaultValue)
    }

    public func finish() {
        drag = nil
        edit.finish()
    }

    private func put(_ x: Double, _ y: Double) {
        guard values != (x, y) else { return }
        edit.begin(editing) { [weak self] in self?.drag = nil }
        values = (x, y)
        write(x, y)
    }
}
