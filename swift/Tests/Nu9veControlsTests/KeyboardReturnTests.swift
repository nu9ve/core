#if os(macOS)
import AppKit
@testable import Nu9veControls
import Nu9veFormat
import SwiftUI
import Testing

/// Takes the keyboard, as a slider does.
private final class Taker: NSView {
    override var acceptsFirstResponder: Bool { true }
}

/// One at a time: windows of one process take the focus from each other.
@MainActor
@Suite("The keyboard after a slider", .serialized)
struct KeyboardReturnTests {
    private let window: NSWindow
    private let note = NSTextField(string: "media nota")
    private let taker = Taker(frame: NSRect(x: 0, y: 100, width: 200, height: 22))
    private let probe = PressProbeView(frame: NSRect(x: 0, y: 100, width: 200, height: 22))
    private let onSlider = NSPoint(x: 50, y: 110)

    init() {
        window = NSWindow(contentRect: NSRect(x: -4000, y: -4000, width: 400, height: 200), styleMask: [.borderless],
                          backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        KeptWindows.keep(window)
        note.frame = NSRect(x: 0, y: 0, width: 200, height: 24)
        for view in [note, probe, taker] { window.contentView?.addSubview(view) }
        KeyboardReturn.shared.add(probe)
    }

    /// The control takes the keyboard between the press and the release.
    private func use(at point: NSPoint) {
        KeyboardReturn.shared.press(in: window, at: point)
        window.makeFirstResponder(taker)
        probe.isFocused = true
        KeyboardReturn.shared.giveBack()
    }

    @Test func aNoteHalfWrittenGoesOnWhereItWas() {
        defer { window.close() }
        window.makeFirstResponder(note)
        note.currentEditor()?.selectedRange = NSRange(location: 5, length: 0)
        use(at: onSlider)
        #expect(note.currentEditor()?.selectedRange == NSRange(location: 5, length: 0))
    }

    @Test func withNobodyBeforeTheWindowHasIt() {
        defer { window.close() }
        window.makeFirstResponder(nil)
        use(at: onSlider)
        #expect(window.firstResponder === window)
    }

    @Test func whoeverHadItAndLeftIsNotLookedFor() {
        defer { window.close() }
        window.makeFirstResponder(note)
        KeyboardReturn.shared.press(in: window, at: onSlider)
        window.makeFirstResponder(taker)
        probe.isFocused = true
        note.isHidden = true
        KeyboardReturn.shared.giveBack()
        #expect(window.firstResponder === window)
    }

    @Test func reachedWithTabItKeepsTheArrows() {
        defer { window.close() }
        window.makeFirstResponder(taker)
        probe.isFocused = true
        KeyboardReturn.shared.press(in: window, at: onSlider)
        KeyboardReturn.shared.giveBack()
        #expect(window.firstResponder === taker)
    }

    @Test func aPressElsewhereIsNotOurs() {
        defer { window.close() }
        window.makeFirstResponder(note)
        use(at: NSPoint(x: 300, y: 50))
        #expect(window.firstResponder === taker)
    }

    /// The real slider: its place, its focus, and that it lets go of it.
    @Test func theSliderGivesItBack() async throws {
        defer { window.close() }
        struct Page: View {
            @FocusState var slider: Bool
            @State var value = 0.0
            let focus: Focus
            var body: some View {
                VStack {
                    TextField("Nota", text: .constant("media nota"))
                    Nu9veSlider(value: $value, spec: ParamSpec(id: "a", label: "A", min: 0, max: 1, step: 0.1, defaultValue: 0))
                        .focused($slider).frame(height: 22)
                }
                .frame(width: 300, height: 100)
                .onChange(of: slider) { _, now in focus.isOn = now }
                .onChange(of: focus.asked) { _, _ in slider = true }
            }
        }
        let focus = Focus()
        let host = NSHostingView(rootView: Page(focus: focus))
        window.contentView = host
        host.layoutSubtreeIfNeeded()
        try await Task.sleep(for: .milliseconds(100))
        func find<V: NSView>(_ view: NSView, _ type: V.Type) -> V? { (view as? V) ?? view.subviews.lazy.compactMap { find($0, type) }.first }
        let field = try #require(find(host, NSTextField.self)), place = try #require(find(host, PressProbeView.self))
        #expect(place.bounds.width == 300 && place.bounds.height == 22, "\(place.bounds)")
        window.makeFirstResponder(field)
        field.currentEditor()?.selectedRange = NSRange(location: 3, length: 2)
        try await Task.sleep(for: .milliseconds(50))
        KeyboardReturn.shared.press(in: window, at: place.convert(NSPoint(x: 150, y: 11), to: nil))
        focus.asked += 1
        try await Task.sleep(for: .milliseconds(100))
        #expect(focus.isOn && place.isFocused && field.currentEditor() == nil, "the slider has it")
        KeyboardReturn.shared.giveBack()
        try await Task.sleep(for: .milliseconds(100))
        #expect(!focus.isOn && !place.isFocused)
        #expect(field.currentEditor()?.selectedRange == NSRange(location: 3, length: 2))
    }

    @MainActor @Observable final class Focus {
        var asked = 0
        var isOn = false
    }
}
#endif
