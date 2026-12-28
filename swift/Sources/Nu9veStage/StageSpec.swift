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

    public init(ink: UInt32, paper: UInt32, accent: UInt32, line: UInt32, selected: UInt32,
                go: (top: UInt32, bottom: UInt32, text: UInt32), radius: Double = 7, titleFont: String? = nil, titleSize: Double = 25) {
        (self.ink, self.paper, self.accent, self.line, self.selected) = (ink, paper, accent, line, selected)
        (self.go, self.radius, self.titleFont, self.titleSize) = (go, radius, titleFont, titleSize)
    }

    var dark: Bool {
        let r = Double(paper >> 16 & 0xFF), g = Double(paper >> 8 & 0xFF), b = Double(paper & 0xFF)
        return 0.299 * r + 0.587 * g + 0.114 * b < 128
    }
}

/// Paints a scene of `StageSpec.size` points from the frame. It is called for every frame: what does not move goes in
/// views of its own, outside the canvas, so it is not drawn again. The frame is a class: read it, do not keep it.
public typealias StagePainter = @MainActor (StageFrame) -> AnyView

/// One of the ways the installer looks: the choice of the welcome page when there is more than one.
public struct StageStyle: Identifiable, Sendable {
    public var id: String, label: String, look: StageLook, track: StageTrack?
    /// The words of the main button, and what the last page says the app is.
    public var install: String, open: String, ready: String
    /// Reads the art, once per style; nil when a file is missing.
    public var scene: @MainActor @Sendable () -> StagePainter?

    public init(id: String, label: String, look: StageLook, track: StageTrack?, install: String = "Instalar", open: String = "Abrir",
                ready: String = "está listo", scene: @escaping @MainActor @Sendable () -> StagePainter?) {
        (self.id, self.label, self.look, self.track) = (id, label, look, track)
        (self.install, self.open, self.ready, self.scene) = (install, open, ready, scene)
    }
}

/// What has to end before installing, in words, like a recording. The page waits and goes on by itself.
public struct StageWait: Equatable, Sendable {
    public var title: String, text: String
    public init(title: String, text: String) { (self.title, self.text) = (title, text) }
}

public struct StageFact: Sendable {
    public var label: String, text: String
    public init(_ label: String, _ text: String) { (self.label, self.text) = (label, text) }
}

/// What an installer says and how it is shaped. The words, the art and the music are the app's.
@MainActor
public struct StageSpec {
    public var styles: [StageStyle], first: String?
    /// The drawing, in points, and where the page goes in it.
    public var size: CGSize, page: CGRect
    /// What the app does, in one line.
    public var what: String
    /// After the version and the place, and behind «Detalles».
    public var facts: [StageFact], details: [StageFact]
    public var question: String
    /// Under the progress.
    public var doing: String
    /// Asked every second on the welcome page and once more before installing; quick. A demonstration never asks.
    public var before: (@MainActor () -> StageWait?)?
    /// Keeps the chosen style for the app, after a real install that ended well and only then.
    public var keep: (@MainActor (StageStyle) -> Void)?

    public init(styles: [StageStyle], first: String? = nil, size: CGSize = CGSize(width: 760, height: 770), page: CGRect, what: String,
                facts: [StageFact] = [], details: [StageFact], question: String = "¿Cómo quieres que arranque?", doing: String,
                before: (@MainActor () -> StageWait?)? = nil, keep: (@MainActor (StageStyle) -> Void)? = nil) {
        precondition(!styles.isEmpty, "an installer has at least one style")
        (self.styles, self.first, self.size, self.page, self.what) = (styles, first, size, page, what)
        (self.facts, self.details, self.question, self.doing) = (facts, details, question, doing)
        (self.before, self.keep) = (before, keep)
    }
}

extension Color {
    init(stage hex: UInt32) {
        self.init(.sRGB, red: Double(hex >> 16 & 0xFF) / 255, green: Double(hex >> 8 & 0xFF) / 255, blue: Double(hex & 0xFF) / 255)
    }
}
#endif
