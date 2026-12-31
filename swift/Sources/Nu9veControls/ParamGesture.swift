import Foundation
import Nu9veFormat
import SwiftUI
#if os(macOS)
import AppKit
#endif

/// A command (including a menu key equivalent) must see a complete undo entry even if the wheel is still settling.
@MainActor @Observable
final class ParamEdit {
    private(set) var isOpen = false
    @ObservationIgnored private var end: (() -> Void)?

    #if os(macOS)
    private static let active = NSHashTable<ParamEdit>.weakObjects()
    private static let monitor = NSEvent.addLocalMonitorForEvents(matching: [.flagsChanged, .keyDown]) { event in
        if event.modifierFlags.contains(.command) {
            MainActor.assumeIsolated { finishBeforeCommand() }
        }
        return event
    }

    static func finishBeforeCommand() {
        for edit in active.allObjects { edit.finish() }
    }
    #endif

    func begin(_ editing: ((Bool) -> Void)?, release: @escaping () -> Void) {
        guard !isOpen else { return }
        isOpen = true
        end = { release(); editing?(false) }
        #if os(macOS)
        _ = Self.monitor
        Self.active.add(self)
        #endif
        editing?(true)
    }

    func finish() {
        guard isOpen else { return }
        #if os(macOS)
        Self.active.remove(self)
        #endif
        isOpen = false
        let close = end
        end = nil
        close?()
    }
}

// nu9ve-controls-v1 §3.2: one handling for every control of a number. A gesture (a drag, a run of keys or of the
// wheel, a value typed) opens once and closes once, so the app makes one undo entry of it.

/// Opens and closes the gesture and writes the value. Without interface: a control tells it what the person did.
///
/// `editing(true)` comes before the first change of a gesture and `editing(false)` after the last. A gesture that
/// changes nothing calls neither: pressing Home on the default leaves no undo entry.
@MainActor @Observable
public final class ParamGesture {
    @ObservationIgnored private var spec: ParamSpec?
    @ObservationIgnored private var value: Double = 0
    @ObservationIgnored private var write: (Double) -> Void = { _ in }
    @ObservationIgnored private var editing: ((Bool) -> Void)?
    @ObservationIgnored private var drag: ParamDrag?
    /// A gesture that already changed something is under way.
    public var isOpen: Bool { edit.isOpen }
    private let edit = ParamEdit()
    /// Grows each time the value reaches or passes its default, or reaches an end: a control plays one haptic notch.
    public private(set) var notches = 0

    public init() {}

    /// What the control shows now; called from its `body`.
    public func update(_ spec: ParamSpec, value: Double, write: @escaping (Double) -> Void, editing: ((Bool) -> Void)?) {
        self.spec = spec
        self.value = value
        self.write = write
        self.editing = editing
    }

    public var isDragging: Bool { drag != nil }

    /// The thumb was taken where it is, or the track was pressed at `position` (0…1).
    public func grab(at position: Double? = nil) {
        guard let spec else { return }
        guard let position else { drag = ParamDrag(spec, from: value); return }
        let start = ParamDrag(spec, at: position)
        drag = start
        put(start.value)
    }

    /// The pointer moved `travel` of the track since the last time.
    public func drag(by travel: Double, fine: Bool) {
        guard let next = drag?.move(by: travel, fine: fine) else { return }
        put(next)
    }

    /// Steps with the keys or the wheel; the gesture stays open until `finish()`.
    public func step(_ kind: ParamStep, count: Int) {
        guard let spec, count != 0 else { return }
        put(spec.stepped(value, kind, count: count))
    }

    /// To the end of the range (End).
    public func toMaximum() { if let spec { put(spec.max) } }

    /// To a point of the track, as a gesture of its own: a click.
    public func jump(to position: Double) {
        grab(at: position)
        finish()
    }

    /// Back to the default, as a gesture of its own.
    public func reset() {
        guard let spec else { return }
        finish()
        put(spec.defaultValue)
        finish()
    }

    /// A value typed or said by VoiceOver, as a gesture of its own.
    public func set(_ next: Double) {
        guard let spec else { return }
        finish()
        put(spec.taken(next))
        finish()
    }

    /// The person let go.
    public func finish() {
        drag = nil
        edit.finish()
    }

    private func put(_ next: Double) {
        guard let spec, next != value else { return }
        edit.begin(editing) { [weak self] in self?.drag = nil }
        let last = value
        value = next
        let passed = (last - spec.defaultValue) * (next - spec.defaultValue) < 0
        if passed || next == spec.defaultValue || next == spec.min || next == spec.max { notches += 1 }
        write(next)
    }
}
