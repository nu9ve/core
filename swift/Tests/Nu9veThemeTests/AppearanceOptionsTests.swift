import Nu9veTheme
import Testing

// nu9ve-theme-v1 §4: the sections of Apariencia. The C# side has the same cases (AppearanceOptionsTests.cs).

private let blue = ThemeColor(hex: "#3366CC")!

private func options(_ change: (inout AppearanceOptions) -> Void = { _ in }) -> AppearanceOptions {
    var options = AppearanceOptions(
        defaults: AppearanceRecord(skin: "paper", base: blue),
        skins: [AppearanceSkin(id: "paper", name: "Papel", summary: "El original.", part: .original),
                AppearanceSkin(.glass, part: .contrast), AppearanceSkin(.classicMac), AppearanceSkin(.terminal),
                AppearanceSkin(id: "ink", name: "Tinta", summary: "Siempre oscuro.", part: .extra, fixedDark: true)],
        presets: [AppearancePreset(ThemePreset(id: "blue", hex: "#3366CC"), title: "Azul")])
    change(&options)
    return options
}

private func record(_ skin: String, _ era: ThemeEra = .tinted) -> AppearanceRecord { AppearanceRecord(skin: skin, base: blue, era: era) }

@Test func onlyWhatTheAppOffersShowsInTheContractsOrder() {
    #expect(options().sections(for: record("paper")) == [.skin, .color, .mode, .reset])
    let all = options {
        $0.contrasts = ThemeContrast.allCases
        $0.textures = AppearanceTexture.allCases
        $0.typographies = AppearanceTypography.allCases
        $0.icons = [.bender: "Uno", .original: "Dos"]
    }
    #expect(all.sections(for: record("classicMac"), sounds: true, app: true) == AppearanceSection.allCases)
    // One choice is not a choice.
    let one = options { $0.skins.removeLast(4); $0.modes = [.dark]; $0.contrasts = [.neutral] }
    #expect(one.sections(for: record("paper")) == [.color, .reset])
}

@Test func aSkinSaysTheModeItFixes() {
    let o = options()
    #expect(o.forcedDark(record("classicMac", .original)) == false && o.forcedDark(record("classicMac")) == nil)
    #expect(o.forcedDark(record("terminal")) == true && o.forcedDark(record("ink")) == true)
    #expect(o.forcedDark(record("paper")) == nil && o.forcedDark(record("other")) == nil)
    #expect(!o.sections(for: record("terminal")).contains(.era))
}

@Test func theSkinsAreGroupedByPart() {
    let groups = options().skinGroups
    #expect(groups.map(\.part) == [.original, .common, .contrast, .extra])
    #expect(groups.map { $0.skins.map(\.id) } == [["paper"], ["classicMac", "terminal"], ["glass"], ["ink"]])
    #expect(options().reading.skins == ["paper", "glass", "classicMac", "terminal", "ink"])
}

@Test func theSlidersKeepTheirPlace() {
    var draft = ColorDraft(blue)
    // What they gave comes back rounded to #RRGGBB and moves nothing.
    draft.hue = 0.1234567
    let mine = draft
    draft.follow(ThemeColor(hex: draft.color.hex)!)
    #expect(draft == mine)
    // A gray has no hue: the person's stays.
    draft.follow(.gray(0.5))
    #expect(draft.hue == 0.1234567 && draft.saturation == 0)
    draft.follow(ThemeColor(hex: "#FF0000")!)
    #expect(draft == ColorDraft(ThemeColor(hex: "#FF0000")!) && draft.hue == 0)
    // Never black.
    #expect(ColorDraft(.black).value == ColorDraft.minimumValue)
}
