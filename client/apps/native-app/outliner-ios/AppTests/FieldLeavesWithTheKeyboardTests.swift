import PetaBorder
import PetaTypes
import SwiftUI
import UIKit
import XCTest

@testable import PetaJournal

/// The field of the item that is edited leaves the screen with the keyboard, as when the
/// keyboard comes up over an item at the bottom of a long page (#792). The keeper has the
/// keyboard until the field is back (#1265). The model has a real core under it, and the field
/// and the keeper are those of the app, in a window.
@MainActor
final class FieldLeavesWithTheKeyboardTests: XCTestCase {
    private static let wait: TimeInterval = 10

    private var root: URL!
    private var model: JournalModel!
    private var host: UIHostingController<Drawn>!
    private var window: UIWindow!

    // Not async: the main queue, that the core tells the screen on, does not run in a wait there
    override func setUpWithError() throws {
        try super.setUpWithError()
        root = FileManager.default.temporaryDirectory.appendingPathComponent("leaves-\(UUID().uuidString)")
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
        host = UIHostingController(rootView: Drawn(shell: model.shell))
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        window = UIWindow(windowScene: scene!)
        window.frame = CGRect(x: 0, y: 0, width: 320, height: 480)
        window.rootViewController = host
        window.makeKeyAndVisible()
        waitUntil("the field has the keyboard") { field?.isFirstResponder == true }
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

    /// The edited item and the keeper, as the screen of the app has them.
    private struct Drawn: View {
        @ObservedObject var shell: Shell

        var body: some View {
            VStack {
                KeyboardKeeping().frame(width: 1, height: 1)
                if let row = shell.view.outline.rows.first(where: { $0.isEditing }) {
                    ItemEditor(row: row, shell: shell)
                }
            }
        }
    }

    /// The row of the item that is edited, as the core holds it now.
    private var editedRow: Row? { model.shell.view.outline.rows.first { $0.isEditing } }

    private var field: ItemEditor.Field? { find(in: window) }
    private var keeper: KeyboardKeeper? { find(in: window) }

    private func find<View: UIView>(in view: UIView) -> View? {
        if let found = view as? View { return found }
        return view.subviews.lazy.compactMap { self.find(in: $0) }.first
    }

    /// Lets the main queue run until `holds` is true.
    private func waitUntil(_ what: String, _ holds: () -> Bool) {
        let end = Date().addingTimeInterval(FieldLeavesWithTheKeyboardTests.wait)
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

    /// The list takes the field off the screen, and the keeper takes the keyboard. The list
    /// keeps the field and its typist meanwhile, to show it again when the item is back: it
    /// only takes it out of the window, and SwiftUI does not take it down.
    private func fieldLeaves() throws {
        try XCTUnwrap(field).removeFromSuperview()
        waitUntil("the keeper has the keyboard") { keeper?.isFirstResponder == true }
    }

    // 編集中の入力欄がキーボードを持ったまま画面を離れると、預かり役は、カーソルの前の文字を持つ。キーボードはそれを読むので、日本語のキーボードの空白は全角にならない。
    func testTheKeeperHasTheLettersBeforeTheCursorWhenTheEditedFieldLeavesTheScreenWithTheKeyboard() throws {
        type("line", into: try XCTUnwrap(field))

        try fieldLeaves()

        let keeper = try XCTUnwrap(keeper)
        XCTAssertEqual(keeper.text, "line")
        XCTAssertEqual(keeper.selectedRange, NSRange(location: 4, length: 0))
    }

    /// The body of the edited item, as the core holds it.
    private var body: String? { editedRow?.item.body }

    // 入力欄が画面を離れている間に打った文字は、カーソルの位置に入る。預かり役が持つ前の文字は、二度入らない。
    func testWhatIsTypedWhileTheEditedFieldIsOffTheScreenGoesInAtTheCursorOnce() throws {
        type("line", into: try XCTUnwrap(field))
        try fieldLeaves()

        try XCTUnwrap(keeper).insertText(" ")

        XCTAssertEqual(body, "line ")
    }

    // 入力欄が画面を離れている間のBackspaceは、カーソルの前の1文字を消す。
    func testBackspaceWhileTheEditedFieldIsOffTheScreenTakesTheLetterBeforeTheCursor() throws {
        type("line", into: try XCTUnwrap(field))
        try fieldLeaves()

        try XCTUnwrap(keeper).deleteBackward()

        XCTAssertEqual(body, "lin")
    }
}
