#if os(macOS)
import AppKit
@testable import Nu9veControls
import Nu9veFormat
import Nu9vePeriod
import Nu9veTheme
import SwiftUI
import Testing

private let pan = ParamSpec(id: "pan", label: "Paneo", min: -50, max: 50, step: 1, defaultValue: 0, origin: 0)
private let amount = ParamSpec(id: "amount", label: "Cantidad", min: 0, max: 1, step: 0.01, defaultValue: 0)
private let cut = ParamSpec(id: "cut", label: "Corte", min: 20, max: 20000, step: 0.01, defaultValue: 1000, scale: .log, unit: "Hz")

/// A dial of an app's own: a ring in the tint, a dot at the value, and a mark while it changes.
private struct DotStyle: Nu9veKnobStyle {
    func makeBody(_ knob: Nu9veKnobConfiguration) -> some View {
        Circle().stroke(knob.tint, lineWidth: 3).padding(2)
            .overlay { Circle().fill(knob.isChanging ? Color.red : knob.tint).frame(width: 6).offset(y: -8).rotationEffect(.degrees(270 * (knob.position - 0.5))) }
    }
}

@MainActor
@Suite("Knob", .serialized)
struct KnobTests {
    private let base = ThemeColor(0.2, 0.4, 0.9)

    @Test func upAndRightRaiseIt() {
        #expect(Nu9veKnob.covered(CGSize(width: 0, height: -160)) == 1)
        #expect(Nu9veKnob.covered(CGSize(width: 0, height: 80)) == -0.5)
        #expect(Nu9veKnob.covered(CGSize(width: 160, height: 0)) == 0.5)
        #expect(Nu9veKnob.covered(CGSize(width: -40, height: -20)) == 0)
    }

    @Test func theArcLeavesItsGapBelow() {
        #expect(KnobDial.angle(0) == -135 && KnobDial.angle(0.5) == 0 && KnobDial.angle(1) == 135)
    }

    /// The color of the ring at a position of the arc, on a dial of 100 pt.
    private func ring(_ image: NSBitmapImageRep, at position: Double) -> NSColor? {
        let angle = KnobDial.angle(position) * .pi / 180
        return image.colorAt(x: Int(50 + sin(angle) * 45), y: Int(50 - cos(angle) * 45))
    }

    private func dial(_ position: Double, origin: Double, skin: ThemeSkin) throws -> NSBitmapImageRep {
        let colors = SkinControlColors(skin: skin, roles: ThemeRoles(skin: skin, dark: false, base: base))
        let view = KnobDial(position: position, origin: origin, colors: colors).frame(width: 100, height: 100)
        return NSBitmapImageRep(cgImage: try #require(ImageRenderer(content: view).cgImage))
    }

    @Test func theLitPartGoesFromTheOriginToTheValue() throws {
        // Terminal's cells leave gaps on the sampled points; its shot shows them.
        for skin in ThemeSkin.allCases where skin != .terminal {
            let empty = try dial(0, origin: 0, skin: skin)
            func lit(_ image: NSBitmapImageRep, _ at: Double) -> Bool { ring(image, at: at) != ring(empty, at: at) }
            let fromStart = try dial(0.6, origin: 0, skin: skin)
            #expect(lit(fromStart, 0.1) && lit(fromStart, 0.57) && !lit(fromStart, 0.63), "\(skin)")
            let toTheLeft = try dial(0.2, origin: 0.5, skin: skin)
            #expect(!lit(toTheLeft, 0.1) && lit(toTheLeft, 0.23) && lit(toTheLeft, 0.45) && !lit(toTheLeft, 0.6), "\(skin)")
        }
    }

    private func picture(_ view: some View) throws -> Data {
        let host = NSHostingView(rootView: view)
        host.frame = NSRect(origin: .zero, size: host.fittingSize)
        host.layoutSubtreeIfNeeded()
        let image = try #require(host.bitmapImageRepForCachingDisplay(in: host.bounds))
        host.cacheDisplay(in: host.bounds, to: image)
        return try #require(image.representation(using: .png, properties: [:]))
    }

    @Test func theAppGivesTheColorAndTheDrawing() throws {
        let plain = try picture(Nu9veKnob(value: .constant(20), spec: pan))
        #expect(try picture(Nu9veKnob(value: .constant(20), spec: pan)) == plain)
        #expect(try picture(Nu9veKnob(value: .constant(20), spec: pan, tint: .orange)) != plain)
        let own = try picture(Nu9veKnob(value: .constant(20), spec: pan).nu9veKnobStyle(DotStyle()))
        #expect(own != plain)
        #expect(try picture(Nu9veKnob(value: .constant(-20), spec: pan).nu9veKnobStyle(DotStyle())) != own)
        #expect(try picture(Nu9veKnob(value: .constant(20), spec: pan, tint: .orange).nu9veKnobStyle(DotStyle())) != own)
    }

    @Test func aSmallColumnIsNarrower() {
        func size(_ column: some View) -> CGSize { NSHostingController(rootView: column).sizeThatFits(in: NSSize(width: 400, height: 400)) }
        let regular = size(Nu9veKnobColumn(value: .constant(0), spec: pan)), small = size(Nu9veKnobColumn(value: .constant(0), spec: pan).controlSize(.small))
        #expect(regular.width == 72 && small.width == 48 && small.height < regular.height)
        #expect(size(Nu9veKnobColumn(value: .constant(0), spec: pan, width: 44).controlSize(.small)).width == 44)
    }

    /// `NU9VE_CONTROL_SHOTS=<folder>` saves the knobs in every skin, light and dark.
    @Test func inEverySkin() throws {
        let folder = ProcessInfo.processInfo.environment["NU9VE_CONTROL_SHOTS"]
        for dark in [false, true] {
            let sheet = VStack(spacing: 0) {
                ForEach(ThemeSkin.allCases, id: \.self) { skin in
                    let colors = SkinControlColors(skin: skin, roles: ThemeRoles(skin: skin, dark: skin.forcedDark ?? dark, base: base))
                    HStack(alignment: .top, spacing: 12) {
                        Nu9veKnobColumn(value: .constant(-22), spec: pan)
                        Nu9veKnobColumn(value: .constant(0), spec: pan)
                        Nu9veKnobColumn(value: .constant(4200), spec: cut, diameter: 46)
                        Nu9veKnobColumn(value: .constant(4200), spec: cut).disabled(true)
                        Nu9veKnob(value: .constant(30), spec: pan, diameter: 24)
                        KnobDial(position: 0.7, origin: 0, focused: true, colors: colors).frame(width: 34, height: 34)
                        HStack(alignment: .top, spacing: 0) {
                            Nu9veKnobColumn(value: .constant(3), spec: pan, text: ParamText(unit: "st", signed: true), diameter: 30, tint: .orange)
                            Nu9veKnobColumn(value: .constant(0.4), spec: amount, text: ParamText(times: 100, unit: "%"), diameter: 30)
                            Nu9veKnobColumn(value: .constant(12), spec: pan, diameter: 30).nu9veKnobStyle(DotStyle())
                        }
                        .controlSize(.small)
                    }
                    .padding(12).frame(width: 600, alignment: .leading)
                    .background(colors.surface).environment(\.skinControls, colors)
                }
            }
            let host = NSHostingView(rootView: sheet)
            host.frame = NSRect(origin: .zero, size: host.fittingSize)
            host.layoutSubtreeIfNeeded()
            #expect(host.fittingSize.width == 600 && host.fittingSize.height > 400)
            guard let folder else { continue }
            let image = try #require(host.bitmapImageRepForCachingDisplay(in: host.bounds))
            host.cacheDisplay(in: host.bounds, to: image)
            try image.representation(using: .png, properties: [:])?
                .write(to: URL(fileURLWithPath: folder).appendingPathComponent("knob-\(dark ? "dark" : "light").png"))
        }
    }

    /// What the slider and the knob do with a key; the focus itself needs an app in front.
    @Test func theKeysOfAFocusedControl() {
        var value = 0.0, log: [Bool] = []
        let gesture = ParamGesture()
        gesture.update(pan, value: value, write: { value = $0 }, editing: { log.append($0) })
        func press(_ key: KeyEquivalent, _ modifiers: EventModifiers = []) -> Bool { gesture.press(key, modifiers) }
        #expect(press(.upArrow) && value == 1)
        #expect(press(.rightArrow, .shift) && value == 5)
        #expect(press(.downArrow, .option) && abs(value - 4.9) < 1e-9)
        #expect(press(.pageUp) && value == 9)
        gesture.finish()
        #expect(log == [true, false])
        #expect(press(.end) && value == 50 && press(.home) && value == 0)
        #expect(log == [true, false, true, false, true, false])
        #expect(!press(.upArrow, .command) && !press(.upArrow, .control) && !press("a") && value == 0)
    }
}
#endif
