import PetaBorder
import PetaTypes
import SwiftUI
import UIKit
import XCTest

@testable import PetaJournal

/// The field of the item that is edited, drawn again with a row that the list took before the
/// last letters were typed (#1530). The list of the outline may draw a row again with what the
/// core held a moment before, as while the page moves. The model has a real core under it, and
/// the field of the item is the field of the app, in a window.
@MainActor
final class RedrawWhileTypingTests: XCTestCase {
    private static let wait: TimeInterval = 10

    private var root: URL!
    private var model: JournalModel!
    private var shown: Shown!
    private var host: UIHostingController<Drawn>!
    private var window: UIWindow!

    // Not async: the main queue, that the core tells the screen on, does not run in a wait there
    override func setUpWithError() throws {
        try super.setUpWithError()
        root = FileManager.default.temporaryDirectory.appendingPathComponent("redraw-\(UUID().uuidString)")
        // Longer than a test runs: no edit syncs by itself
        model = try JournalModel(root: root, account: FakeAccount(), afterEdit: 600)
        // A new page, with its one empty item
        model.shell.follow(.page(url: "/pages/notes"))
        // Its items, and not the rows of the journal shown before, that its items replace
        waitUntil("the page shows its item") {
            guard case .page(let page?) = model.shell.view.screen else { return false }
            let rows = model.shell.view.outline.rows
            return !rows.isEmpty && rows.allSatisfy { $0.item.pageId == page.page.id }
        }
        model.shell.edit(try XCTUnwrap(model.shell.view.outline.rows.first?.item.id))
        waitUntil("the item is edited") { editedRow != nil }
        shown = Shown(row: try XCTUnwrap(editedRow))
        host = UIHostingController(rootView: Drawn(shown: shown, shell: model.shell))
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        window = UIWindow(windowScene: scene!)
        window.frame = CGRect(x: 0, y: 0, width: 320, height: 480)
        window.rootViewController = host
        window.makeKeyAndVisible()
        waitUntil("the field is open") { field != nil }
    }

    override func tearDownWithError() throws {
        window?.isHidden = true
        window = nil
        host = nil
        model?.shell.close()
        model = nil
        try? FileManager.default.removeItem(at: root)
        try super.tearDownWithError()
    }

    /// The row that the screen draws: the test chooses it, as the list does.
    private final class Shown: ObservableObject {
        @Published var row: Row

        init(row: Row) {
            self.row = row
        }
    }

    private struct Drawn: View {
        @ObservedObject var shown: Shown
        let shell: Shell

        var body: some View {
            ItemEditor(row: shown.row, shell: shell)
        }
    }

    /// The row of the item that is edited, as the core holds it now.
    private var editedRow: Row? { model.shell.view.outline.rows.first { $0.isEditing } }

    /// The field of the app in the window.
    private var field: ItemEditor.Field? { find(in: window) }

    private func find(in view: UIView) -> ItemEditor.Field? {
        if let field = view as? ItemEditor.Field { return field }
        return view.subviews.lazy.compactMap { self.find(in: $0) }.first
    }

    /// Lets the main queue run until `holds` is true.
    private func waitUntil(_ what: String, _ holds: () -> Bool) {
        let end = Date().addingTimeInterval(RedrawWhileTypingTests.wait)
        while !holds() {
            XCTAssertLessThan(Date(), end, "waited in vain: \(what)")
            if Date() >= end { return }
            RunLoop.main.run(until: Date().addingTimeInterval(0.02))
        }
    }

    /// Types `text` into the field, as the keyboard does: the field changes, the cursor is at
    /// the end of it, and the field tells the core.
    private func type(_ text: String, into field: ItemEditor.Field) {
        field.text = text
        field.selectedRange = NSRange(location: text.utf16.count, length: 0)
        field.delegate?.textViewDidChange?(field)
    }

    /// Draws the field again with `row`, now.
    private func draw(_ row: Row) {
        shown.row = row
        host.view.setNeedsLayout()
        host.view.layoutIfNeeded()
    }

    // 入力欄に打った文とカーソルは、打つ前の行で描き直されても変わらない。
    func testTheTextTypedIntoTheFieldAndItsCursorStayWhenTheFieldIsDrawnWithARowFromBeforeTheTyping() throws {
        let field = try XCTUnwrap(field)
        type("l", into: field)
        let before = try XCTUnwrap(editedRow)
        type("line 1", into: field)

        draw(before)

        XCTAssertEqual(field.text, "line 1")
        XCTAssertEqual(field.selectedRange, NSRange(location: 6, length: 0))
    }

    // コアの本文が入力欄と違うとき（取り消しのあとなど）は、打つ前の行で描き直されても、コアの本文が入力欄に出る。
    func testTheBodyThatTheCoreHoldsShowsInTheFieldWhenTheFieldIsDrawnWithARowFromBeforeTheTyping() throws {
        let field = try XCTUnwrap(field)
        type("l", into: field)
        let before = try XCTUnwrap(editedRow)
        type("line 1", into: field)
        // The core holds another body now, as after an undo, and the field still has the typing
        model.shell.type(before.item.id, "line")

        draw(before)

        XCTAssertEqual(field.text, "line")
    }
}
