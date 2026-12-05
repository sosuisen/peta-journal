import PetaBorder
import PetaTypes
import UIKit
import XCTest

@testable import PetaJournal

/// An order of the core to put the keyboard in a field, when the field of its item has the
/// keyboard before the order comes (ADR 104, decision 2). The model has a real core under it.
/// The field is the field of the app in a window, without a list around it: nothing draws it
/// again.
@MainActor
final class OrderForTheFieldWithTheKeyboardTests: XCTestCase {
    private var root: URL!
    private var model: JournalModel!
    private var window: UIWindow!

    override func setUp() async throws {
        root = FileManager.default.temporaryDirectory.appendingPathComponent("order-\(UUID().uuidString)")
        // Longer than a test runs: no edit syncs by itself
        model = try JournalModel(root: root, account: FakeAccount(), afterEdit: 600)
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        window = UIWindow(windowScene: scene!)
        window.frame = CGRect(x: 0, y: 0, width: 320, height: 480)
        window.makeKeyAndVisible()
    }

    override func tearDown() async throws {
        window.isHidden = true
        window = nil
        model.shell.close()
        model = nil
        try? FileManager.default.removeItem(at: root)
    }

    private var shell: Shell { model.shell }

    /// Lets the main queue run until `holds` is true.
    private func waitUntil(_ what: String, _ holds: () -> Bool) {
        let end = Date().addingTimeInterval(10)
        while !holds() {
            XCTAssertLessThan(Date(), end, "waited in vain: \(what)")
            if Date() >= end { return }
            RunLoop.main.run(until: Date().addingTimeInterval(0.02))
        }
    }

    private var edited: Row? { shell.view.outline.rows.first(where: \.isEditing) }

    /// The journal of today with the items "one" and "two", and the edit in "two". Returns their
    /// IDs.
    private func oneAndTwo() -> (one: String, two: String) {
        waitUntil("the journal of today shows an item") { !shell.view.outline.rows.isEmpty }
        let one = shell.view.outline.rows[0].item.id
        shell.edit(one)
        shell.type(one, "one")
        XCTAssertTrue(shell.press(.enter, in: one, .cursor(at: 3, in: "one")))
        waitUntil("the core orders the field of the new item") {
            edited.map { $0.item.id != one } == true && shell.waitsForTheKeyboard
        }
        let two = edited!.item.id
        XCTAssertEqual(shell.keyboardTaken(two), [])
        shell.type(two, "two")
        waitUntil("the core has the two items") {
            shell.view.outline.rows.map(\.item.body).prefix(2) == ["one", "two"]
        }
        return (one, two)
    }

    // 編集が前の項目へ移るとき、その項目の欄が、コアの注文より先にキーボードを取り、そのあと描き直されなくても、注文は答えられ、コアは預かるのをやめる。
    func testAnOrderForTheFieldThatTookTheKeyboardBeforeItCameIsAnsweredWithoutARedraw() {
        let (one, two) = oneAndTwo()
        // Backspace at the start of "two" joins it to "one": the core moves the edit to "one"
        // and orders its field to take the keyboard. The order comes a turn of the main queue
        // later
        XCTAssertTrue(shell.press(.backspace, in: two, .cursor(at: 0, in: "two")))

        // Before it comes, the field of "one" takes the keyboard, while the view still has the
        // edit in "two"
        XCTAssertEqual(edited?.item.id, two, "the order came before the field took the keyboard")
        let field = ItemEditor.Field()
        let typist = ItemEditor.Typist(shell: shell)
        typist.itemId = one
        field.delegate = typist
        field.text = "one"
        window.addSubview(field)
        field.takeTheKeyboard()
        XCTAssertTrue(field.isFirstResponder)

        waitUntil("the core has the order answered") {
            edited?.item.id == one && !shell.waitsForTheKeyboard && !shell.holdsKeys
        }
        XCTAssertEqual(edited?.item.body, "onetwo")
    }
}
