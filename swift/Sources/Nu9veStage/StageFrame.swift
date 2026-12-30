#if os(macOS)
import Foundation

/// What a scene paints from, in each frame.
@MainActor
public final class StageFrame {
    public internal(set) var step = StageStep.welcome
    /// Seconds since the scene opened, and since the previous frame. Both still with Reducir movimiento.
    public private(set) var time = 0.0, delta = 0.0
    /// The install's real fraction, eased between two reports.
    public internal(set) var progress = 0.0
    /// How awake the scene is, 0…1: near 0 while it waits, up with `progress`, 1 when it ends.
    public private(set) var drive = StagePace.idle
    /// 0…1 at a beat of the music, falling after it.
    public internal(set) var beat = 0.0
    /// 1 when the install ends, and gone in an instant.
    public internal(set) var flash = 0.0
    /// The loudness now and the spectrum in 16 bands of half an octave, low to high, 0…1.
    public internal(set) var level = 0.0, bands = [Double](repeating: 0.1, count: 16)
    /// Seconds in this step.
    public private(set) var stepTime = 0.0
    /// Where the mouse is over the drawing, and where it pressed one of `StageStyle.pads`, in this frame only. Nil with
    /// Reducir movimiento.
    public internal(set) var pointer: CGPoint?
    public private(set) var press: CGPoint?
    /// The hand that pressed is still down: `pointer` follows it, also outside the window, until it lets go. A press
    /// shorter than a frame has `press` and never this, and `pointer` says where it ended.
    public private(set) var held = false
    /// Where the style's `StageRecord` is, in turns 0…1: with its motor, or under the person's hand. Its motor is off while
    /// the installer is silent, except when it installs.
    public internal(set) var turn = 0.0
    var pressed: CGPoint?, down = false
    var sounds: (_ effect: String, _ gain: Double) -> Void = { _, _ in }
    /// Sounds an effect of the style: `hover` is one of its variants, `hover0`, `hover1`…
    public func sound(_ effect: String, gain: Double = 1) { sounds(effect, gain) }
    /// False with Reducir movimiento: each step is a still.
    public private(set) var moves = true
    private var last: Double?, stepSeen = StageStep.welcome

    public init() {}

    /// Moves everything to `now`. Without movement, a still of the same step.
    func advance(to now: Double, goal: Double, sound: StageSound?, moves: Bool) {
        self.moves = moves
        let passed = min(0.1, max(0, now - (last ?? now)))
        last = now
        delta = moves ? passed : 0
        (press, pressed) = (moves ? pressed : nil, nil)
        held = moves && down
        if !moves { pointer = nil }
        time += delta
        if stepSeen != step { (stepSeen, stepTime) = (step, 0) }
        stepTime += passed
        progress = moves && goal > progress ? StagePace.ease(progress, goal, passed, 0.18) : goal
        drive = StagePace.ease(drive, StagePace.drive(step, progress), moves ? passed : 10, step == .done ? 0.35 : 1.2)
        beat *= exp(-passed * 7)
        flash = moves ? StagePace.ease(flash, 0, passed, 0.13) : 0
        if !moves || sound?.read(into: self, seconds: passed) != true {
            for i in bands.indices {
                bands[i] = StagePace.ease(bands[i], 0.1 + (moves ? 0.05 * sin(time * 1.4 + Double(i)) : 0), moves ? passed : 10, 0.3)
            }
            level = StagePace.ease(level, moves ? 0.22 + 0.1 * sin(time * 1.3) : 0.2, moves ? passed : 10, 0.3)
        }
        if !moves { beat = 0 }
    }
}
#endif
