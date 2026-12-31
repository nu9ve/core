import Nu9veFormat
import Nu9vePeriod
import Nu9veTheme
import SwiftUI

/// The knob of a declared value (nu9ve-controls-v1 §3), drawn by the skin: a 270° arc in `line`, what goes from
/// `origin` to the value in `accent`, and the body in `raised` with its pointer.
///
/// Drag up or right to raise it (sideways counts half), ⌥ to refine. The keys, the wheel, the reset, the undo entry and
/// VoiceOver are the slider's (`Nu9veSlider`): ↑ ↓ ← → with the focus, ⇧ large, ⌥ fine, Home and a double click to
/// reset, End for the maximum, and the wheel once the pointer has rested on it.
///
/// It is only the dial: the figure has to be in sight too, and `Nu9veKnobColumn` puts it under with the name.
///
/// ```swift
/// Nu9veKnob(value: $pan, spec: panSpec) { editing in if !editing { model.commit("Deshacer Paneo") } }
/// ```
public struct Nu9veKnob: View {
    @Binding var value: Double
    let spec: ParamSpec
    let diameter: CGFloat
    let editing: ((Bool) -> Void)?
    @State private var gesture = ParamGesture()
    @State private var travelled = 0.0
    @FocusState private var focused: Bool
    @Environment(\.skinControls) private var colors
    @Environment(\.isEnabled) private var enabled

    public init(value: Binding<Double>, spec: ParamSpec, diameter: CGFloat = 34, editing: ((Bool) -> Void)? = nil) {
        _value = value
        self.spec = spec
        self.diameter = diameter
        self.editing = editing
    }

    /// The points the pointer moves for the whole range, whatever the size of the knob.
    static let travel = 160.0

    /// How much of the range a drag has covered.
    static func covered(_ drag: CGSize) -> Double { (-drag.height + drag.width / 2) / travel }

    public var body: some View {
        let _ = gesture.update(spec, value: value, write: { value = $0 }, editing: editing)
        KnobDial(position: spec.position(of: value), origin: spec.position(of: spec.origin), focused: focused, colors: colors)
            .frame(width: diameter, height: diameter)
            .contentShape(Rectangle())
            .gesture(DragGesture(minimumDistance: 1).onChanged { drag in
                if !gesture.isDragging {
                    travelled = 0
                    gesture.grab()
                }
                let covered = Self.covered(drag.translation)
                gesture.drag(by: covered - travelled, fine: ParamGesture.isFine)
                travelled = covered
            }.onEnded { _ in gesture.finish() })
            .onTapGesture(count: 2) { gesture.reset() }
            .compositingGroup()
            .opacity(enabled ? 1 : 0.4)
            .modifier(HandlesParam(gesture: gesture, spec: spec, value: value, focused: $focused))
    }
}

/// A knob with its name and its figure under it, to stand in a row. The name is `spec.label`, a key the app translates;
/// a double click on it resets. The figure can be typed (`Nu9veNumberField`).
public struct Nu9veKnobColumn: View {
    @Binding var value: Double
    let spec: ParamSpec
    let diameter: CGFloat
    let width: CGFloat
    let editing: ((Bool) -> Void)?
    @Environment(\.skinControls) private var colors
    @Environment(\.isEnabled) private var enabled

    /// - Parameter width: the column, the same in every knob of a row.
    public init(value: Binding<Double>, spec: ParamSpec, diameter: CGFloat = 34, width: CGFloat = 72,
                editing: ((Bool) -> Void)? = nil) {
        _value = value
        self.spec = spec
        self.diameter = diameter
        self.width = width
        self.editing = editing
    }

    public var body: some View {
        VStack(spacing: 3) {
            Nu9veKnob(value: $value, spec: spec, diameter: diameter, editing: editing)
            Text(LocalizedStringKey(spec.label)).font(.caption).foregroundStyle(colors.muted)
                .lineLimit(2).multilineTextAlignment(.center)
                .opacity(enabled ? 1 : 0.4)
                .onTapGesture(count: 2) { reset() }
                .accessibilityHidden(true)
            Nu9veNumberField(value: $value, spec: spec, alignment: .center, editing: editing)
        }
        .frame(width: width)
    }

    private func reset() {
        guard enabled, !spec.isDefault(value) else { return }
        editing?(true)
        value = spec.defaultValue
        editing?(false)
    }
}

/// Only the drawing. Positions go from 0 to 1 over the arc.
struct KnobDial: View {
    var position: Double
    var origin: Double
    var focused = false
    var colors: SkinControlColors

    /// The arc starts at the lower left and leaves its gap below.
    nonisolated static let sweep = 270.0

    /// Degrees from straight up, clockwise.
    nonisolated static func angle(_ position: Double) -> Double { (position - 0.5) * sweep }

    private struct Arc: Shape {
        var from: Double
        var to: Double

        func path(in rect: CGRect) -> Path {
            Path { path in
                path.addArc(center: CGPoint(x: rect.midX, y: rect.midY), radius: min(rect.width, rect.height) / 2,
                            startAngle: .degrees(KnobDial.angle(from) - 90), endAngle: .degrees(KnobDial.angle(to) - 90), clockwise: false)
            }
        }
    }

    var body: some View {
        GeometryReader { room in
            let c = colors, side = min(room.size.width, room.size.height)
            let ring = max(2.5, side * 0.1), core = side - ring * 2 - 4
            let low = min(origin, position), high = max(origin, position)
            // Straight ends finish exactly at the value. Terminal's arc is cut in cells, and the lit part with it.
            let style = StrokeStyle(lineWidth: ring, dash: c.skin == .terminal ? [2, 1.5] : [])
            ZStack {
                Arc(from: 0, to: 1).stroke(c.line, style: style).padding(ring / 2)
                Arc(from: low, to: high).stroke(c.accent, lineWidth: ring).padding(ring / 2)
                    .mask { Arc(from: 0, to: 1).stroke(style: style).padding(ring / 2) }
                    .opacity(high > low ? 1 : 0)
                if origin > 0 {
                    Rectangle().fill(c.muted).frame(width: 1, height: ring + 1)
                        .offset(y: -(side - ring) / 2).rotationEffect(.degrees(Self.angle(origin)))
                }
                bodyOfKnob(core)
                Rectangle().fill(c.ink).frame(width: max(1.5, side * 0.05), height: core * 0.36)
                    .offset(y: -core * 0.28).rotationEffect(.degrees(Self.angle(position)))
            }
            .overlay { if focused { Circle().stroke(c.accentText, lineWidth: 2).padding(-3) } }
            .frame(width: side, height: side)
            .position(x: room.size.width / 2, y: room.size.height / 2)
        }
        .accessibilityHidden(true)
    }

    @ViewBuilder private func bodyOfKnob(_ size: CGFloat) -> some View {
        let c = colors
        Group {
            switch c.skin {
            case .classicMac:
                Circle().fill(c.raised).overlay(Circle().strokeBorder(c.ink, lineWidth: 1))
            case .win9x:
                // The era's round bevel: light from the upper left.
                Circle().fill(c.bevel.face)
                    .overlay(Circle().inset(by: 1).strokeBorder(Self.lit(c.bevel.highlight, c.bevel.lightShadow), lineWidth: 1))
                    .overlay(Circle().strokeBorder(Self.lit(c.bevel.highlight, c.bevel.darkShadow), lineWidth: 1))
            case .gothic:
                Circle().fill(c.raised).overlay(Circle().strokeBorder(c.line, lineWidth: 1))
                    .overlay(Circle().inset(by: 2.5).strokeBorder(c.line.opacity(0.5), lineWidth: 0.5))
            case .terminal, .glass:
                Circle().fill(c.raised).overlay(Circle().strokeBorder(c.line, lineWidth: 1))
            }
        }
        .frame(width: size, height: size)
    }

    /// Two halves with a hard edge, as the bevel of a rectangle.
    private static func lit(_ light: Color, _ shade: Color) -> LinearGradient {
        LinearGradient(stops: [.init(color: light, location: 0.5), .init(color: shade, location: 0.5)],
                       startPoint: .topLeading, endPoint: .bottomTrailing)
    }
}
