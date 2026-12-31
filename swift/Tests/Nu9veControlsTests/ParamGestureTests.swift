import Nu9veFormat
import SwiftUI
import Testing
@testable import Nu9veControls

// nu9ve-controls-v1 §3.2: what each gesture does to a value, and that each one opens and closes once.

@MainActor private final class Desk {
    var value: Double
    var log: [String] = []
    let gesture = ParamGesture()
    let spec: ParamSpec

    init(_ spec: ParamSpec, _ value: Double) {
        self.spec = spec
        self.value = value
        refresh()
    }

    /// What the control's `body` does after each change.
    func refresh() {
        gesture.update(spec, value: value, write: { [self] in value = $0; log.append("\($0)") },
                       editing: { [self] in log.append($0 ? "open" : "close") })
    }
}

private let gain = ParamSpec(id: "gain", label: "Ganancia", min: -24, max: 24, step: 0.5, defaultValue: 0, origin: 0, unit: "dB", fractionDigits: 1)

@MainActor @Test func aDragIsOneGestureHoweverManyMovements() {
    let desk = Desk(gain, 0)
    desk.gesture.grab()
    #expect(desk.log.isEmpty)
    desk.gesture.drag(by: 0.1, fine: false)
    desk.refresh()
    desk.gesture.drag(by: 0.1, fine: false)
    desk.gesture.drag(by: 0, fine: false)
    desk.gesture.finish()
    desk.gesture.finish()
    #expect(desk.log == ["open", "5.0", "9.5", "close"])
}

@MainActor @Test func aGestureThatChangesNothingSaysNothing() {
    let desk = Desk(gain, 0)
    desk.gesture.reset()
    desk.gesture.set(0)
    desk.gesture.grab()
    desk.gesture.finish()
    #expect(desk.log.isEmpty && desk.gesture.notches == 0)
    let top = Desk(gain, 24)
    top.gesture.step(.normal, count: 1)
    top.gesture.toMaximum()
    top.gesture.finish()
    #expect(top.log.isEmpty)
}

@MainActor @Test func aRunOfKeysIsOneGesture() {
    let desk = Desk(gain, 0)
    desk.gesture.step(.normal, count: 1)
    desk.gesture.step(.large, count: 1)
    desk.gesture.step(.fine, count: -1)
    #expect(desk.gesture.isOpen)
    desk.gesture.finish()
    #expect(desk.log.first == "open" && desk.log.last == "close" && desk.log.count == 5)
    #expect(abs(desk.value - 2.45) < 1e-9)
}

@MainActor @Test func resetClosesWhatWasOpenAndIsItsOwn() {
    let desk = Desk(gain, 6)
    desk.gesture.step(.normal, count: 1)
    desk.gesture.reset()
    #expect(desk.log == ["open", "6.5", "close", "open", "0.0", "close"])
}

@MainActor @Test func aClickOnTheTrackAndATypedValueAreGestures() {
    let desk = Desk(gain, 0)
    desk.gesture.jump(to: 1.7)
    #expect(desk.log == ["open", "24.0", "close"])
    desk.gesture.set(-99)
    #expect(desk.value == -24 && desk.log.suffix(3) == ["open", "-24.0", "close"])
}

@MainActor @Test func theDefaultAndTheEndsAreNotches() {
    let desk = Desk(gain, -0.5)
    var notches: [Int] = []
    // To the default, away from it, and to the end.
    for _ in 0..<2 { desk.gesture.step(.normal, count: 1); notches.append(desk.gesture.notches) }
    desk.gesture.toMaximum()
    notches.append(desk.gesture.notches)
    // Past the default without stopping on it.
    desk.gesture.set(-3)
    notches.append(desk.gesture.notches)
    #expect(notches == [1, 1, 2, 3])
}

@Test func keysOfAValue() {
    #expect(ParamKey(.rightArrow) == .step(.normal, 1) && ParamKey(.upArrow) == .step(.normal, 1))
    #expect(ParamKey(.leftArrow) == .step(.normal, -1) && ParamKey(.downArrow) == .step(.normal, -1))
    #expect(ParamKey(.pageUp) == .step(.large, 1) && ParamKey(.pageDown) == .step(.large, -1))
    #expect(ParamKey(.home) == .reset && ParamKey(.end) == .maximum)
    #expect(ParamKey(.space) == nil && ParamKey("a") == nil)
}

@Test func aPageThatScrollsNeverChangesAValue() {
    var turn = WheelTurn()
    let events: [(now: Double, over: Double?)] = [
        // The page was already moving when the control came under the pointer: it stays the page's until it stops.
        (10, nil), (10.1, 10.05), (10.3, 10.05),
        // The pointer arrived a moment ago.
        (11, 10.9),
        // It rested on it; the turn is the control's to its end.
        (12, 11.5), (12.2, 11.5)
    ]
    let taken = events.map { turn.takes(now: $0.now, over: $0.over) }
    #expect(taken == [false, false, false, false, true, true])
}

@Test func stepsOfTheWheel() {
    var turn = WheelTurn()
    let events: [(delta: Double, precise: Bool)] = [(3, false), (-0.1, false), (5, true), (5, true), (0, true), (.nan, false)]
    #expect(events.map { turn.steps($0.delta, precise: $0.precise) } == [1, -1, 0, 1, 0, 0])
}

#if os(macOS)
import AppKit
import Nu9vePeriod
import Nu9veTheme

@MainActor @Test func theRowDrawsInEverySkin() throws {
    let folder = ProcessInfo.processInfo.environment["NU9VE_CONTROLS_RENDER"]
    for skin in ThemeSkin.allCases {
        let roles = ThemeRoles(skin: skin, dark: false, base: ThemeColor(hex: "#2F78D6")!, era: .tinted)
        let colors = SkinControlColors(skin: skin, roles: roles)
        let view = VStack(alignment: .leading, spacing: 8) {
            Nu9veSliderRow(value: .constant(6.5), spec: gain)
            Nu9veSliderRow(value: .constant(0), spec: gain).disabled(true)
            Nu9veSegments("Modo", selection: .constant(1), options: [.init(0, "Claro", symbol: "sun.max"), .init(1, "Oscuro"), .init(2, "Sistema")])
        }
        .padding(14).frame(width: 420).background(colors.canvas).environment(\.skinControls, colors)
        let host = NSHostingView(rootView: view)
        host.frame = NSRect(origin: .zero, size: host.fittingSize)
        host.layoutSubtreeIfNeeded()
        let image = try #require(host.bitmapImageRepForCachingDisplay(in: host.bounds))
        host.cacheDisplay(in: host.bounds, to: image)
        #expect(host.fittingSize.width == 420 && host.fittingSize.height > 70, "\(skin)")
        if let folder { try image.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: folder).appendingPathComponent("controls-\(skin.rawValue).png")) }
    }
}
#endif

@MainActor @Test func aCommandClosesTheGestureWithoutTakingTheShortcut() {
    let desk = Desk(gain, 0)
    desk.gesture.step(.normal, count: 1)
    #expect(!desk.gesture.press("z", .command))
    #expect(!desk.gesture.isOpen)
    desk.gesture.finish()
    #expect(desk.log == ["open", "0.5", "close"])
}

@MainActor @Test func aPadChangesTwoAxesTogetherAndLeavesTheStillAxisAlone() {
    let pad = ParamPairGesture()
    var calls: [Bool] = []
    var writes: [(Double, Double)] = []
    var integer = gain
    integer.wholeSteps = true
    pad.update(x: gain, y: integer, values: (0.13, 0), write: { writes.append(($0, $1)) }, editing: { calls.append($0) })
    pad.grab()
    pad.drag(dx: 0, dy: 0)
    #expect(calls.isEmpty)
    pad.drag(dx: 0, dy: 0.1)
    #expect(writes.last?.0 == 0.13 && writes.last?.1 == 5)
    pad.drag(dx: 0.5, dy: 0.05, fine: true)
    #expect(writes.count == 2 && writes.last?.1 == 5)
    #if os(macOS)
    ParamEdit.finishBeforeCommand()
    #expect(!pad.isOpen && !pad.isDragging)
    pad.drag(dx: 0.1, dy: 0.1)
    #expect(writes.count == 2)
    #endif
    pad.finish()
    #expect(calls == [true, false])
    pad.set(x: 32, y: -1.1)
    #expect(writes.last?.0 == 24 && writes.last?.1 == -1)
    pad.reset()
    pad.reset()
    #expect(calls == [true, false, true, false, true, false])
}
