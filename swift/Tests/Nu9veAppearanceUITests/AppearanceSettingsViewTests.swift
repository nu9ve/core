#if os(macOS)
import AppKit
import Nu9veAppearanceUI
import Nu9vePeriod
import Nu9veTheme
import NuMacShell
import SwiftUI
import Testing

private let options = AppearanceOptions(
    defaults: AppearanceRecord(skin: "glass", base: ThemeColor(hex: "#2F78D6")!),
    skins: [AppearanceSkin(.glass, part: .original), AppearanceSkin(.classicMac), AppearanceSkin(.win9x), AppearanceSkin(.terminal),
            AppearanceSkin(id: "own", name: "Propio", summary: "Uno de la app.", part: .contrast)],
    presets: [AppearancePreset(ThemePreset(id: "a", hex: "#2F78D6"), title: "Azul"), AppearancePreset(ThemePreset(id: "b", hex: "#D66154"), title: "Coral"),
              AppearancePreset(ThemePreset(id: "c", hex: "#3E9C6B"), title: "Bosque")],
    contrasts: ThemeContrast.allCases, textures: [.auto, .dither, .flat], typographies: [.auto, .display, .system],
    icons: [.bender: "Bender", .original: "Original"], groupsSkins: true, notes: [.color: "Coordina fondo, superficies y controles."])

@MainActor private func size(_ record: AppearanceRecord, only: Set<AppearanceSection>? = nil, name: String) throws -> CGSize {
    let skin = record.catalogSkin ?? .glass
    let roles = record.roles(systemDark: false) ?? ThemeRoles(skin: .glass, dark: false, base: record.base)
    let view = AppearanceSettingsView(record: .constant(record), options: options, only: only, systemDark: false, card: { skin, _ in
        skin.catalog == nil ? AppearanceCard(look: SkinCardLook(skin: .gothic, roles: roles)) : nil
    }) { Text(verbatim: "Sonidos de la app") } app: { Text(verbatim: "Opciones de la app") }
        .padding(16).frame(width: 640)
        .background(Color(.sRGB, red: roles.canvas.red, green: roles.canvas.green, blue: roles.canvas.blue))
        .environment(\.skinControls, SkinControlColors(skin: skin, roles: roles))
        .environment(\.skinSurface, SkinSurface(skin: skin, roles: roles))
    let host = NSHostingView(rootView: view)
    host.frame = NSRect(origin: .zero, size: host.fittingSize)
    host.layoutSubtreeIfNeeded()
    if let folder = ProcessInfo.processInfo.environment["NU9VE_CONTROLS_RENDER"], let image = host.bitmapImageRepForCachingDisplay(in: host.bounds) {
        host.cacheDisplay(in: host.bounds, to: image)
        try image.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: folder).appendingPathComponent("appearance-\(name).png"))
    }
    return host.fittingSize
}

@MainActor @Test func thePageLaysOutWithEverySkin() throws {
    for skin in options.skins {
        var record = options.defaults
        record.skin = skin.id
        let whole = try size(record, name: skin.id)
        #expect(whole.width == 640 && whole.height > 500, "\(skin.id)")
        // A tab with two of the sections is shorter than the page.
        #expect(try size(record, only: [.color, .mode], name: "\(skin.id)-tab").height < whole.height, "\(skin.id)")
    }
}
#endif
