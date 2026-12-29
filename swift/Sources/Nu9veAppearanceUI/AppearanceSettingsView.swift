#if os(macOS)
import AppKit
import Nu9veControls
import Nu9veFormat
import Nu9vePeriod
import Nu9veTheme
import NuMacShell
import SwiftUI

// nu9ve-theme-v1 §4: Ajustes → Apariencia, the same in every app. The app passes what it offers (`AppearanceOptions`)
// and its record; every control changes the record at once. The texts are Spanish keys looked up in the app's own
// strings, like the rest of the shared views.

/// How the card of one of the app's own skins is painted. A catalog skin does not need it.
public struct AppearanceCard {
    public var look: SkinCardLook
    /// The skin's bar, at the top of the card; nil: its canvas.
    public var strip: AnyView?
    /// After the samples: something every skin of the app keeps the same.
    public var accessory: AnyView?

    public init(look: SkinCardLook, strip: AnyView? = nil, accessory: AnyView? = nil) {
        self.look = look
        self.strip = strip
        self.accessory = accessory
    }
}

/// The page, without a scroll view or a window: skin, period, color, mode, contrast, texture, typography, sounds,
/// icon, the app's options and Restablecer, each only if the app offers it.
///
/// ```swift
/// AppearanceSettingsView(record: $record, options: options, editing: { if !$0 { save() } }) {
///     SoundSettingsRows(sounds: sounds, appName: "…")
/// } app: { EmptyView() }
/// ```
///
/// It reads `\.skinControls`, `\.skinSurface` and `\.skinHeadingFont`. The app applies the icon when `record.icon`
/// changes (`AppIconSwitcher`).
public struct AppearanceSettingsView<Sounds: View, AppOptions: View>: View {
    @Binding var record: AppearanceRecord
    let options: AppearanceOptions
    let only: Set<AppearanceSection>?
    let systemDark: Bool?
    let card: ((AppearanceSkin, AppearanceRecord) -> AppearanceCard?)?
    let icon: (AppIconStyle) -> NSImage?
    let editing: ((Bool) -> Void)?
    let sounds: Sounds
    let app: AppOptions
    @State private var draft: ColorDraft
    @State private var hex: String
    @Environment(\.skinControls) private var colors
    @Environment(\.colorScheme) private var scheme
    @Environment(\.colorSchemeContrast) private var systemContrast

    /// - Parameters:
    ///   - only: the sections of this page, for an app that shows Apariencia in several tabs. Nil: all of them.
    ///   - systemDark: the system's mode, for the cards while the mode is Sistema. Nil: the application's.
    ///   - card: the card of a skin of the app's own, for a record that has it chosen. Nil from it: the catalog's.
    ///   - icon: the image of each icon; without one its card shows the name.
    ///   - editing: true before a slider starts to move and false when it is let go. Meanwhile the record changes
    ///     live: an app that saves to disk waits for the end.
    ///   - sounds: the rows of «Sonidos» (`SoundSettingsRows`); `EmptyView` hides the section.
    ///   - app: the app's domain options, with their own titles; `EmptyView` hides them.
    public init(record: Binding<AppearanceRecord>, options: AppearanceOptions, only: Set<AppearanceSection>? = nil,
                systemDark: Bool? = nil, card: ((AppearanceSkin, AppearanceRecord) -> AppearanceCard?)? = nil,
                icon: @escaping (AppIconStyle) -> NSImage? = { _ in nil }, editing: ((Bool) -> Void)? = nil,
                @ViewBuilder sounds: () -> Sounds, @ViewBuilder app: () -> AppOptions) {
        _record = record
        self.options = options
        self.only = only
        self.systemDark = systemDark
        self.card = card
        self.icon = icon
        self.editing = editing
        self.sounds = sounds()
        self.app = app()
        _draft = State(initialValue: ColorDraft(record.wrappedValue.base))
        _hex = State(initialValue: record.wrappedValue.base.hex)
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            ForEach(sections, id: \.self) { section in content(section) }
        }
        .foregroundStyle(colors.ink)
        .frame(maxWidth: .infinity, alignment: .leading)
        .onChange(of: record.base) { _, now in
            draft.follow(now)
            hex = now.hex
        }
    }

    private var sections: [AppearanceSection] {
        options.sections(for: record, sounds: Sounds.self != EmptyView.self, app: AppOptions.self != EmptyView.self)
            .filter { only?.contains($0) ?? true }
    }

    @ViewBuilder private func content(_ section: AppearanceSection) -> some View {
        switch section {
        case .skin: titled("Skin", section) { skins }
        case .era: titled("Época", section) { era }
        case .color: titled("Color", section) { color }
        case .mode: titled("Modo", section) { mode }
        case .contrast: titled("Contraste", section) { contrast }
        case .texture:
            titled("Textura", section) {
                Nu9veSegments("Textura", selection: $record.texture, options: options.textures.map { .init($0, LocalizedStringKey($0.title)) })
            }
        case .typography:
            titled("Tipografía", section) {
                Nu9veSegments("Tipografía", selection: $record.typography, options: options.typographies.map { .init($0, LocalizedStringKey($0.title)) })
            }
        case .sounds: titled("Sonidos", section) { sounds }
        case .icon: titled("Ícono", section) { icons }
        case .app: app
        case .reset:
            Button("Restablecer apariencia") { record = record.reset(to: options.defaults) }
                .buttonStyle(Nu9veButtonStyle())
                .disabled(record == record.reset(to: options.defaults))
        }
    }

    private func titled<Content: View>(_ title: LocalizedStringKey, _ section: AppearanceSection,
                                       @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Nu9veSectionHeader(title, subtitle: options.notes[section].map { LocalizedStringKey($0) }) { EmptyView() }
            content()
        }
    }

    private func note(_ text: LocalizedStringKey) -> some View {
        Text(text).font(.caption).foregroundStyle(colors.muted).fixedSize(horizontal: false, vertical: true)
    }

    // MARK: Skin and period

    @ViewBuilder private var skins: some View {
        if options.groupsSkins {
            ForEach(options.skinGroups, id: \.part) { group in
                Text(Self.title(group.part)).font(.caption.weight(.semibold)).foregroundStyle(colors.muted)
                grid(group.skins)
            }
        } else {
            grid(options.skins)
        }
    }

    private func grid(_ skins: [AppearanceSkin]) -> some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 140), spacing: 10)], alignment: .leading, spacing: 10) {
            ForEach(skins) { skin in cell(skin) }
        }
    }

    /// The card drawn as the window would be with that skin and everything else as it is now.
    @ViewBuilder private func cell(_ skin: AppearanceSkin) -> some View {
        let preview = with(skin)
        let title = LocalizedStringKey(skin.name), summary = LocalizedStringKey(skin.summary)
        let chosen = skin.id == record.skin
        if let own = card?(skin, preview) {
            SkinCard(title, look: own.look, selected: chosen, summary: summary) { record.skin = skin.id } strip: {
                if let strip = own.strip { strip } else { own.look.canvas }
            } accessory: { own.accessory }
        } else if let catalog = skin.catalog, let roles = preview.roles(systemDark: isSystemDark, increaseContrast: systemContrast == .increased) {
            SkinCard(title, skin: catalog, roles: roles, selected: chosen, summary: summary) { record.skin = skin.id }
        }
    }

    /// Not the window's `colorScheme`: with a skin that fixes its mode the window is dark whatever the system is. It is
    /// read so the cards are drawn again when the system changes.
    private var isSystemDark: Bool {
        _ = scheme
        return systemDark ?? (NSApplication.shared.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua)
    }

    private func with(_ skin: AppearanceSkin) -> AppearanceRecord {
        var preview = record
        preview.skin = skin.id
        return preview
    }

    private static func title(_ part: ThemeSkinPart) -> LocalizedStringKey {
        switch part {
        case .original: "Original"
        case .common: "Comunes de nu9ve"
        case .contrast: "Contraste"
        default: "Extras"
        }
    }

    @ViewBuilder private var era: some View {
        Nu9veSegments("Época", selection: $record.era, options: [.init(.original, "Original"), .init(.tinted, "Con tu color")])
        note(record.era == .tinted ? "El papel, la tinta y las líneas salen de tu color, y sigue tu modo."
                                   : "La paleta de su época, siempre clara; tu color queda en el acento.")
    }

    // MARK: Color and mode

    @ViewBuilder private var color: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 96), spacing: 6)], alignment: .leading, spacing: 6) {
            ForEach(options.presets) { preset in chip(preset) }
        }
        let start = ColorDraft(options.defaults.base)
        Nu9veSliderRow(value: channel(\.hue, 360), spec: ParamSpec(
            id: "hue", label: "Matiz", min: 0, max: 360, step: 1, defaultValue: start.hue * 360, unit: "°"), editing: editing)
        Nu9veSliderRow(value: channel(\.saturation, 100), spec: ParamSpec(
            id: "saturation", label: "Saturación", min: 0, max: 100, step: 1, defaultValue: start.saturation * 100, unit: "%"), editing: editing)
        Nu9veSliderRow(value: channel(\.value, 100), spec: ParamSpec(
            id: "brightness", label: "Brillo", min: ColorDraft.minimumValue * 100, max: 100, step: 1, defaultValue: start.value * 100, unit: "%"), editing: editing)
        HStack(spacing: 10) {
            Text("Hex").foregroundStyle(colors.muted).frame(width: 110, alignment: .leading).accessibilityHidden(true)
            TextField(text: $hex) { Text(verbatim: "") }
                .textFieldStyle(Nu9veTextFieldStyle()).font(.system(.callout, design: .monospaced)).foregroundStyle(colors.ink).frame(width: 110)
                .onSubmit {
                    if let color = ThemeColor(hex: hex) { record.base = color }
                    hex = record.base.hex
                }
                .accessibilityLabel(Text("Color en hexadecimal"))
            colors.control.fill(Self.swift(record.base)).overlay(colors.control.stroke(colors.line, lineWidth: 1))
                .frame(width: 32, height: 22).accessibilityHidden(true)
        }
    }

    private func channel(_ path: WritableKeyPath<ColorDraft, Double>, _ scale: Double) -> Binding<Double> {
        Binding(get: { draft[keyPath: path] * scale }, set: { next in
            draft[keyPath: path] = next / scale
            record.base = ThemeColor(hex: draft.color.hex) ?? draft.color
        })
    }

    private func chip(_ preset: AppearancePreset) -> some View {
        let chosen = record.base.hex == preset.preset.color.hex
        let square = RoundedRectangle(cornerRadius: min(4, colors.controlRadius))
        return Button { record.base = preset.preset.color } label: {
            HStack(spacing: 6) {
                square.fill(Self.swift(preset.preset.color)).overlay(square.stroke(colors.line, lineWidth: 1)).frame(width: 16, height: 16)
                Text(LocalizedStringKey(preset.title)).lineLimit(1).foregroundStyle(colors.ink)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 8).padding(.vertical, 4)
            .background(chosen ? colors.accentSoft : .clear, in: colors.control)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(Text(verbatim: "\(preset.label ?? preset.title) · \(preset.preset.hex)"))
        .accessibilityLabel(Text(LocalizedStringKey(preset.label ?? preset.title)))
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }

    @ViewBuilder private var mode: some View {
        let forced = options.forcedDark(record)
        Nu9veSegments("Modo", selection: $record.mode, options: options.modes.map { .init($0, LocalizedStringKey($0.title), symbol: Self.symbol($0)) })
            .disabled(forced != nil)
        if let forced, let name = options.skin(of: record)?.name {
            note(forced ? "\(name) siempre es oscuro; tu modo vuelve al elegir otro skin."
                        : "\(name) siempre es claro; tu modo vuelve al elegir otro skin.")
        }
    }

    @ViewBuilder private var contrast: some View {
        Nu9veSegments("Contraste", selection: $record.contrast, options: options.contrasts.map { .init($0, LocalizedStringKey($0.title)) })
        if systemContrast == .increased { note("«Aumentar contraste» del sistema está activo: se usa Alto.") }
    }

    private static func symbol(_ mode: AppearanceMode) -> String {
        switch mode {
        case .light: "sun.max"
        case .dark: "moon"
        case .system: "circle.lefthalf.filled"
        }
    }

    // MARK: Icon

    private var icons: some View {
        HStack(spacing: 12) {
            ForEach(AppIconStyle.allCases.filter { options.icons[$0] != nil }, id: \.self) { style in
                let chosen = record.icon == style
                Button { record.icon = style } label: {
                    VStack(spacing: 4) {
                        if let image = icon(style) {
                            Image(nsImage: image).resizable().interpolation(.high).frame(width: 56, height: 56).accessibilityHidden(true)
                        }
                        Text(verbatim: options.icons[style] ?? "").font(.caption).foregroundStyle(colors.ink)
                    }
                    .padding(6)
                    .background(chosen ? colors.accentSoft : .clear, in: colors.control)
                    .overlay(colors.control.stroke(chosen ? colors.accentText : colors.line, lineWidth: chosen ? 2 : 1))
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(Text(verbatim: "\(style.title), \(options.icons[style] ?? "")"))
                .accessibilityAddTraits(chosen ? .isSelected : [])
            }
        }
    }

    private static func swift(_ color: ThemeColor) -> Color { Color(.sRGB, red: color.red, green: color.green, blue: color.blue, opacity: 1) }
}

extension AppearanceSettingsView where Sounds == EmptyView, AppOptions == EmptyView {
    /// Without sounds or options of the app's own.
    public init(record: Binding<AppearanceRecord>, options: AppearanceOptions, only: Set<AppearanceSection>? = nil,
                systemDark: Bool? = nil, card: ((AppearanceSkin, AppearanceRecord) -> AppearanceCard?)? = nil,
                icon: @escaping (AppIconStyle) -> NSImage? = { _ in nil }, editing: ((Bool) -> Void)? = nil) {
        self.init(record: record, options: options, only: only, systemDark: systemDark, card: card, icon: icon, editing: editing) { EmptyView() } app: { EmptyView() }
    }
}
#endif
