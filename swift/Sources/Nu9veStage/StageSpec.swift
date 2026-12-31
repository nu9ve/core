#if os(macOS)
import SwiftUI

/// The colors (0xRRGGBB) and letters of a style's page, over its drawing.
public struct StageLook: Sendable {
    public var ink: UInt32, accent: UInt32
    /// What sits behind the text in the drawing: says whether the page is dark, and grounds the quiet buttons.
    public var paper: UInt32
    public var line: UInt32, selected: UInt32
    /// The main button, from top to bottom, and its text.
    public var go: (top: UInt32, bottom: UInt32, text: UInt32)
    public var radius: Double
    /// A font of macOS by its name, or nil for the system's.
    public var titleFont: String?, titleSize: Double
    /// The one of the rest of the page.
    public var bodyFont: String?

    public init(ink: UInt32, paper: UInt32, accent: UInt32, line: UInt32, selected: UInt32,
                go: (top: UInt32, bottom: UInt32, text: UInt32), radius: Double = 7, titleFont: String? = nil, titleSize: Double = 25, bodyFont: String? = nil) {
        (self.ink, self.paper, self.accent, self.line, self.selected) = (ink, paper, accent, line, selected)
        (self.go, self.radius, self.titleFont, self.titleSize) = (go, radius, titleFont, titleSize)
        self.bodyFont = bodyFont
    }

    /// The page with Aumentar contraste: a sheet with black, white and edges, and the letters of the style.
    var contrast: Bool { edges }
    private var edges = false
    func contrasted(dark: Bool) -> StageLook {
        let ink: UInt32 = dark ? 0xFFFFFF : 0, paper: UInt32 = dark ? 0 : 0xFFFFFF
        var look = StageLook(ink: ink, paper: paper, accent: ink, line: ink, selected: dark ? 0x3A3A3A : 0xD6D6D6, go: (ink, ink, paper),
                             radius: radius, titleFont: titleFont, titleSize: titleSize, bodyFont: bodyFont)
        look.edges = true
        return look
    }

    /// A letter of the page. One of its own runs wider than the system's, so it goes a little smaller.
    func body(_ size: Double, _ weight: Font.Weight = .regular) -> Font {
        bodyFont.map { .custom($0, fixedSize: size * 0.9).weight(weight) } ?? .system(size: size, weight: weight)
    }

    var dark: Bool {
        let r = Double(paper >> 16 & 0xFF), g = Double(paper >> 8 & 0xFF), b = Double(paper & 0xFF)
        return 0.299 * r + 0.587 * g + 0.114 * b < 128
    }
}

/// One stereo sample of the music on its way out, to be changed in place (`StageStyle.insert`).
public typealias StageInsert = @Sendable (_ left: inout Float, _ right: inout Float) -> Void

/// Paints a scene of `StageSpec.size` points from the frame. It is called for every frame: what does not move goes in
/// views of its own, outside the canvas, so it is not drawn again. The frame is a class: read it, do not keep it.
public typealias StagePainter = @MainActor (StageFrame) -> AnyView

/// One of the ways the installer looks: the choice of the welcome page when there is more than one.
public struct StageStyle: Identifiable, Sendable {
    public var id: String, label: String, look: StageLook, track: StageTrack?
    /// The words of the main button, and what the last page says the app is; nil: «Instalar», «Abrir» and «está listo».
    /// The installer chooses the verb. Older styles may still pass install. A longer open label requests the app name.
    public var install: String?, open: String?, ready: String?
    /// The icon the app takes with this style, `.icns` or `.png`: beside its choice, in the Dock and on the page to drag it.
    public var picture: URL?
    /// The parts of the drawing a hand can press, in its points: `StageFrame.press` says where. The window does not move
    /// from them. An ornament: what matters is a control of the page.
    public var pads: [CGRect]
    /// The part of the drawing a hand can grab as a record, when it has one: it carries the music with it.
    public var record: StageRecord?
    /// What the drawing does to its music, when a hand can touch it: every sample, before the effects and the volume. It is
    /// called from the sound's own thread, 44,100 times a second: it may not wait, allocate or touch the window.
    public var insert: StageInsert?
    /// Reads the art, once per style; nil when a file is missing.
    public var scene: @MainActor @Sendable () -> StagePainter?

    public init(id: String, label: String, look: StageLook, track: StageTrack?, install: String? = nil, open: String? = nil,
                ready: String? = nil, picture: URL? = nil, pads: [CGRect] = [], record: StageRecord? = nil, insert: StageInsert? = nil,
                scene: @escaping @MainActor @Sendable () -> StagePainter?) {
        (self.id, self.label, self.look, self.track) = (id, label, look, track)
        (self.install, self.open, self.ready, self.picture, self.pads, self.scene) = (install, open, ready, picture, pads, scene)
        (self.record, self.insert) = (record, insert)
    }
}

/// What has to end before installing, in words, like a recording. The page waits and goes on by itself.
public struct StageWait: Equatable, Sendable {
    public var title: String, text: String
    /// The one thing the installer can do about it, or nil: then it only waits.
    public var act: StageWaitAct?
    public init(title: String, text: String, act: StageWaitAct? = nil) { (self.title, self.text, self.act) = (title, text, act) }
}

/// The main button while something stands in the way. Two with the same words are the same one.
public struct StageWaitAct: Equatable, Sendable {
    /// The button, and what the page says while `run` works.
    public var label: String, title: String, text: String
    /// Nil, or why it could not be done, which the page shows. What stands in the way is asked again after it.
    public var run: @MainActor @Sendable () async -> String?
    public init(_ label: String, title: String, text: String, run: @escaping @MainActor @Sendable () async -> String?) {
        (self.label, self.title, self.text, self.run) = (label, title, text, run)
    }
    public static func == (one: Self, other: Self) -> Bool { (one.label, one.title, one.text) == (other.label, other.title, other.text) }
}

public struct StageFact: Sendable {
    public var label: String, text: String
    public init(_ label: String, _ text: String) { (self.label, self.text) = (label, text) }
}

/// What an installer says and how it is shaped. The words, the art and the music are the app's.
@MainActor
public struct StageSpec {
    /// Of the words the installer puts; Spanish unless the app says otherwise, so they never mix with an app's Spanish ones.
    public var language: StageLanguage
    public var styles: [StageStyle], first: String?
    /// The drawing, in points, and where the page goes in it.
    public var size: CGSize, page: CGRect
    /// The middle of the sound and close buttons, when the drawing has a place for them; nil: the page's corner.
    public var buttons: CGPoint?
    /// A separate space in the drawing for the primary action. Otherwise it stays in the page.
    public var main: CGRect?
    /// Center the contents of the page horizontally and vertically.
    public var centered = false
    /// A bilingual app supplies the same scene and style IDs with new words. Only the installer changes language.
    public var languagePicker: (at: CGPoint, translate: @MainActor (StageLanguage) -> StageSpec)?
    /// Optional treatment of the complete window while the "open" effect plays. The clock is in seconds from
    /// the first audible sample. The ordinary close, silence and Reduce Motion skip it.
    public var departure: (@MainActor (_ scene: AnyView, _ style: StageStyle, _ seconds: Double, _ duration: Double) -> AnyView)?
    /// What the app does, in one line.
    public var what: String
    /// After the version and the place, and behind «Detalles».
    public var facts: [StageFact], details: [StageFact]
    /// Above the styles; nil: «¿Cómo quieres que arranque?».
    public var question: String?
    /// Under the progress.
    public var doing: String
    /// Asked every second on the welcome page and once more before installing; quick. A demonstration never asks.
    public var before: (@MainActor () -> StageWait?)?
    /// Keeps the chosen style for the app, after a real install that ended well and only then.
    public var keep: (@MainActor (StageStyle) -> Void)?
    /// Where the style is changed later, in the app; nil: «Lo cambias cuando quieras en Ajustes.». Only said with `keep` and
    /// more than one style.
    public var later: String?

    public init(language: StageLanguage = .es, styles: [StageStyle], first: String? = nil, size: CGSize = CGSize(width: 760, height: 770), page: CGRect, buttons: CGPoint? = nil, what: String,
                facts: [StageFact] = [], details: [StageFact], question: String? = nil, doing: String,
                before: (@MainActor () -> StageWait?)? = nil, keep: (@MainActor (StageStyle) -> Void)? = nil, later: String? = nil) {
        precondition(!styles.isEmpty, "an installer has at least one style")
        self.language = language
        (self.styles, self.first, self.size, self.page, self.buttons, self.what) = (styles, first, size, page, buttons, what)
        (self.facts, self.details, self.question, self.doing) = (facts, details, question, doing)
        (self.before, self.keep, self.later) = (before, keep, later)
    }
}

extension Color {
    init(stage hex: UInt32) {
        self.init(.sRGB, red: Double(hex >> 16 & 0xFF) / 255, green: Double(hex >> 8 & 0xFF) / 255, blue: Double(hex & 0xFF) / 255)
    }
}
#endif
