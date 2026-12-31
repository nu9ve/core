import Foundation

// nu9ve-controls-v1 §3.2: how a drag moves a declared value, the same on every platform. Pure; the C# side is
// Format/ParamDrag.cs, checked against data/ui-format-vectors-v1.json.

/// A drag of one value in progress. The control says how much of its travel the pointer moved since the last time
/// (1 is the whole track) and whether ⌥ (Alt) is down; the drag gives the value.
///
/// A fine movement goes a tenth as far and reaches between the steps, unless the value has `wholeSteps`; a normal one
/// lands on them. Going past an end
/// is remembered, so the thumb waits there until the pointer comes back.
public struct ParamDrag: Sendable, Equatable {
    /// What a fine movement covers of a normal one.
    public static let fineRatio = 0.1

    public let spec: ParamSpec
    /// Where the drag is on the travel; outside 0…1 past an end.
    public private(set) var position: Double

    /// Starts where the value is: the thumb was taken.
    public init(_ spec: ParamSpec, from value: Double) {
        self.spec = spec
        position = spec.position(of: value)
    }

    /// Starts at a point of the travel: the track was pressed away from the thumb.
    public init(_ spec: ParamSpec, at position: Double) {
        self.spec = spec
        self.position = position.isFinite ? Swift.min(1, Swift.max(0, position)) : 0
    }

    /// The value now, on a step.
    public var value: Double { spec.snapped(spec.value(at: position)) }

    /// Moves and gives the new value.
    public mutating func move(by travel: Double, fine: Bool = false) -> Double {
        if travel.isFinite { position += travel * (fine ? Self.fineRatio : 1) }
        return fine && !spec.staysOnSteps ? spec.value(at: position) : value
    }
}
