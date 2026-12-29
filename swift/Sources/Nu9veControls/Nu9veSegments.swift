import Nu9vePeriod
import SwiftUI

/// One of a few named options, drawn by the skin: the chosen one on `accentSoft`. The system's segmented picker keeps
/// its own font and colors, which do not read on the period skins.
///
/// One focus stop: ← and → choose the one before or after. VoiceOver reads each option as a button, the chosen one
/// selected, inside the group's name.
public struct Nu9veSegments<Value: Hashable & Sendable>: View {
    /// An option: its value, its name (a key the app translates) and an SF Symbol, if it has one.
    public struct Option: Identifiable {
        public var id: Value
        public var title: LocalizedStringKey
        public var symbol: String?

        public init(_ value: Value, _ title: LocalizedStringKey, symbol: String? = nil) {
            id = value
            self.title = title
            self.symbol = symbol
        }
    }

    let title: LocalizedStringKey
    @Binding var selection: Value
    let options: [Option]
    @FocusState private var focused: Bool
    @Environment(\.skinControls) private var colors
    @Environment(\.isEnabled) private var enabled

    public init(_ title: LocalizedStringKey, selection: Binding<Value>, options: [Option]) {
        self.title = title
        _selection = selection
        self.options = options
    }

    public var body: some View {
        let c = colors
        HStack(spacing: 2) {
            ForEach(options) { option in
                segment(option)
            }
        }
        .padding(2)
        .background(c.surface, in: c.control)
        .overlay(c.control.strokeBorder(focused ? c.accentText : c.line, lineWidth: focused ? 2 : 1))
        .opacity(enabled ? 1 : 0.4)
        .focusable(enabled)
        .focused($focused)
        .focusEffectDisabled()
        .onKeyPress(.leftArrow) { move(-1) }
        .onKeyPress(.rightArrow) { move(1) }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text(title))
    }

    private func segment(_ option: Option) -> some View {
        let selected = option.id == selection
        return Button { selection = option.id } label: {
            HStack(spacing: 5) {
                if let symbol = option.symbol { Image(systemName: symbol).accessibilityHidden(true) }
                Text(option.title).fontWeight(selected ? .semibold : .regular).lineLimit(1)
            }
            .foregroundStyle(colors.ink)
            .padding(.horizontal, 10).padding(.vertical, 4)
            .background(selected ? colors.accentSoft : .clear, in: colors.control)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .focusable(false)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    private func move(_ by: Int) -> KeyPress.Result {
        guard let now = options.firstIndex(where: { $0.id == selection }), options.indices.contains(now + by) else { return .ignored }
        selection = options[now + by].id
        return .handled
    }
}
