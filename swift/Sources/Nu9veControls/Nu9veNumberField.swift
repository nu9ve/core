import Nu9veFormat
import Nu9vePeriod
import SwiftUI

/// The figure of a declared value, that can be typed (nu9ve-controls-v1 §3): monospaced, with its unit, in `muted` at
/// the default and in `ink` once it changed.
///
/// Return or leaving the field takes what was typed (`ParamSpec.parsed`: either separator, the unit is optional, the
/// ends clamp); what is not a number is dropped and the value comes back. Esc drops it too. ↑ and ↓ step the value
/// (⌥ fine, ⇧ large); ← and → stay the text's. At the small and mini control sizes the figure is 10 pt.
public struct Nu9veNumberField: View {
    @Binding var value: Double
    let spec: ParamSpec
    let format: ParamText?
    let alignment: TextAlignment
    let editing: ((Bool) -> Void)?
    @State private var gesture = ParamGesture()
    @State private var draft = ""
    /// The text the field was given; left as it was, it changes nothing.
    @State private var shown = ""
    @FocusState private var focused: Bool
    @Environment(\.paramReturnFocus) private var restore
    @Environment(\.skinControls) private var colors
    @Environment(\.isEnabled) private var enabled
    @Environment(\.locale) private var locale
    @Environment(\.controlSize) private var size

    /// - Parameters:
    ///   - text: the app's own way to write and read the value.
    ///   - alignment: `.trailing` lines up a column of figures; `.center` goes under a knob.
    public init(value: Binding<Double>, spec: ParamSpec, text: ParamText? = nil, alignment: TextAlignment = .trailing,
                editing: ((Bool) -> Void)? = nil) {
        _value = value
        self.spec = spec
        format = text
        self.alignment = alignment
        self.editing = editing
    }

    private var text: String { spec.text(value, as: format, decimalSeparator: locale.decimalSeparator ?? ",") }

    private var small: Bool { size == .small || size == .mini }

    public var body: some View {
        let _ = gesture.update(spec, value: value, write: { value = $0 }, editing: editing)
        TextField(text: $draft) { Text(verbatim: "") }
            // A grouped `Form` sets the title beside the field, empty as it is, and that lowers the figure.
            .labelsHidden()
            .textFieldStyle(.plain)
            .font(.system(small ? .caption : .callout, design: .monospaced))
            .multilineTextAlignment(alignment)
            .foregroundStyle(spec.isDefault(value) ? colors.muted : colors.ink)
            .padding(.horizontal, small ? 2 : 5).padding(.vertical, small ? 1 : 2)
            .background(focused ? colors.raised : .clear, in: colors.control)
            .overlay { if focused { colors.control.stroke(colors.accentText, lineWidth: 1) } }
            .focused($focused)
            .onSubmit(take)
            .onKeyPress(.escape) { fill(); focused = false; restore?(); return .handled }
            .onKeyPress(keys: [.upArrow, .downArrow], phases: .all) { press in
                if press.phase == .up { gesture.finish(); return .ignored }
                guard press.modifiers.isDisjoint(with: [.command, .control]) else { return .ignored }
                gesture.step(press.modifiers.contains(.option) ? .fine : press.modifiers.contains(.shift) ? .large : .normal,
                             count: press.key == .upArrow ? 1 : -1)
                fill()
                return .handled
            }
            .onAppear(perform: fill)
            // Gone or turned off halfway, it still ends.
            .onDisappear { gesture.finish() }
            .onChange(of: enabled) { _, now in if !now { gesture.finish() } }
            .onChange(of: focused) { _, now in if !now { take() } }
            .onChange(of: text) { _, _ in if !focused || gesture.isOpen { fill() } }
            .accessibilityLabel(Text(LocalizedStringKey(spec.label)))
    }

    private func take() {
        gesture.finish()
        if draft != shown, let next = spec.parsed(draft, as: format) { gesture.set(next) }
        fill()
    }

    private func fill() {
        shown = text
        draft = shown
    }
}

/// A value on one line: its name, the slider and the figure to type. The name is `spec.label`, a key the app
/// translates; a double click on it resets.
public struct Nu9veSliderRow: View {
    @Binding var value: Double
    let spec: ParamSpec
    let text: ParamText?
    let labelWidth: CGFloat?
    let fieldWidth: CGFloat
    let editing: ((Bool) -> Void)?
    @Environment(\.skinControls) private var colors
    @Environment(\.isEnabled) private var enabled

    /// - Parameters:
    ///   - text: the app's own way to write and read the value.
    ///   - labelWidth: the column of the names, the same in every row of a group; nil hides the name.
    ///   - fieldWidth: the column of the figures.
    public init(value: Binding<Double>, spec: ParamSpec, text: ParamText? = nil, labelWidth: CGFloat? = 110,
                fieldWidth: CGFloat = 76, editing: ((Bool) -> Void)? = nil) {
        _value = value
        self.spec = spec
        self.text = text
        self.labelWidth = labelWidth
        self.fieldWidth = fieldWidth
        self.editing = editing
    }

    public var body: some View {
        HStack(spacing: 10) {
            if let labelWidth {
                Text(LocalizedStringKey(spec.label)).foregroundStyle(colors.muted).lineLimit(2)
                    .frame(width: labelWidth, alignment: .leading)
                    .opacity(enabled ? 1 : 0.4)
                    .onTapGesture(count: 2) { reset() }
                    .accessibilityHidden(true)
            }
            Nu9veSlider(value: $value, spec: spec, text: text, editing: editing)
            Nu9veNumberField(value: $value, spec: spec, text: text, editing: editing).frame(width: fieldWidth)
        }
    }

    private func reset() {
        guard enabled, !spec.isDefault(value) else { return }
        editing?(true)
        value = spec.defaultValue
        editing?(false)
    }
}
