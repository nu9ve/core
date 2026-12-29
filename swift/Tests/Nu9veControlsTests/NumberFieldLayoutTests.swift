#if os(macOS)
import AppKit
@testable import Nu9veControls
import Nu9veFormat
import SwiftUI
import Testing

/// Marks where the middle of its row is.
private struct Mark: NSViewRepresentable {
    final class View: NSView {}
    func makeNSView(context: Context) -> View { View() }
    func updateNSView(_ view: View, context: Context) {}
}

@MainActor
@Suite("Number field layout")
struct NumberFieldLayoutTests {
    enum Place: CaseIterable { case stack, grouped, columns }

    /// The figure stays in the middle of its row, whatever holds it: a grouped form used to lower it 2 points.
    @Test(arguments: Place.allCases) func theFigureIsInTheMiddleOfItsRow(_ place: Place) async throws {
        let spec = ParamSpec(id: "level", label: "Nivel", min: 0, max: 100, step: 1, defaultValue: 60, unit: "%")
        let row = HStack {
            Mark().frame(width: 10, height: 22)
            Color.clear.frame(width: 60, height: 22).overlay { Nu9veNumberField(value: .constant(60), spec: spec) }
        }
        let view = switch place {
        case .stack: AnyView(VStack { row })
        case .grouped: AnyView(Form { Section { LabeledContent("Nivel") { row } } }.formStyle(.grouped))
        case .columns: AnyView(Form { LabeledContent("Nivel") { row } }.formStyle(.columns))
        }
        let host = NSHostingView(rootView: view.frame(width: 400, height: 200))
        let window = NSWindow(contentRect: NSRect(x: -4000, y: -4000, width: 400, height: 200), styleMask: [.borderless],
                              backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { window.close() }
        window.contentView = host
        host.layoutSubtreeIfNeeded()
        try await Task.sleep(for: .milliseconds(100))
        let mark = try #require(Self.views(host, Mark.View.self).first), fields = Self.views(host, NSTextField.self)
        #expect(fields.count == 1, "no label of its own")
        let field = try #require(fields.first { $0.isEditable })
        let away = field.convert(field.bounds, to: host).midY - mark.convert(mark.bounds, to: host).midY
        #expect(abs(away) <= 0.5, "\(away) points")
    }

    private static func views<View: NSView>(_ view: NSView, _ type: View.Type) -> [View] {
        ((view as? View).map { [$0] } ?? []) + view.subviews.flatMap { views($0, type) }
    }
}
#endif
