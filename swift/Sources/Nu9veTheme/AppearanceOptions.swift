// nu9ve-theme-v1 §4: what an app offers in Ajustes → Apariencia and which sections show for a record. Pure; the view
// is Nu9veAppearanceUI, and the C# side is Theme/AppearanceOptions.cs.

/// A skin as Apariencia lists it: one of the catalog or one of the app's own.
public struct AppearanceSkin: Sendable, Equatable, Identifiable {
    /// What the record saves as `skin`.
    public var id: String
    public var name: String
    public var summary: String
    public var part: ThemeSkinPart
    /// The catalog skin, or nil for one of the app's own.
    public var catalog: ThemeSkin?
    /// The mode one of the app's own skins fixes; a catalog skin knows its own.
    public var fixedDark: Bool?

    /// One of the app's own skins.
    public init(id: String, name: String, summary: String, part: ThemeSkinPart, fixedDark: Bool? = nil) {
        self.id = id
        self.name = name
        self.summary = summary
        self.part = part
        self.fixedDark = fixedDark
    }

    /// A catalog skin. `part` is `common` for the three commons and `extra` for the others; an app whose original or
    /// contrast is in the catalog says so.
    public init(_ skin: ThemeSkin, part: ThemeSkinPart? = nil, name: String? = nil, summary: String? = nil) {
        id = skin.rawValue
        catalog = skin
        self.part = part ?? (skin.isCommon ? .common : .extra)
        switch skin {
        case .glass:
            self.name = name ?? "Cristal"
            self.summary = summary ?? "Nativo y tranquilo. El de todos los días."
        case .classicMac:
            self.name = name ?? "Macintosh"
            self.summary = summary ?? "Un bit, rayas en la barra y el anillo del botón por defecto."
        case .win9x:
            self.name = name ?? "Windows 9x"
            self.summary = summary ?? "Biseles, barra de título con degradado y Tahoma."
        case .terminal:
            self.name = name ?? "Terminal"
            self.summary = summary ?? "Fósforo sobre negro, letra monoespaciada y líneas de monitor."
        case .gothic:
            self.name = name ?? "Gótico"
            self.summary = summary ?? "Negro profundo, con marco doble."
        }
    }

    /// Whether «Época» shows with it.
    public var hasEra: Bool { catalog?.hasEra ?? false }

    /// The mode it fixes with that era, or nil when it follows the person's.
    public func forcedDark(era: ThemeEra) -> Bool? { catalog.map { $0.forcedDark(era: era) } ?? fixedDark }
}

/// A color of the app's (§7) as Apariencia shows it.
public struct AppearancePreset: Sendable, Equatable, Identifiable {
    public var preset: ThemePreset
    /// The name on its button.
    public var title: String
    /// A longer name for the tooltip and VoiceOver; nil: `title`.
    public var label: String?

    public init(_ preset: ThemePreset, title: String, label: String? = nil) {
        self.preset = preset
        self.title = title
        self.label = label
    }

    public var id: String { preset.id }
}

/// The parts of Apariencia, in the contract's order (§4; Sonidos goes after Tipografía, nu9ve-sound-v1 §7).
public enum AppearanceSection: String, CaseIterable, Sendable {
    case skin, era, color, mode, contrast, texture, typography, sounds, icon
    /// The app's domain options.
    case app
    case reset
}

/// What an app offers. A list left empty hides its section: an app never shows an option it does not draw, and the
/// record keeps it (§4).
public struct AppearanceOptions: Sendable, Equatable {
    public var defaults: AppearanceRecord
    public var skins: [AppearanceSkin]
    public var presets: [AppearancePreset]
    public var modes: [AppearanceMode]
    public var contrasts: [ThemeContrast]
    public var textures: [AppearanceTexture]
    public var typographies: [AppearanceTypography]
    /// The names of the two icons; empty hides «Ícono».
    public var icons: [AppIconStyle: String]
    /// The skins grouped by part, each with its title. False: one grid in the order of `skins`.
    public var groupsSkins: Bool
    /// What the app says under a section's title.
    public var notes: [AppearanceSection: String]

    public init(defaults: AppearanceRecord, skins: [AppearanceSkin], presets: [AppearancePreset],
                modes: [AppearanceMode] = [.light, .dark, .system], contrasts: [ThemeContrast] = [],
                textures: [AppearanceTexture] = [], typographies: [AppearanceTypography] = [],
                icons: [AppIconStyle: String] = [:], groupsSkins: Bool = false,
                notes: [AppearanceSection: String] = [:]) {
        self.defaults = defaults
        self.skins = skins
        self.presets = presets
        self.modes = modes
        self.contrasts = contrasts
        self.textures = textures
        self.typographies = typographies
        self.icons = icons
        self.groupsSkins = groupsSkins
        self.notes = notes
    }

    /// What `AppearanceRecord` needs to read the saved bytes.
    public var reading: AppearanceRecord.Reading { .init(defaults: defaults, skins: skins.map(\.id)) }

    /// The chosen skin; nil when the record has one the app does not offer.
    public func skin(of record: AppearanceRecord) -> AppearanceSkin? { skins.first { $0.id == record.skin } }

    /// The mode the chosen skin fixes, if it does: «Modo» is then off and says why.
    public func forcedDark(_ record: AppearanceRecord) -> Bool? { skin(of: record)?.forcedDark(era: record.era) }

    /// The sections to show, in order. `sounds` and `app`: whether the app gives them.
    public func sections(for record: AppearanceRecord, sounds: Bool = false, app: Bool = false) -> [AppearanceSection] {
        AppearanceSection.allCases.filter { section in
            switch section {
            case .skin: skins.count > 1
            case .era: skin(of: record)?.hasEra ?? false
            case .color, .reset: true
            case .mode: modes.count > 1
            case .contrast: contrasts.count > 1
            case .texture: textures.count > 1
            case .typography: typographies.count > 1
            case .sounds: sounds
            case .icon: icons.count > 1
            case .app: app
            }
        }
    }

    /// The parts that have a skin, in the order they are listed: the original, the commons, the contrast, the extras.
    public var skinGroups: [(part: ThemeSkinPart, skins: [AppearanceSkin])] {
        [ThemeSkinPart.original, .common, .contrast, .extra].compactMap { part in
            let mine = skins.filter { $0.part == part }
            return mine.isEmpty ? nil : (part, mine)
        }
    }
}

/// The color while its three sliders move. The record keeps `#RRGGBB`, which forgets the hue of a gray and rounds the
/// rest, so the sliders keep their own position and follow the record only when another color arrives.
public struct ColorDraft: Sendable, Equatable {
    /// Never down to black, which has no hue to work the rest out from.
    public static let minimumValue = 0.15

    /// 0…1.
    public var hue: Double
    public var saturation: Double
    /// `minimumValue`…1.
    public var value: Double

    public init(_ color: ThemeColor) {
        let hsv = color.hsv
        hue = hsv.hue
        saturation = hsv.saturation
        value = max(Self.minimumValue, hsv.value)
    }

    public var color: ThemeColor { .hsv(hue, saturation, value) }

    /// Another color was chosen elsewhere (a preset, the hex, Restablecer). The one these sliders gave changes nothing.
    public mutating func follow(_ color: ThemeColor) {
        guard color.hex != self.color.hex else { return }
        let last = self
        self = Self(color)
        // A gray keeps the hue the person had.
        if saturation == 0 { hue = last.hue }
    }
}
