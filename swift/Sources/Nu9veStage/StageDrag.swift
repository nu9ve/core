#if os(macOS)
import AppKit
import SwiftUI

/// The app and the folder where it goes, to drag one onto the other inside the page. Letting go there is the same as the
/// main button: the same copy and the same checks. Nothing can be dropped outside the window.
struct StageDrag: View {
    @ObservedObject var model: StageModel
    /// What the folder is called for the person.
    let folder: String
    /// A renderer draws no AppKit views.
    let still: Bool
    @State private var lifted = false
    @State private var over = false
    private var look: StageLook { model.colors }

    var body: some View {
        HStack(spacing: 0) {
            figure(model.icon, model.install.app)
                .opacity(lifted ? 0.3 : model.canInstall ? 1 : 0.45)
                .overlay { if !still { Handle(model: model, lifted: $lifted) } }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(model.install.app)
                .accessibilityHint(model.say("Se arrastra a \(folder). También se instala con la acción «Instalar».", "Drag it to \(folder). The “Install” action installs it too."))
                .accessibilityAction(named: model.say("Instalar", "Install")) { model.begin() }
            HStack(spacing: 2) {
                ForEach(0..<3) { Image(systemName: "chevron.right").opacity(0.45 + 0.27 * Double($0)) }
            }
            .font(.system(size: 26, weight: .black)).foregroundStyle(Color(stage: look.accent)).frame(width: min(90, model.spec.page.width * 0.22))
            .accessibilityHidden(true)
            figure(Self.icon(FileManager.default.fileExists(atPath: model.install.folder.path) ? model.install.folder.path : "/Applications"), folder)
                .scaleEffect(over ? 1.08 : 1)
                .background(Color(stage: look.selected).opacity(over ? 1 : 0), in: .rect(cornerRadius: max(look.radius, 6)))
                .overlay { if !still { Place(model: model, over: $over) } }
                .accessibilityHidden(true)
        }
        .frame(maxWidth: .infinity)
        .animation(model.moves ? .easeOut(duration: 0.14) : nil, value: over)
    }

    private func figure(_ image: NSImage, _ name: String) -> some View {
        VStack(spacing: 4) {
            Image(nsImage: image).resizable().interpolation(.high).frame(width: 96, height: 96)
            Text(name).font(.system(size: 13, weight: .semibold)).lineLimit(model.spec.centered ? 3 : 1).multilineTextAlignment(.center).minimumScaleFactor(0.85)
        }
        .frame(width: min(150, model.spec.page.width * 0.39), height: model.spec.centered ? 146 : 130)
    }
    private static func icon(_ path: String) -> NSImage { NSWorkspace.shared.icon(forFile: path) }
}

private let stageApp = NSPasteboard.PasteboardType("xyz.nu9ve.stage.app")

/// Picks the app up. The window moves with its background, and this part of it must not.
private struct Handle: NSViewRepresentable {
    let model: StageModel
    @Binding var lifted: Bool
    func makeNSView(context: Context) -> HandleView { HandleView() }
    func updateNSView(_ view: HandleView, context: Context) {
        view.model = model
        view.lifted = { lifted = $0 }
    }
}

final class HandleView: NSView, NSDraggingSource {
    var model: StageModel?
    var lifted: (Bool) -> Void = { _ in }
    private var from: NSPoint?
    override var mouseDownCanMoveWindow: Bool { false }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func isAccessibilityElement() -> Bool { false }
    override func resetCursorRects() { addCursorRect(bounds, cursor: .openHand) }
    override func mouseDown(with event: NSEvent) { from = event.locationInWindow }
    override func mouseUp(with event: NSEvent) { from = nil }
    override func mouseDragged(with event: NSEvent) {
        guard let model, model.canInstall, let start = from,
              hypot(event.locationInWindow.x - start.x, event.locationInWindow.y - start.y) > 3 else { return }
        from = nil
        let board = NSPasteboardItem()
        board.setString(model.install.app, forType: stageApp)
        let item = NSDraggingItem(pasteboardWriter: board), side = min(bounds.width, bounds.height, 96)
        item.setDraggingFrame(NSRect(x: bounds.midX - side / 2, y: bounds.maxY - side, width: side, height: side),
                              contents: model.icon)
        model.effect("select")
        lifted(true)
        beginDraggingSession(with: [item], event: event, source: self).animatesToStartingPositionsOnCancelOrFail = model.moves
    }
    func draggingSession(_ session: NSDraggingSession, sourceOperationMaskFor context: NSDraggingContext) -> NSDragOperation {
        context == .withinApplication ? .copy : []
    }
    func draggingSession(_ session: NSDraggingSession, endedAt screenPoint: NSPoint, operation: NSDragOperation) { lifted(false) }
}

private struct Place: NSViewRepresentable {
    let model: StageModel
    @Binding var over: Bool
    func makeNSView(context: Context) -> PlaceView { PlaceView() }
    func updateNSView(_ view: PlaceView, context: Context) {
        view.model = model
        view.over = { over = $0 }
    }
}

/// Where it is let go. It takes only what `HandleView` of this same window brings.
final class PlaceView: NSView {
    var model: StageModel?
    var over: (Bool) -> Void = { _ in }
    override init(frame: NSRect) {
        super.init(frame: frame)
        registerForDraggedTypes([stageApp])
    }
    required init?(coder: NSCoder) { nil }
    override func isAccessibilityElement() -> Bool { false }

    func takes(_ source: Any?) -> Bool { (source as? HandleView)?.window === window && window != nil && model?.canInstall == true }
    override func draggingEntered(_ sender: any NSDraggingInfo) -> NSDragOperation {
        guard takes(sender.draggingSource) else { return [] }
        model?.effect("hover1")
        over(true)
        return .copy
    }
    override func draggingExited(_ sender: (any NSDraggingInfo)?) { over(false) }
    override func performDragOperation(_ sender: any NSDraggingInfo) -> Bool {
        over(false)
        guard takes(sender.draggingSource), let model else { return false }
        // After the drag ends: the page that holds both views goes away.
        Task { model.begin() }
        return true
    }
}
#endif
