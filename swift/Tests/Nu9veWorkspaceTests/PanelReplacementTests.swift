import Nu9veJSON
import Nu9veWorkspace
import XCTest

final class PanelReplacementTests: XCTestCase {
    private func layout() -> PanelLayout {
        PanelLayout(
            root: .split(horizontal: true, fractions: [0.3, 0.7], children: [
                .panel("a"),
                .split(horizontal: false, fractions: [0.62, 0.38], children: [.panel("b"), .panel("c")])
            ]),
            panels: [
                WorkspacePanel(id: "a", kind: "index"),
                WorkspacePanel(id: "b", kind: "plot", options: ["unit": .string("s")]),
                WorkspacePanel(id: "c", kind: "table", title: "Data", unknown: ["future": .bool(true)])
            ], pinned: ["a"], focused: "b", unknown: ["extension": .int(2)])
    }

    func testNewPanelKeepsSlotTreeAndFocus() throws {
        var layout = layout()
        let initial = layout
        let inserted = WorkspacePanel(id: "d", kind: "notes", options: ["lines": .int(2)])
        XCTAssertTrue(layout.replace("b", with: inserted))
        XCTAssertNil(layout.panel("b"))
        XCTAssertEqual(layout.panel("d"), inserted)
        XCTAssertEqual(layout.root, initial.root?.swapping("b", "d"))
        XCTAssertEqual(layout.focused, "d")
        XCTAssertEqual(layout.unknown, initial.unknown)
        XCTAssertEqual(layout.pinned, ["a"])
        XCTAssertTrue(layout.isValid)
        XCTAssertEqual(try PanelLayout(data: layout.data), layout)
    }

    func testExistingPanelExchangesPlacesEvenWhenHidden() {
        var layout = layout()
        layout.hidden = ["c"]
        let initial = layout
        XCTAssertTrue(layout.replace("b", with: WorkspacePanel(id: "c", kind: "ignored")))
        XCTAssertEqual(layout.panels, initial.panels)
        XCTAssertEqual(layout.root, initial.root?.swapping("b", "c"))
        XCTAssertEqual(layout.hidden, ["b"])
        XCTAssertEqual(layout.focused, "c")
        XCTAssertTrue(layout.isShown("c"))
        XCTAssertTrue(layout.replace("c", with: WorkspacePanel(id: "b", kind: "ignored")))
        XCTAssertEqual(layout, initial)
    }

    func testPinnedMissingInvalidAndSamePanelDoNothing() {
        var layout = layout()
        let initial = layout
        for (id, next) in [("a", "other"), ("b", "a"), ("absent", "c"), ("b", "b"), ("c", "bad id")] {
            XCTAssertFalse(layout.replace(id, with: WorkspacePanel(id: next, kind: "notes")))
            XCTAssertEqual(layout, initial)
        }
    }
}
