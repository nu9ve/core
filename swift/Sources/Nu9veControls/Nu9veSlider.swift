import Nu9veFormat
import Nu9vePeriod
import Nu9veTheme
import SwiftUI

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
    let text: ParamText?
    let editing: ((Bool) -> Void)?
    @State private var gesture = ParamGesture()
    @State private var travelled: CGFloat = 0
    @FocusState private var focused: Bool
    @Environment(\.skinControls) private var colors
    @Environment(\.isEnabled) private var enabled

    /// - Parameter text: how VoiceOver and the reset menu read the value, when the app writes it its own way.
    public init(value: Binding<Double>, spec: ParamSpec, text: ParamText? = nil, editing: ((Bool) -> Void)? = nil) {
        _value = value
        self.spec = spec
        self.text = text
        self.editing = editing
    }

    static let thumb = CGSize(width: 12, height: 18)
    static let trackHeight: CGFloat = 5

    public var body: some View {
        let _ = gesture.update(spec, value: value, write: { value = $0 }, editing: editing)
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
                    gesture.drag(by: (drag.translation.width - travelled) / travel, fine: ParamGesture.isFine)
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
        .modifier(HandlesParam(gesture: gesture, spec: spec, value: value, text: text, focused: $focused))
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
}
