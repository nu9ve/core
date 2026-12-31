#if os(macOS)
import CoreGraphics
import Foundation

/// The part of a scene that turns like a record and a hand can grab: a ring of the drawing around `x`, `y`, from `inner`
/// to `outer`. A style gives it in `StageStyle.record` and its scene paints from `StageFrame.turn`.
public struct StageRecord: Sendable {
    public var x: Double, y: Double, inner: Double, outer: Double
    /// Turns per second at which a hand hears the music at its own speed: 33⅓ rpm.
    public var full: Double
    /// Use the eased fraction of the install instead of the slower energy of the scene.
    public var followsProgress = false
    /// Turns per second of its motor for the selected input.
    public var speed: @Sendable (_ drive: Double) -> Double

    public init(x: Double, y: Double, inner: Double, outer: Double, full: Double = 100 / 180, followsProgress: Bool = false, speed: @escaping @Sendable (_ drive: Double) -> Double) {
        self.followsProgress = followsProgress
        (self.x, self.y, self.inner, self.outer, self.full, self.speed) = (x, y, inner, outer, full, speed)
    }

    func has(_ at: CGPoint) -> Bool { (inner..<outer).contains(hypot(at.x - x, at.y - y)) }
    /// Where a hand is around the centre, in turns 0…1.
    func angle(_ at: CGPoint) -> Double { atan2(at.y - y, at.x - x) / (2 * .pi) + 0.5 }
    /// The ring in rectangles as high as `step`: what AppKit understands as a place that does not drag the window.
    func strips(_ step: Double = 8) -> [CGRect] {
        stride(from: y - outer, to: y + outer, by: step).flatMap { top -> [CGRect] in
            let far = abs(top + step / 2 - y), wide = (max(0, outer * outer - far * far)).squareRoot()
            guard wide > 1 else { return [] }
            guard far < inner else { return [CGRect(x: x - wide, y: top, width: wide * 2, height: step)] }
            let hole = (inner * inner - far * far).squareRoot()
            return [CGRect(x: x - wide, y: top, width: wide - hole, height: step), CGRect(x: x + hole, y: top, width: wide - hole, height: step)]
        }
    }
}

/// A record on its motor, and the hand on it: a touch stops it or starts it, holding it brakes it and dragging it moves
/// it, with the music at the speed of the hand. It only plays: nothing of an install depends on it. The same numbers as
/// `StagePlatter` in windows/Nu9ve.Stage.
struct StagePlatter {
    /// A touch shorter than this, that moved less than `still` turns, stops or starts the record.
    private static let touch = 0.3, still = 0.012
    /// How fast the music can go under a hand, forwards and back.
    private static let fastest = 4.0

    private var at = 0.0, moved = 0.0, travelled = 0.0, seconds = 0.0
    /// Where the record is, in turns, 0…1; turns per second, and the speed of the music: 1 its own, 0 stopped. Both
    /// back in negative.
    private(set) var turn = 0.0, speed = 0.0, rate = 1.0
    private(set) var held = false
    /// The person stopped it; a touch, or `start`, lets it go on.
    private(set) var stopped = false

    mutating func start() { stopped = false }

    /// `angle`: where the hand is around the centre, in turns; any whole number of turns is the same place.
    mutating func grab(_ angle: Double) { (held, at, moved, travelled, seconds) = (true, angle, 0, 0, 0) }

    mutating func drag(_ angle: Double) {
        guard held else { return }
        // The short way around: a hand does not cross half a turn between two events.
        var step = angle - at
        step -= step.rounded()
        at = angle
        moved += step
        travelled += abs(step)
    }

    /// The hand leaves. True when it was only a touch, which stops the record or starts it.
    @discardableResult mutating func release() -> Bool {
        guard held else { return false }
        held = false
        turn = Self.wrap(turn + moved)
        moved = 0
        guard seconds <= Self.touch, travelled <= Self.still else { return false }
        stopped.toggle()
        return true
    }

    /// One frame of `delta` seconds. `motor`: turns per second now, 0 when it is off. `full`: `StageRecord.full`.
    mutating func tick(_ delta: Double, motor: Double, full: Double) {
        guard delta > 0 else { return }
        if held {
            seconds += delta
            speed = StagePace.ease(speed, moved / delta, delta, 0.025)
            rate = min(Self.fastest, max(-Self.fastest, StagePace.ease(rate, moved / delta / full, delta, 0.025)))
            turn = Self.wrap(turn + moved)
            moved = 0
            return
        }
        // The motor takes it back from the speed the hand left it with. Stopping is slower than starting, as with a brake.
        let goal = stopped ? 0 : motor
        speed = StagePace.ease(speed, goal, delta, goal == 0 ? 0.35 : 0.25)
        rate = StagePace.ease(rate, stopped ? 0 : 1, delta, stopped ? 0.3 : 0.2)
        if abs(rate - 1) < 0.002 { rate = 1 }
        if abs(rate) < 0.002 { rate = 0 }
        turn = Self.wrap(turn + speed * delta)
    }

    private static func wrap(_ turn: Double) -> Double { turn - turn.rounded(.down) }
}
#endif
