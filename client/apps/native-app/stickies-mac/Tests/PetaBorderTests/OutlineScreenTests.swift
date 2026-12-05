import AppKit
import Combine
import PetaBorder
import PetaTypes
import SwiftUI
import XCTest

@testable import PetaScreens

/// The screen in a real window, with the keys given to its editors as AppKit gives them. These
/// need a real journal server, so they are skipped without `PETA_E2E_SERVER`.
@MainActor
final class OutlineScreenTests: XCTestCase {
    private var server: JournalServer!
    private var shell: Shell!
    private var window: NSWindow!
    /// What the shell put on the clipboard.
    private var copied: String?
    /// The text on the clipboard, which a paste reads.
    private var pasteboard: String?
    /// The file that the image on the clipboard was written to, which a paste reads first.
    private var pastedImage: URL?
    /// What the shell opened in the browser.
    private var browsed: URL?
    /// What the shell asked a new sticky for.
    private var askedSticky: String?

    override func setUp() async throws {
        server = try JournalServer()
        shell = Shell(
            server: server.address, url: "/pages/screen", clipboard: { [weak self] in self?.pasteboard },
            image: { [weak self] in self?.pastedImage },
            copy: { [weak self] text, _ in self?.copied = text },
            browse: { [weak self] in self?.browsed = $0 },
            openSticky: { [weak self] in self?.askedSticky = $0 })
        try await waitUntil("the page is shown") { !self.shell.view.outline.rows.isEmpty }
        window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 600, height: 400), styleMask: [.titled],
            backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView: OutlineScreen(shell: shell))
        window.orderFrontRegardless()
        try await waitUntil("the editor of the item is there") { self.editors().count == 1 }
    }

    override func tearDown() async throws {
        // A click on a link takes no events after its own: the button that comes up would end
        // the drag of a later test. `NSApp` is nil when a skipped setUp never made the window
        while NSApplication.shared.nextEvent(
            matching: [.leftMouseUp, .leftMouseDragged], until: .distantPast, inMode: .default, dequeue: true) != nil
        {}
        window?.close()
        server?.stop()
    }

    /// Waits until `done`. A wait that fails tells `more` too, after what never happened.
    private func waitUntil(_ what: String, _ done: () -> Bool, more: (() -> String)? = nil) async throws {
        let deadline = Date().addingTimeInterval(10)
        while !done() {
            if Date() > deadline {
                XCTFail("never happened: \(what)" + (more.map { "\n\($0())" } ?? ""))
                throw CancellationError()
            }
            try await Task.sleep(nanoseconds: 10_000_000)
        }
    }

    /// The editors of the items, from the top of the window down.
    private func editors() -> [NSTextView] {
        var found: [NSTextView] = []
        func look(_ view: NSView) {
            if let editor = view as? NSTextView { found.append(editor) }
            view.subviews.forEach(look)
        }
        if let content = window.contentView { look(content) }
        return found.sorted {
            $0.convert($0.bounds, to: nil).maxY > $1.convert($1.bounds, to: nil).maxY
        }
    }

    /// The editor with the cursor, if an editor has it.
    private var focused: NSTextView? {
        window.firstResponder as? NSTextView
    }

    private func bodies() -> [String] {
        shell.view.outline.rows.map(\.item.body)
    }

    /// Puts the cursor into the editor and types.
    private func type(_ text: String, into editor: NSTextView) {
        window.makeFirstResponder(editor)
        editor.insertText(text, replacementRange: editor.selectedRange())
    }

    /// Two items: the first has links and is shown with its decoration, and the cursor is in
    /// the second, which is empty.
    private func itemWithLinksAndTheCursorInTheNext() async throws {
        let editor = editors()[0]
        type("[[Idea]] #todo [out](https://example.com/a) plain", into: editor)
        editor.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        try await waitUntil("there are two editors") { self.editors().count == 2 }
        try await waitUntil("the cursor is in the new item") { self.focused === self.editors()[1] }
        try await waitUntil("the first item is decorated") { self.editors()[0].string == "Idea #todo out plain" }
    }

    /// A click on the first letter of the word. The window of a test takes no click: `swift test`
    /// is no app, and cannot come to the front. So this does what a window does with one: it
    /// asks which view is there, gives it the cursor if the view takes it, and then hands it the
    /// click. The click is taken from the queue first, as the app takes it: it is the current
    /// event while the view gets the cursor.
    private func click(on word: String, in editor: NSTextView, holding keys: NSEvent.ModifierFlags = []) throws {
        let letter = NSRange(location: (editor.string as NSString).range(of: word).location, length: 1)
        let layout = try XCTUnwrap(editor.layoutManager)
        let container = try XCTUnwrap(editor.textContainer)
        let glyphs = layout.glyphRange(forCharacterRange: letter, actualCharacterRange: nil)
        let box = layout.boundingRect(forGlyphRange: glyphs, in: container)
        let origin = editor.textContainerOrigin
        let place = editor.convert(NSPoint(x: origin.x + box.midX, y: origin.y + box.midY), to: nil)
        func mouse(_ type: NSEvent.EventType) throws -> NSEvent {
            try XCTUnwrap(
                NSEvent.mouseEvent(
                    with: type, location: place, modifierFlags: keys, timestamp: 0,
                    windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
        }
        // A text view waits for the button to come up before it goes on
        NSApp.postEvent(try mouse(.leftMouseUp), atStart: false)
        // Before the click is the current event: the list answers for itself then
        let hit = try XCTUnwrap(window.contentView?.hitTest(place))
        NSApp.postEvent(try mouse(.leftMouseDown), atStart: true)
        let down = try XCTUnwrap(
            NSApp.nextEvent(matching: .leftMouseDown, until: .distantPast, inMode: .default, dequeue: true))
        if hit.acceptsFirstResponder { window.makeFirstResponder(hit) }
        hit.mouseDown(with: down)
    }

    // 装飾付きの項目のウィキリンクをクリックすると、そのページが付箋紙で開く。
    func testAClickOnAWikilinkOpensItsPageInTheSticky() async throws {
        try await itemWithLinksAndTheCursorInTheNext()

        try click(on: "Idea", in: editors()[0])

        try await waitUntil("the page opens") { self.shell.url == "/pages/Idea" }
        XCTAssertNil(browsed)
    }

    // 装飾付きの項目のウィキリンクをShift-クリックすると、そのページがブラウザ版で開く。付箋紙のページは変わらない。
    func testAShiftClickOnAWikilinkOpensItsPageInTheBrowser() async throws {
        try await itemWithLinksAndTheCursorInTheNext()

        try click(on: "Idea", in: editors()[0], holding: .shift)

        let address = URL(string: "\(server.address)/pages/Idea")
        try await waitUntil("the page opens in the browser") { self.browsed == address }
        XCTAssertEqual(shell.url, "/pages/screen")
    }

    // 装飾付きの項目のウィキリンクをCommand-クリックすると、そのページを開く新しい付箋紙を頼む。この付箋紙のページは変わらない。
    func testACommandClickOnAWikilinkAsksForANewStickyWithItsPage() async throws {
        try await itemWithLinksAndTheCursorInTheNext()

        try click(on: "Idea", in: editors()[0], holding: .command)

        try await waitUntil("a new sticky is asked for") { self.askedSticky == "/pages/Idea" }
        XCTAssertEqual(shell.url, "/pages/screen")
        XCTAssertNil(browsed)
    }

    // 装飾付きの項目のハッシュタグをクリックすると、タグのフォルダーにあるそのタグのページが付箋紙で開く。
    func testAClickOnAHashtagOpensThePageOfTheTagInTheSticky() async throws {
        try await itemWithLinksAndTheCursorInTheNext()
        let tags = shell.view.config.tagsDir

        try click(on: "#todo", in: editors()[0])

        try await waitUntil("the page of the tag opens") { self.shell.url == "/pages/\(tags)todo" }
        XCTAssertNil(browsed)
    }

    // 装飾付きの項目のハッシュタグをShift-クリックすると、そのタグのページがブラウザ版で開く。付箋紙のページは変わらない。
    func testAShiftClickOnAHashtagOpensThePageOfTheTagInTheBrowser() async throws {
        try await itemWithLinksAndTheCursorInTheNext()

        try click(on: "#todo", in: editors()[0], holding: .shift)

        let address = URL(string: "\(server.address)/pages/\(shell.view.config.tagsDir)todo")
        try await waitUntil("the page of the tag opens in the browser") { self.browsed == address }
        XCTAssertEqual(shell.url, "/pages/screen")
    }

    // 装飾付きの項目の外へのリンクをクリックすると、ブラウザで開く。項目は編集にならず、ページもそのままである。
    func testAClickOnALinkThatLeadsOutOpensItInTheBrowser() async throws {
        try await itemWithLinksAndTheCursorInTheNext()

        try click(on: "out", in: editors()[0])

        try await waitUntil("the link opens in the browser") { self.browsed == URL(string: "https://example.com/a") }
        XCTAssertEqual(shell.url, "/pages/screen")
        XCTAssertEqual(editors()[0].string, "Idea #todo out plain")
        XCTAssertTrue(focused === editors()[1])
    }

    // 装飾付きの項目の、リンクでない文字をクリックすると、その項目がMarkdownになって、クリックした文字のところにカーソルが入る。
    func testAClickBesideTheLinksPutsTheCursorInTheItemAtTheLetterClicked() async throws {
        try await itemWithLinksAndTheCursorInTheNext()

        try click(on: "plain", in: editors()[0])

        XCTAssertTrue(focused === editors()[0])
        let markdown = "[[Idea]] #todo [out](https://example.com/a) plain"
        XCTAssertEqual(editors()[0].string, markdown)
        // The place nearest the middle of "p", in the Markdown: before or after it
        let plain = (markdown as NSString).range(of: "plain").location
        try await waitUntil("the cursor is at the letter clicked") {
            (plain...plain + 1).contains(self.editors()[0].selectedRange().location)
        }
        XCTAssertEqual(editors()[0].selectedRange().length, 0)
        XCTAssertNil(browsed)
        XCTAssertEqual(shell.url, "/pages/screen")
    }

    // 入力した文字は、コアに届く。
    func testWhatIsTypedReachesTheCore() async throws {
        type("typed 日本語", into: editors()[0])

        XCTAssertEqual(bodies(), ["typed 日本語"])
        XCTAssertEqual(shell.view.outline.focusedItemId, shell.view.outline.rows[0].item.id)
    }

    // 変換の途中の文字は、コアに届かない。確定すると届く。
    func testTextStillBeingComposedDoesNotReachTheCore() async throws {
        let editor = editors()[0]
        window.makeFirstResponder(editor)

        editor.setMarkedText(
            "にほんご", selectedRange: NSRange(location: 4, length: 0),
            replacementRange: editor.selectedRange())
        XCTAssertEqual(bodies(), [""])
        editor.insertText("日本語", replacementRange: editor.markedRange())

        XCTAssertEqual(bodies(), ["日本語"])
    }

    // Enterは、カーソルの位置で項目を分ける。カーソルは、新しい項目の先頭に移る。
    func testEnterSplitsTheItemAndTheCursorGoesToTheNewOne() async throws {
        let editor = editors()[0]
        type("firstsecond", into: editor)
        editor.setSelectedRange(NSRange(location: 5, length: 0))

        editor.doCommand(by: #selector(NSResponder.insertNewline(_:)))

        try await waitUntil("there are two editors") { self.editors().map(\.string) == ["first", "second"] }
        try await waitUntil("the cursor is in the new item") { self.focused === self.editors()[1] }
        XCTAssertEqual(focused?.selectedRange(), NSRange(location: 0, length: 0))
        XCTAssertEqual(bodies(), ["first", "second"])
    }

    // Enterのすぐあと、項目が分かれる前に打った文字は、新しい項目に入る。
    func testWhatIsTypedRightAfterEnterGoesIntoTheNewItem() async throws {
        let editor = editors()[0]
        type("first", into: editor)

        editor.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        // The split has not been answered yet: the old editor still has the cursor
        XCTAssertTrue(focused === editor)
        editor.insertText("x", replacementRange: editor.selectedRange())

        try await waitUntil("the letter is in the new item", { self.bodies() == ["first", "x"] }, more: held)
        try await waitUntil("the cursor is in the new item", { self.focused === self.editors()[1] }, more: held)
        XCTAssertEqual(editors().map(\.string), ["first", "x"])
        XCTAssertEqual(focused?.selectedRange(), NSRange(location: 1, length: 0))
    }

    // 項目が分かれる前に打ったEnterも、新しい項目で押したことになる。その後の文字は、さらに次の項目に入る。
    func testAnEnterTypedBeforeTheSplitSplitsTheNewItem() async throws {
        let editor = editors()[0]
        type("first", into: editor)

        editor.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        editor.insertText("x", replacementRange: editor.selectedRange())
        press(36, "\r", [], in: editor)
        editor.insertText("y", replacementRange: editor.selectedRange())

        try await waitUntil("the letters are in two new items", { self.bodies() == ["first", "x", "y"] }, more: held)
        try await waitUntil("the cursor is in the last item", { self.focused === self.editors().last }, more: held)
    }

    // 項目が分かれたあと、新しい項目の入力欄がキーボードを取る前に打ったキーも、順に新しい項目で押したことになる。
    func testTheKeysTypedBeforeTheNewItemTakesTheKeyboardFollowTheKeysOfItsOrder() async throws {
        let editor = editors()[0]
        type("first", into: editor)
        editor.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        editor.insertText("x", replacementRange: editor.selectedRange())

        // Right after the order with the "x" came to the shell, before the screen carries it out:
        // the main queue runs the waits one after another, and the screen is drawn after them
        await withCheckedContinuation { (done: CheckedContinuation<Void, Never>) in
            @Sendable func typeOnceOrdered() {
                MainActor.assumeIsolated {
                    // A busy Mac may draw the screen first: the keys are typed after the order then
                    let carriedOut = editors().count == 2 && focused === editors()[1]
                    guard shell.waitsForTheKeyboard || carriedOut else {
                        return DispatchQueue.main.async(execute: typeOnceOrdered)
                    }
                    // The keys go where the keyboard is, as a user's keys do
                    let typing = focused ?? editor
                    press(36, "\r", [], in: typing)
                    typing.insertText("y", replacementRange: typing.selectedRange())
                    done.resume()
                }
            }
            DispatchQueue.main.async(execute: typeOnceOrdered)
        }

        try await waitUntil("the letters are in two new items", { self.bodies() == ["first", "x", "y"] }, more: held)
        try await waitUntil("the cursor is in the last item", { self.focused === self.editors().last }, more: held)
    }

    /// What the test of the keys held while the edit moves saw: it fails now and then in the CI,
    /// and never on a developer's Mac (#1224).
    private func held() -> String {
        let editors = editors()
        let focused = editors.firstIndex { $0 === self.focused }.map(String.init) ?? "none"
        return "items: \(bodies()), the core holds keys: \(shell.holdsKeys), editors: \(editors.count), "
            + "the editor with the cursor: \(focused), in the editors: \(editors.map(\.string)), "
            + "an order waits for its editor: \(shell.waitsForTheKeyboard)"
    }

    // 入力欄が、request でキーボードを取ったあとに、同じ項目への注文が ready になっても、その注文は、新しい request でほかの入力欄へ移ったキーボードを、あとの描き直しで取り返さない（#1575）。Enter のあとの request と注文は、別々の描き直しで入力欄に届くことがある。
    func testAnOrderReadyAfterItsEditorTookTheCursorDoesNotTakeItBackFromANewerRequest() throws {
        let cursors = Cursors()
        let texts = ShownTexts(shell: shell)
        let content = try XCTUnwrap(window.contentView)
        let first = ItemTextView(frame: NSRect(x: 0, y: 0, width: 200, height: 20))
        let second = ItemTextView(frame: NSRect(x: 0, y: 30, width: 200, height: 20))
        content.addSubview(first)
        content.addSubview(second)
        let firstEditor = Editor(shell: shell, itemId: "first", cursors: cursors, texts: texts)
        let secondEditor = Editor(shell: shell, itemId: "second", cursors: cursors, texts: texts)
        // After Enter: the request for the new item comes before its order is ready
        secondEditor.putCursor(
            in: second, request: FocusRequest(seq: 2, itemId: "second", cursor: 0, text: nil), order: nil)
        XCTAssertTrue(window.firstResponder === second)
        let order = FocusOrder(number: 1, itemId: "second")

        // Up: the core asks for the item before
        let up = FocusRequest(seq: 3, itemId: "first", cursor: 3, text: nil)
        firstEditor.putCursor(in: first, request: up, order: order)
        XCTAssertTrue(window.firstResponder === first)
        // The row of the new item is drawn again, as the core no longer counts it as edited
        secondEditor.putCursor(in: second, request: up, order: order)

        XCTAssertTrue(window.firstResponder === first, "the editor of the new item took the cursor back")
    }

    // 窓にまだない入力欄は、request をやり直すとき、そのときの request を読み直す。もう新しい request がほかの項目を名指していれば、キーボードを取らない（#1575）。
    func testAnEditorNotInItsWindowYetReadsTheRequestAgainWhenItTriesOnce() async throws {
        window.makeFirstResponder(editors()[0])
        try await waitUntil("the core asks for the first item") { self.shell.view.outline.focusRequest != nil }
        let current = try XCTUnwrap(shell.view.outline.focusRequest)
        let content = try XCTUnwrap(window.contentView)
        let view = ItemTextView(frame: NSRect(x: 0, y: 0, width: 200, height: 20))
        let editor = Editor(shell: shell, itemId: "made", cursors: Cursors(), texts: ShownTexts(shell: shell))
        XCTAssertNotEqual(current.itemId, "made")

        // The request for the new item came while its editor was not in the window yet. The core
        // has asked for another item since
        editor.putCursor(
            in: view, request: FocusRequest(seq: current.seq + 1, itemId: "made", cursor: 0, text: nil), order: nil)
        content.addSubview(view)
        await withCheckedContinuation { done in DispatchQueue.main.async { done.resume() } }

        XCTAssertFalse(window.firstResponder === view, "the editor carried out a request that is over")
    }

    // 上矢印は、前の項目へ、同じ位置のまま移る。
    func testUpGoesToTheItemBeforeAtTheSamePlace() async throws {
        // The view of the core at each change, for a failure of this test (#1575)
        let timeline = Timeline(
            shell: shell, window: window, editors: { [unowned self] in editors() },
            focused: { [unowned self] in focused })
        let editor = editors()[0]
        type("firstsecond", into: editor)
        timeline.note("typed into the first editor")
        editor.setSelectedRange(NSRange(location: 5, length: 0))
        editor.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        timeline.note("Enter")
        try await waitUntil(
            "the cursor is in the new item", { self.editors().count == 2 && self.focused === self.editors()[1] },
            more: timeline.told)
        let second = editors()[1]
        second.setSelectedRange(NSRange(location: 3, length: 0))
        timeline.note("the cursor at 3 in the second editor")

        second.doCommand(by: #selector(NSResponder.moveUp(_:)))
        timeline.note("Up")

        try await waitUntil(
            "the cursor is in the first item", { self.focused === self.editors()[0] },
            more: { timeline.told() + "\n" + self.moved() })
        XCTAssertEqual(focused?.selectedRange(), NSRange(location: 3, length: 0))
        if ProcessInfo.processInfo.environment["PETA_TIMELINE"] != nil { print(timeline.told()) }
    }

    /// What the test of an arrow across items saw: it failed now and then in the CI (#1575).
    private func moved() -> String {
        let editors = editors()
        let focused = editors.firstIndex { $0 === self.focused }.map(String.init) ?? "none"
        let outline = shell.view.outline
        let rows = outline.rows.map { "\($0.item.body)\($0.isEditing ? " (edited)" : "")" }
        let place = { (id: String) in outline.rows.firstIndex { $0.item.id == id }.map(String.init) ?? id }
        return "rows: \(rows), the core focuses: \(outline.focusedItemId.map(place) ?? "none"), "
            + "the order: \(String(describing: outline.focusOrder)), ready: \(String(describing: shell.readyOrder)), "
            + "the core holds keys: \(shell.holdsKeys), an order waits: \(shell.waitsForTheKeyboard), "
            + "the editor with the cursor: \(focused), its selection: \(String(describing: self.focused?.selectedRange())), "
            + "in the editors: \(editors.map(\.string))"
    }

    // Command+Enterは、項目をタスクにし、押すたびに状態を進める。Control+Enterも同じである。
    func testCommandEnterMakesTheItemATaskAndStepsItsState() async throws {
        let editor = editors()[0]
        type("to do", into: editor)

        press(36, "\r", [.command], in: editor)
        try await waitUntil("the item is a task") { self.shell.view.outline.rows[0].task == .notStarted }
        press(36, "\r", [.command], in: editor)
        try await waitUntil("the task is running") { self.shell.view.outline.rows[0].task == .running }
        press(36, "\r", [.control], in: editor)
        try await waitUntil("the task is done") { self.shell.view.outline.rows[0].task == .done }
        XCTAssertEqual(bodies(), ["to do"])
    }

    // Command+Oは、カーソルのあるウィキリンクのページを、付箋紙で開く。
    func testCommandOOpensThePageOfTheLinkAtTheCursor() async throws {
        let editor = editors()[0]
        type("see [[Idea]]", into: editor)
        editor.setSelectedRange(NSRange(location: 8, length: 0))

        press(Self.oKey, "o", .command, in: editor)

        try await waitUntil("the page of the link is open") { self.shell.url == "/pages/Idea" }
    }

    // 本文が見出しの1行である項目は、編集中も見出しの大きさの太字で出る。Markdownの記号はそのまま見える。見出しでなくなると、ふつうの文字に戻る。
    func testAnItemThatIsOneHeadingLineIsEditedAtTheSizeOfItsHeading() async throws {
        let editor = editors()[0]
        let usual = NSFont.systemFontSize

        type("## Title", into: editor)

        try await waitUntil("the editor has the size of a heading of the second level") {
            abs((editor.font?.pointSize ?? 0) - usual * 1.4) < 0.01
        }
        XCTAssertTrue(isBold(editor, at: 0))
        XCTAssertTrue(isBold(editor, at: 5))
        XCTAssertEqual(editor.string, "## Title")
        XCTAssertTrue(focused === editor)

        editor.insertText(" more", replacementRange: editor.selectedRange())
        XCTAssertTrue(isBold(editor, at: 10))

        editor.setSelectedRange(NSRange(location: 0, length: 3))
        editor.insertText("", replacementRange: editor.selectedRange())
        try await waitUntil("the editor has the usual size again") {
            abs((editor.font?.pointSize ?? 0) - usual) < 0.01
        }
        XCTAssertFalse(isBold(editor, at: 0))
        XCTAssertEqual(bodies(), ["Title more"])
    }

    // Tabは、文字を入れずに、項目を字下げする。
    func testTabIndentsTheItemAndTypesNothing() async throws {
        let editor = editors()[0]
        type("firstsecond", into: editor)
        editor.setSelectedRange(NSRange(location: 5, length: 0))
        editor.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        try await waitUntil("the cursor is in the new item") {
            self.editors().count == 2 && self.focused === self.editors()[1]
        }
        let second = editors()[1]
        let left = second.convert(second.bounds, to: nil).minX

        second.doCommand(by: #selector(NSResponder.insertTab(_:)))

        try await waitUntil("the second editor moved to the right") {
            self.editors().count == 2 && self.editors()[1].convert(self.editors()[1].bounds, to: nil).minX > left
        }
        XCTAssertEqual(bodies(), ["first", "second"])
    }

    // 先頭でのBackspaceは、項目を前の項目につなぐ。カーソルは、つなぎ目に置かれる。
    func testBackspaceAtTheStartJoinsTheItems() async throws {
        let editor = editors()[0]
        type("firstsecond", into: editor)
        editor.setSelectedRange(NSRange(location: 5, length: 0))
        editor.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        try await waitUntil("the cursor is in the new item") {
            self.editors().count == 2 && self.focused === self.editors()[1]
        }

        editors()[1].doCommand(by: #selector(NSResponder.deleteBackward(_:)))

        try await waitUntil("there is one editor again") { self.editors().map(\.string) == ["firstsecond"] }
        try await waitUntil("the cursor is at the joint") {
            self.focused === self.editors()[0] && self.focused?.selectedRange().location == 5
        }
    }

    /// Presses a key of the keyboard in the editor, as AppKit hands it over.
    private func press(
        _ keyCode: UInt16, _ characters: String, _ modifiers: NSEvent.ModifierFlags, in editor: NSResponder
    ) {
        let event = NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: modifiers, timestamp: 0,
            windowNumber: window.windowNumber, context: nil, characters: characters,
            charactersIgnoringModifiers: characters, isARepeat: false, keyCode: keyCode)!
        editor.keyDown(with: event)
    }

    /// Two items, "first" and "second", with the cursor in the second.
    private func twoItems() async throws {
        let editor = editors()[0]
        type("firstsecond", into: editor)
        editor.setSelectedRange(NSRange(location: 5, length: 0))
        editor.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        try await waitUntil("the cursor is in the new item") {
            self.editors().count == 2 && self.focused === self.editors()[1]
        }
    }

    private static let (returnKey, downKey, upKey, zKey, oKey): (UInt16, UInt16, UInt16, UInt16, UInt16) =
        (36, 125, 126, 6, 31)

    /// Two items: the first has text in bold, and the cursor is in the second, which is empty.
    private func boldItemAndTheCursorInTheNext() async throws {
        let editor = editors()[0]
        type("**bold** text", into: editor)
        editor.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        try await waitUntil("there are two editors") { self.editors().count == 2 }
        try await waitUntil("the cursor is in the new item") { self.focused === self.editors()[1] }
    }

    private func isBold(_ editor: NSTextView, at place: Int) -> Bool {
        let font = editor.textStorage?.attribute(.font, at: place, effectiveRange: nil) as? NSFont
        return font?.fontDescriptor.symbolicTraits.contains(.bold) ?? false
    }

    /// The color of a letter, as numbers that can be compared.
    private func color(_ editor: NSTextView, at place: Int) -> [CGFloat]? {
        let color = editor.textStorage?.attribute(.foregroundColor, at: place, effectiveRange: nil) as? NSColor
        guard let seen = color?.usingColorSpace(.sRGB) else { return nil }
        return [seen.redComponent, seen.greenComponent, seen.blueComponent, seen.alphaComponent]
            .map { ($0 * 100).rounded() / 100 }
    }

    // 装飾付きの項目の文字と、編集中の項目の文字は、同じ色である。
    func testTheTextOfAShownItemHasTheColorOfTheTextThatIsEdited() async throws {
        try await boldItemAndTheCursorInTheNext()
        try await waitUntil("the first item is decorated") { self.editors()[0].string == "bold text" }
        let edited = editors()[1]
        edited.insertText("typed", replacementRange: edited.selectedRange())

        XCTAssertNotNil(color(edited, at: 0))
        XCTAssertEqual(color(editors()[0], at: 0), color(edited, at: 0))
        XCTAssertEqual(color(editors()[0], at: 6), color(edited, at: 0))
    }

    // 編集していない項目は、装飾付きで出る。Markdownの記号は出ない。
    func testAnItemThatIsNotEditedIsShownWithItsDecoration() async throws {
        try await boldItemAndTheCursorInTheNext()

        try await waitUntil("the first item is shown without the signs of Markdown") {
            self.editors()[0].string == "bold text"
        }
        XCTAssertTrue(isBold(editors()[0], at: 0))
        XCTAssertFalse(isBold(editors()[0], at: 6))
        XCTAssertEqual(bodies(), ["**bold** text", ""])
    }

    // 装飾付きの項目にカーソルを入れると、Markdownに戻って編集できる。カーソルが出ると、また装飾付きで出る。
    func testAnItemThatGetsTheCursorIsMarkdownAgainAndIsDecoratedWhenTheCursorLeaves() async throws {
        try await boldItemAndTheCursorInTheNext()
        try await waitUntil("the first item is decorated") { self.editors()[0].string == "bold text" }

        window.makeFirstResponder(editors()[0])

        try await waitUntil("the first item is Markdown") { self.editors()[0].string == "**bold** text" }
        XCTAssertFalse(isBold(editors()[0], at: 2))
        let editor = editors()[0]
        editor.setSelectedRange(NSRange(location: (editor.string as NSString).length, length: 0))
        editor.insertText("!", replacementRange: editor.selectedRange())
        try await waitUntil("what is typed reaches the core") { self.bodies() == ["**bold** text!", ""] }

        window.makeFirstResponder(editors()[1])

        try await waitUntil("the first item is decorated again") { self.editors()[0].string == "bold text!" }
    }

    // Shift+Enterは、項目を分けずに、項目の中で改行する。
    func testShiftEnterBreaksTheLineInsideTheItem() async throws {
        let editor = editors()[0]
        type("ab", into: editor)
        editor.setSelectedRange(NSRange(location: 1, length: 0))

        press(Self.returnKey, "\r", .shift, in: editor)

        XCTAssertEqual(bodies(), ["a\nb"])
    }

    // Control+Enterは、項目をタスクにする。文字は入らない。
    func testControlEnterMakesTheItemATask() async throws {
        let editor = editors()[0]
        type("to do", into: editor)

        press(Self.returnKey, "\r", .control, in: editor)

        try await waitUntil("the item is a task") { self.shell.view.outline.rows[0].task == .notStarted }
        XCTAssertEqual(bodies(), ["to do"])
    }

    // タスクの前にも、バレットが出る。バレットのあとに、タスクの状態が並ぶ。
    func testATaskHasABulletBeforeItsState() async throws {
        let editor = editors()[0]
        type("to do", into: editor)
        XCTAssertEqual(shell.view.outline.rows[0].marks, ["•"])

        press(Self.returnKey, "\r", .control, in: editor)

        try await waitUntil("the item is a task") { self.shell.view.outline.rows[0].task == .notStarted }
        XCTAssertEqual(shell.view.outline.rows[0].marks, ["•", "☐"])
    }

    // 進行中のタスクは、横線の入った箱で出る。完了したタスクは、チェックの入った箱で出る。
    func testARunningTaskIsABoxWithALineAndADoneTaskABoxWithACheck() async throws {
        let editor = editors()[0]
        type("to do", into: editor)
        press(Self.returnKey, "\r", .control, in: editor)
        try await waitUntil("the item is a task") { self.shell.view.outline.rows[0].task == .notStarted }

        press(Self.returnKey, "\r", .control, in: editors()[0])
        try await waitUntil("the task is running") { self.shell.view.outline.rows[0].task == .running }
        XCTAssertEqual(shell.view.outline.rows[0].marks, ["•", "⊟"])

        press(Self.returnKey, "\r", .control, in: editors()[0])
        try await waitUntil("the task is done") { self.shell.view.outline.rows[0].task == .done }
        XCTAssertEqual(shell.view.outline.rows[0].marks, ["•", "☑"])
    }

    // Shift+Option+下矢印は、項目を下へ動かす。カーソルは、その項目に残る。
    func testShiftOptionDownMovesTheItemDown() async throws {
        try await twoItems()
        let first = editors()[0]
        window.makeFirstResponder(first)

        press(Self.downKey, "\u{F701}", [.shift, .option], in: first)

        try await waitUntil("the first item is below") { self.bodies() == ["second", "first"] }
        try await waitUntil("the cursor is still in it") { self.focused?.string == "first" }
    }

    // Command+上矢印は子の項目を隠し、Command+下矢印は表示する。カーソルは、文の中で動かない。
    func testCommandUpHidesTheChildrenAndCommandDownShowsThem() async throws {
        try await twoItems()
        editors()[1].doCommand(by: #selector(NSResponder.insertTab(_:)))
        let first = editors()[0]
        window.makeFirstResponder(first)
        first.setSelectedRange(NSRange(location: 3, length: 0))

        press(Self.upKey, "\u{F700}", .command, in: first)
        try await waitUntil("only the parent is shown") { self.editors().map(\.string) == ["first"] }
        press(Self.downKey, "\u{F701}", .command, in: first)
        try await waitUntil("the child is shown again") { self.editors().map(\.string) == ["first", "second"] }

        XCTAssertEqual(first.selectedRange(), NSRange(location: 3, length: 0))
    }

    // 末尾でのDeleteは、次の項目をつなぐ。
    func testDeleteAtTheEndJoinsTheNextItem() async throws {
        try await twoItems()
        let first = editors()[0]
        window.makeFirstResponder(first)
        first.setSelectedRange(NSRange(location: 5, length: 0))

        first.doCommand(by: #selector(NSResponder.deleteForward(_:)))

        try await waitUntil("there is one editor again") { self.editors().map(\.string) == ["firstsecond"] }
    }

    // 末尾の Delete で次の項目を結んだ直後に打った文字は、結んだ本文の継ぎ目に入る。結ぶ前の本文に入れて答え、次の項目の文を消すことはない（3 度目の見直しの高1）。
    func testLettersTypedRightAfterDeleteJoinsTheNextItemGoInAtTheJoint() async throws {
        try await twoItems()
        let first = editors()[0]
        window.makeFirstResponder(first)
        first.setSelectedRange(NSRange(location: 5, length: 0))

        first.doCommand(by: #selector(NSResponder.deleteForward(_:)))
        first.insertText("xy", replacementRange: first.selectedRange())

        try await waitUntil("the letters are at the joint", { self.bodies() == ["firstxysecond"] }, more: held)
        try await waitUntil("the editor shows them", { self.editors().map(\.string) == ["firstxysecond"] }, more: held)
    }

    // メニューの「取り消す」とControl+Zは、コアの操作を元に戻す。Shiftを足すと、やり直す。
    func testUndoOfTheMenuAndControlZTakeBackAChangeOfTheOutline() async throws {
        try await twoItems()
        let second = editors()[1]
        let level = shell.view.outline.rows[1].item.level
        second.doCommand(by: #selector(NSResponder.insertTab(_:)))
        XCTAssertEqual(shell.view.outline.rows[1].item.level, level + 1)

        XCTAssertTrue(second.tryToPerform(Selector(("undo:")), with: nil))
        try await waitUntil("the indent is taken back") { self.shell.view.outline.rows[1].item.level == level }
        press(Self.zKey, "z", [.control, .shift], in: second)
        try await waitUntil("the indent is made again") {
            self.shell.view.outline.rows[1].item.level == level + 1
        }
        press(Self.zKey, "z", .control, in: second)
        try await waitUntil("the indent is taken back again") {
            self.shell.view.outline.rows[1].item.level == level
        }
    }

    private static let (escapeKey, backspaceKey, cKey): (UInt16, UInt16, UInt16) = (53, 51, 8)

    private func selected() -> [String] {
        shell.view.outline.rows.filter(\.isSelected).map(\.item.body)
    }

    /// Two items, with the second one selected by Shift+Up in its editor. The keys go to what
    /// is returned, as no editor has the cursor while items are selected.
    private func secondOfTwoSelected() async throws -> NSResponder {
        try await twoItems()
        editors()[1].doCommand(by: #selector(NSResponder.moveUpAndModifySelection(_:)))
        try await waitUntil("the second item is selected and no editor has the cursor") {
            self.selected() == ["second"] && self.focused == nil && self.window.firstResponder !== self.window
        }
        return try XCTUnwrap(window.firstResponder)
    }

    // Shift+上は、項目を選ぶ。もう一度押すと選択が広がり、Escapeで選択が消える。
    func testShiftUpSelectsItemsAndEscapeEndsTheSelection() async throws {
        let keys = try await secondOfTwoSelected()

        press(Self.upKey, "\u{F700}", .shift, in: keys)
        XCTAssertEqual(selected(), ["first", "second"])
        press(Self.escapeKey, "\u{1B}", [], in: keys)

        XCTAssertEqual(selected(), [])
        XCTAssertFalse(shell.view.outline.selectionMode)
    }

    // 選んでいるあいだのBackspaceは、選んだ項目を消す。
    func testBackspaceDeletesTheSelectedItems() async throws {
        let keys = try await secondOfTwoSelected()

        press(Self.backspaceKey, "\u{7F}", [], in: keys)

        try await waitUntil("the second item is gone") { self.bodies() == ["first"] }
    }

    // 選んでいるあいだのShift+Option+上は、選んだ項目を上へ動かす。
    func testShiftOptionUpMovesTheSelectedItems() async throws {
        let keys = try await secondOfTwoSelected()

        press(Self.upKey, "\u{F700}", [.shift, .option], in: keys)

        try await waitUntil("the second item is on top") { self.bodies() == ["second", "first"] }
    }

    // 選んでいるあいだのCommand+Cと、メニューの「コピー」は、選んだ項目をクリップボードに載せる。
    func testCommandCAndCopyOfTheMenuCopyTheSelectedItems() async throws {
        let keys = try await secondOfTwoSelected()

        press(Self.cKey, "c", .command, in: keys)
        try await waitUntil("the clipboard has the item") { self.copied == "- second" }
        copied = nil
        XCTAssertTrue(keys.tryToPerform(Selector(("copy:")), with: nil))

        try await waitUntil("the clipboard has the item again") { self.copied == "- second" }
    }

    private static let vKey: UInt16 = 9

    /// Two items, "first" and "second", with the cursor at the end of the second.
    private func cursorAtTheEndOfTheSecondItem() async throws -> NSTextView {
        try await twoItems()
        let second = editors()[1]
        second.setSelectedRange(NSRange(location: 6, length: 0))
        return second
    }

    // メニューの「ペースト」は、Markdownのリストを項目に分けて、カーソルの位置に貼る。
    func testPasteOfTheMenuCutsAMarkdownListIntoItems() async throws {
        let second = try await cursorAtTheEndOfTheSecondItem()
        pasteboard = "- apple\n- pear"

        XCTAssertTrue(second.tryToPerform(Selector(("paste:")), with: nil))

        try await waitUntil("the list is two items") { self.bodies() == ["first", "secondapple", "pear"] }
    }

    // メニューの「ペースト」（Command+V）は、クリップボードの画像をサーバーのassetsに保存し、カーソルの位置にそのリンクを入れる。
    func testPasteOfTheMenuPutsALinkToTheImageOnTheClipboardAtTheCursor() async throws {
        let second = try await cursorAtTheEndOfTheSecondItem()
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("peta-test-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        pastedImage = folder.appendingPathComponent("sample.png")
        try Data([1, 2, 3]).write(to: try XCTUnwrap(pastedImage))
        pasteboard = "not this"

        XCTAssertTrue(second.tryToPerform(Selector(("paste:")), with: nil))

        try await waitUntil("the second item links the image") {
            let bodies = self.bodies()
            return bodies.count == 2 && bodies[1].hasPrefix("second![sample.png](../assets/")
        }
    }

    // Shift+Command+Vは、クリップボードの文字をそのまま項目に貼る。
    func testShiftCommandVPutsTheTextIntoTheItemAsItIs() async throws {
        let second = try await cursorAtTheEndOfTheSecondItem()
        pasteboard = "apple\n\npear"

        press(Self.vKey, "v", [.shift, .command], in: second)

        try await waitUntil("the text is in the item") { self.bodies() == ["first", "secondapple\n\npear"] }
    }

    // メニューの「ペーストしてスタイルを合わせる」も、文字をそのまま項目に貼る。
    func testPasteAndMatchStyleOfTheMenuPutsTheTextIntoTheItemAsItIs() async throws {
        let second = try await cursorAtTheEndOfTheSecondItem()
        pasteboard = "apple\n\npear"

        XCTAssertTrue(second.tryToPerform(Selector(("pasteAsPlainText:")), with: nil))

        try await waitUntil("the text is in the item") { self.bodies() == ["first", "secondapple\n\npear"] }
    }

    // 貼る位置は、絵文字のような2つのUTF-16単位の文字の後でも、カーソルの位置である。
    func testAPasteAfterAnEmojiGoesToTheCursor() async throws {
        let editor = editors()[0]
        type("😀ab", into: editor)
        editor.setSelectedRange(NSRange(location: 3, length: 0))
        pasteboard = "x"

        XCTAssertTrue(editor.tryToPerform(Selector(("paste:")), with: nil))

        try await waitUntil("the text is after the a") { self.bodies() == ["😀axb"] }
    }

    /// The level and the body of each item, as "level body".
    private func levelsAndBodies() -> [String] {
        shell.view.outline.rows.map { "\($0.item.level) \($0.item.body)" }
    }

    /// Three items: "parent", its child "child", and "third" after them, with the cursor at
    /// the end of "third".
    private func parentChildAndThird() async throws {
        type("parent", into: editors()[0])
        editors()[0].doCommand(by: #selector(NSResponder.insertNewline(_:)))
        try await waitUntil("the cursor is in the second item") {
            self.editors().count == 2 && self.focused === self.editors()[1]
        }
        let child = editors()[1]
        type("child", into: child)
        child.doCommand(by: #selector(NSResponder.insertTab(_:)))
        try await waitUntil("the second item is a child") { self.levelsAndBodies() == ["1 parent", "2 child"] }
        child.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        try await waitUntil("the cursor is in the third item") {
            self.editors().count == 3 && self.focused === self.editors()[2]
        }
        editors()[2].doCommand(by: #selector(NSResponder.insertBacktab(_:)))
        try await waitUntil("the third item is not a child") {
            self.levelsAndBodies() == ["1 parent", "2 child", "1 "]
        }
        type("third", into: editors()[2])
    }

    // 親と子を選んでコピーし、別の項目の終わりに貼り付けると、親と子の形のまま戻る。
    func testAParentAndItsChildCopiedAndPastedAtTheEndOfAnotherItemComeBackInTheirShape() async throws {
        try await parentChildAndThird()
        let parent = editors()[0]
        window.makeFirstResponder(parent)
        parent.setSelectedRange(NSRange(location: 0, length: 0))
        parent.doCommand(by: #selector(NSResponder.moveUpAndModifySelection(_:)))
        try await waitUntil("the parent and its child are selected and no editor has the cursor") {
            self.selected() == ["parent", "child"] && self.focused == nil && self.window.firstResponder !== self.window
        }
        press(Self.cKey, "c", .command, in: try XCTUnwrap(window.firstResponder))
        try await waitUntil("the clipboard has the items") { self.copied != nil }
        // The system clipboard gives a paste what the copy put on it
        pasteboard = copied
        let third = editors()[2]
        window.makeFirstResponder(third)
        third.setSelectedRange(NSRange(location: 5, length: 0))

        XCTAssertTrue(third.tryToPerform(Selector(("paste:")), with: nil))

        try await waitUntil("the parent and its child are pasted") {
            self.levelsAndBodies() == ["1 parent", "2 child", "1 thirdparent", "2 child"]
        }
    }

    // 選んでいるあいだに項目の文字をクリックすると、選択が消え、その項目に入力できる。
    func testTheCursorInAnEditorEndsTheSelection() async throws {
        _ = try await secondOfTwoSelected()
        let second = editors()[1]

        window.makeFirstResponder(second)
        second.insertText("!", replacementRange: NSRange(location: 6, length: 0))

        XCTAssertFalse(shell.view.outline.selectionMode)
        XCTAssertEqual(bodies(), ["first", "second!"])
        XCTAssertTrue(shell.view.outline.rows[1].isEditing)
    }

    /// Three items, "first", "second" and "third", with the cursor at the end of the third.
    private func threeItems() async throws {
        try await twoItems()
        let second = editors()[1]
        second.setSelectedRange(NSRange(location: (second.string as NSString).length, length: 0))
        second.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        try await waitUntil("the cursor is in the third item") {
            self.editors().count == 3 && self.focused === self.editors()[2]
        }
        type("third", into: editors()[2])
    }

    /// The middle of the view, in the window.
    private func middle(of view: NSView) -> NSPoint {
        view.convert(NSPoint(x: view.bounds.midX, y: view.bounds.midY), to: nil)
    }

    private func mouse(_ type: NSEvent.EventType, at place: NSPoint) throws -> NSEvent {
        try XCTUnwrap(
            NSEvent.mouseEvent(
                with: type, location: place, modifierFlags: [], timestamp: 0,
                windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
    }

    /// A drag that starts in the middle of the editor, goes through the places of the window
    /// and lets the button go at the last. The moves are handed over as the window does with
    /// a click: they wait in the queue of the window for the editor that tracks the mouse.
    /// The button comes up after `holding` seconds at the last place, or once `held` is true
    /// there. A `held` that never comes true lets the button go after the 10 seconds of
    /// `waitUntil`.
    private func drag(
        from editor: NSTextView, through places: [NSPoint], holding: TimeInterval = 0,
        until held: (() -> Bool)? = nil
    ) throws {
        let start = middle(of: editor)
        for place in places {
            NSApp.postEvent(try mouse(.leftMouseDragged, at: place), atStart: false)
        }
        let up = try mouse(.leftMouseUp, at: places.last ?? start)
        // A timer and not the main queue: the test runs on the main queue, which waits for the
        // editor to let the mouse go. The run loop fires timers while the editor waits
        if let held {
            // The steps of the scroll come as fast as the main thread lets them: a slow machine
            // takes fewer in the same time
            let deadline = Date().addingTimeInterval(10)
            let timer = Timer(timeInterval: 0.01, repeats: true) { timer in
                guard held() || Date() > deadline else { return }
                timer.invalidate()
                NSApp.postEvent(up, atStart: false)
            }
            RunLoop.main.add(timer, forMode: .common)
        } else if holding > 0 {
            let timer = Timer(timeInterval: holding, repeats: false) { _ in NSApp.postEvent(up, atStart: false) }
            RunLoop.main.add(timer, forMode: .common)
        } else {
            NSApp.postEvent(up, atStart: false)
        }
        if window.firstResponder !== editor { window.makeFirstResponder(editor) }
        editor.mouseDown(with: try mouse(.leftMouseDown, at: start))
    }

    // 項目のテキストから上へ出たドラッグは、その項目を選び、マウスの下の項目まで選択を広げる。打っていた文字は保存され、選んだ項目を動かしても消えない。
    func testADragOutOfTheTextOfAnItemSelectsTheItemsItGoesOver() async throws {
        try await threeItems()
        let (second, third) = (editors()[1], editors()[2])

        try drag(from: third, through: [middle(of: second)])

        try await waitUntil("the second and the third item are selected") {
            self.selected() == ["second", "third"] && self.window.firstResponder !== third
        }
        let keys = try XCTUnwrap(window.firstResponder)
        press(Self.upKey, "\u{F700}", [.shift, .option], in: keys)
        try await waitUntil("the selected items are on top") { self.bodies() == ["second", "third", "first"] }
    }

    // 項目のテキストの中のドラッグは、押した位置からマウスまでの文字を選び、項目は選ばない。
    func testADragInsideTheTextOfAnItemSelectsItsLetters() async throws {
        try await threeItems()
        let third = editors()[2]
        let start = third.convert(NSPoint(x: third.bounds.minX + 1, y: third.bounds.midY), to: nil)

        // From the middle of the editor, which is after the end of "third", to its start
        try drag(from: third, through: [start])

        XCTAssertEqual(third.selectedRange(), NSRange(location: 0, length: 5))
        XCTAssertFalse(shell.view.outline.selectionMode)
        XCTAssertTrue(focused === third)
    }

    /// The page gets `count` items more than the window can show, "item 1" and on, and is
    /// opened again in the window.
    private func longPage(_ count: Int = 40) async throws {
        guard case .page(let page?) = shell.view.screen else { throw CancellationError() }
        for n in 1...count {
            try await server.post(
                "/api/items", ["pageId": page.page.id, "position": "last", "level": 1, "body": "item \(n)"])
        }
        shell = Shell(server: server.address, url: "/pages/screen", clipboard: { nil })
        window.contentView = NSHostingView(rootView: OutlineScreen(shell: shell))
        try await waitUntil("the long page is shown") {
            self.shell.view.outline.rows.count == count + 1 && self.editors().count > 2
        }
    }

    /// The table of the list of the items, and the scroll view that holds it.
    private func list() throws -> (NSScrollView, NSTableView) {
        var found: NSTableView?
        func look(_ view: NSView) {
            if found == nil, let table = view as? NSTableView { found = table }
            view.subviews.forEach(look)
        }
        if let content = window.contentView { look(content) }
        let table = try XCTUnwrap(found)
        return (try XCTUnwrap(table.enclosingScrollView), table)
    }

    // ドラッグ選択のマウスを付箋の下端で止めると、付箋が下へスクロールし、下から出てきた項目まで選ばれる。
    func testADragSelectionHeldAtTheBottomScrollsDownAndSelectsWhatComesUp() async throws {
        try await longPage()
        let (scroll, table) = try list()
        let lastSeen = table.rows(in: table.visibleRect).upperBound - 1
        let first = editors()[1]
        // In the window, where up is up
        let (text, shown) = (first.convert(first.bounds, to: nil), scroll.convert(scroll.bounds, to: nil))
        let below = NSPoint(x: text.midX, y: text.minY - 15)
        let bottom = NSPoint(x: shown.midX, y: shown.minY + 5)

        try drag(from: first, through: [below, bottom]) {
            (self.shell.view.outline.rows.lastIndex(where: \.isSelected) ?? 0) > lastSeen
        }

        XCTAssertGreaterThan(scroll.contentView.bounds.minY, 0)
        let lastSelected = try XCTUnwrap(shell.view.outline.rows.lastIndex(where: \.isSelected))
        XCTAssertGreaterThan(lastSelected, lastSeen)
        XCTAssertFalse(shell.view.outline.rows[0].isSelected)
    }

    /// A long page, scrolled to its end. The scroll view of the list, how far it is scrolled,
    /// the first row that can be seen, and the editor of the last item.
    private func longPageAtItsEnd() async throws -> (NSScrollView, CGFloat, Int, NSTextView) {
        try await longPage()
        let (scroll, table) = try list()
        let clip = scroll.contentView
        let end = (scroll.documentView?.frame.height ?? 0) - clip.bounds.height
        clip.scroll(to: NSPoint(x: 0, y: end))
        scroll.reflectScrolledClipView(clip)
        try await waitUntil("the last item can be seen") {
            self.editors().contains { $0.string == "item 40" && !$0.visibleRect.isEmpty }
        }
        let firstSeen = table.rows(in: table.visibleRect).lowerBound
        return (scroll, end, firstSeen, try XCTUnwrap(editors().first { $0.string == "item 40" }))
    }

    // 付箋の下までスクロールしてから、ドラッグ選択のマウスを上端で止めると、付箋が上へスクロールし、上から出てきた項目まで選ばれる。
    func testADragSelectionHeldAtTheTopScrollsUpAndSelectsWhatComesDown() async throws {
        let (scroll, end, firstSeen, last) = try await longPageAtItsEnd()
        let clip = scroll.contentView
        let (text, shown) = (last.convert(last.bounds, to: nil), scroll.convert(scroll.bounds, to: nil))
        let above = NSPoint(x: text.midX, y: text.maxY + 15)
        let top = NSPoint(x: shown.midX, y: shown.maxY - 5)

        try drag(from: last, through: [above, top]) {
            (self.shell.view.outline.rows.firstIndex(where: \.isSelected) ?? firstSeen) < firstSeen
        }

        XCTAssertLessThan(clip.bounds.minY, end)
        let firstSelected = try XCTUnwrap(shell.view.outline.rows.firstIndex(where: \.isSelected))
        XCTAssertLessThan(firstSelected, firstSeen)
        XCTAssertTrue(shell.view.outline.rows[40].isSelected)
    }

    // ドラッグ選択のマウスが付箋の上の外へ出ると、見えているいちばん上の項目まで選ばれる。まだ見えていない項目は選ばれない。
    func testADragSelectionAboveTheStickyReachesTheTopItemThatCanBeSeen() async throws {
        let (scroll, _, firstSeen, last) = try await longPageAtItsEnd()
        let (text, shown) = (last.convert(last.bounds, to: nil), scroll.convert(scroll.bounds, to: nil))
        let above = NSPoint(x: text.midX, y: text.maxY + 15)
        let beyond = NSPoint(x: shown.midX, y: shown.maxY + 200)

        // The button comes up at once: no step of the scroll comes between
        try drag(from: last, through: [above, beyond])

        XCTAssertEqual(shell.view.outline.rows.firstIndex(where: \.isSelected), firstSeen)
    }

    /// The search box, when it is on screen.
    private func searchField() -> NSTextField? {
        var found: NSTextField?
        func look(_ view: NSView) {
            if let field = view as? NSTextField, field.accessibilityIdentifier() == "search" { found = field }
            view.subviews.forEach(look)
        }
        if let content = window.contentView { look(content) }
        return found
    }

    // 検索欄に入力すると、ページの候補が出る。下矢印で選び、Enterで開くと、検索欄は閉じる。
    func testTypingInTheSearchBoxFindsAPageAndEnterOpensIt() async throws {
        shell.open("/pages/apple-pie")
        try await waitUntil("the second page is shown") { self.shell.title == "apple-pie" }
        shell.open("/pages/screen")
        try await waitUntil("the first page is shown again") { self.shell.title == "screen" }
        window.contentView = NSHostingView(rootView: OutlineScreen(shell: shell, searching: true))
        try await waitUntil("the search box has the cursor") { self.searchField()?.currentEditor() != nil }
        let typing = try XCTUnwrap(searchField()?.currentEditor() as? NSTextView)

        typing.insertText("apple", replacementRange: typing.selectedRange())
        XCTAssertEqual(shell.view.search.query, "apple")
        try await waitUntil("the page is found") {
            self.shell.view.search.results.first?.title == "apple-pie"
        }
        typing.doCommand(by: #selector(NSResponder.moveDown(_:)))
        typing.doCommand(by: #selector(NSResponder.insertNewline(_:)))

        try await waitUntil("the page found is shown") { self.shell.title == "apple-pie" }
        try await waitUntil("the search box is closed") { self.searchField() == nil }
    }

    // 検索結果がウィンドウに入りきらないときも、検索欄はウィンドウの中にとどまる。
    func testTheSearchBoxStaysInsideTheWindowWhenTheResultsDoNotFit() async throws {
        for number in 1...30 {
            shell.open("/pages/berry-\(number)")
            try await waitUntil("page \(number) is shown") { self.shell.title == "berry-\(number)" }
        }
        window.contentView = NSHostingView(rootView: OutlineScreen(shell: shell, searching: true))
        try await waitUntil("the search box has the cursor") { self.searchField()?.currentEditor() != nil }
        let typing = try XCTUnwrap(searchField()?.currentEditor() as? NSTextView)

        typing.insertText("berry", replacementRange: typing.selectedRange())
        try await waitUntil("the pages are found") { self.shell.view.search.results.count > 13 }
        // The screen follows the core a moment later
        try await Task.sleep(nanoseconds: 300_000_000)

        let field = try XCTUnwrap(searchField())
        XCTAssertLessThanOrEqual(field.convert(field.bounds, to: nil).maxY, window.contentLayoutRect.maxY)
    }

    // ページのない画面には、検索欄が最初から出ていて、カーソルがそこにある。
    func testAScreenWithoutAPageStartsWithTheSearchBox() async throws {
        let empty = Shell(server: server.address, url: nil, clipboard: { nil })

        window.contentView = NSHostingView(rootView: OutlineScreen(shell: empty))

        try await waitUntil("the search box has the cursor") { self.searchField()?.currentEditor() != nil }
        XCTAssertEqual(editors().filter { $0 is NSTextView && !$0.isFieldEditor }.count, 0)
    }

    // ズームすると、項目の文字が大きくなる。等倍に戻すと、元の大きさに戻る。
    func testTheZoomMakesTheTextOfTheItemsLarger() async throws {
        let look = StickyLook()
        window.contentView = NSHostingView(rootView: OutlineScreen(shell: shell, look: look))
        try await waitUntil("the editor of the item is there") { self.editors().count == 1 }
        let size = NSFont.systemFontSize
        XCTAssertEqual(editors()[0].font?.pointSize, size)
        type("zoomed", into: editors()[0])
        let height = editors()[0].frame.height

        for _ in 0..<10 { look.zoomIn() }

        try await waitUntil("the text is twice as large") { self.editors()[0].font?.pointSize == size * 2 }
        try await waitUntil("the editor is higher") { self.editors()[0].frame.height > height * 1.5 }
        XCTAssertEqual(bodies(), ["zoomed"])
        look.resetZoom()
        try await waitUntil("the text is as large as before") { self.editors()[0].font?.pointSize == size }
    }

    /// The screen with a look that the test changes.
    private func screen(with look: StickyLook) async throws {
        window.contentView = NSHostingView(rootView: OutlineScreen(shell: shell, look: look))
        try await waitUntil("the editor of the item is there") { self.editors().count == 1 }
    }

    // 変換の途中で画面が描き直されても、変換の途中の文字は残る。
    func testTextStillBeingComposedStaysWhenTheScreenIsDrawnAgain() async throws {
        let look = StickyLook()
        try await screen(with: look)
        let editor = editors()[0]
        type("a", into: editor)
        editor.setMarkedText(
            "にほん", selectedRange: NSRange(location: 3, length: 0), replacementRange: editor.selectedRange())

        look.zoomIn()

        try await waitUntil("the text is larger") { (editor.font?.pointSize ?? 0) > NSFont.systemFontSize }
        XCTAssertTrue(editor.hasMarkedText())
        XCTAssertEqual(editor.string, "aにほん")
        XCTAssertEqual(bodies(), ["a"])
    }

    // 項目から検索欄へ移り、また項目に戻ると、項目はもう一度編集中になる。
    func testAnItemThatTheCursorComesBackToFromTheSearchBoxIsEditedAgain() async throws {
        let look = StickyLook()
        try await screen(with: look)
        type("typed", into: editors()[0])
        look.searching = true
        try await waitUntil("the search box has the cursor") { self.searchField()?.currentEditor() != nil }
        try await waitUntil("the item is not edited") { !self.shell.view.outline.rows[0].isEditing }
        XCTAssertEqual(shell.view.outline.focusedItemId, shell.view.outline.rows[0].item.id)

        // The search field has an editor of its own, above the items
        let item = try XCTUnwrap(editors().first { !$0.isFieldEditor })
        window.makeFirstResponder(item)

        try await waitUntil("the item is edited again") { self.shell.view.outline.rows[0].isEditing }
    }

    // 編集中の項目をクリックすると、カーソルはクリックした文字のそばに移る。
    func testAClickInTheMarkdownPutsTheCursorAtTheLetterClicked() async throws {
        let editor = editors()[0]
        type("alpha beta", into: editor)

        try click(on: "beta", in: editor)

        // The place nearest the middle of "b": before or after it
        XCTAssertTrue((6...7).contains(editor.selectedRange().location))
        XCTAssertEqual(editor.selectedRange().length, 0)
    }

    // 編集中の項目をShift-クリックすると、カーソルからクリックした文字までが選ばれる。
    func testAShiftClickInTheMarkdownSelectsFromTheCursorToTheLetterClicked() async throws {
        let editor = editors()[0]
        type("alpha beta", into: editor)
        editor.setSelectedRange(NSRange(location: 0, length: 0))

        try click(on: "beta", in: editor, holding: .shift)

        XCTAssertEqual(editor.selectedRange().location, 0)
        XCTAssertGreaterThanOrEqual(editor.selectedRange().length, 6)
    }

    // 編集メニューの「取り消す」と「やり直す」は、項目の中でいつも選べる。履歴はテキストではなくコアにある。
    func testUndoAndRedoOfTheMenuCanAlwaysBeChosenInAnItem() {
        let editor = editors()[0]

        for name in ["undo:", "redo:"] {
            let entry = NSMenuItem(title: name, action: Selector((name)), keyEquivalent: "")
            XCTAssertTrue(editor.validateUserInterfaceItem(entry), name)
        }
    }

    // 2行ある項目の2行目で上矢印を押すと、カーソルは項目の中で1行目へ動く。前の項目へは移らない。行の末尾からでも同じである。
    func testUpOnTheSecondLineOfAnItemStaysInTheItem() async throws {
        try await twoItems()
        let second = editors()[1]
        // The cursor is at the start of "second": a line break before it
        press(Self.returnKey, "\r", .shift, in: second)
        XCTAssertEqual(second.string, "\nsecond")

        for place in [7, 1] {
            second.setSelectedRange(NSRange(location: place, length: 0))
            second.doCommand(by: #selector(NSResponder.moveUp(_:)))

            XCTAssertTrue(focused === second, "from \(place)")
            XCTAssertEqual(second.selectedRange().location, 0, "from \(place)")
        }
    }

    // 項目の末尾の改行のあとの空の行で上矢印を押すと、カーソルは項目の中で上の行へ動く。
    func testUpOnTheEmptyLineAfterALineBreakAtTheEndStaysInTheItem() async throws {
        try await twoItems()
        let second = editors()[1]
        second.setSelectedRange(NSRange(location: 6, length: 0))
        press(Self.returnKey, "\r", .shift, in: second)
        XCTAssertEqual(second.string, "second\n")

        second.doCommand(by: #selector(NSResponder.moveUp(_:)))

        XCTAssertTrue(focused === second)
        XCTAssertLessThan(second.selectedRange().location, 7)
    }

    // 候補が出ているときに検索欄でEscapeを押すと、候補が消える。候補がないときに押すと、検索欄が閉じる。
    func testEscapeInTheSearchBoxHidesTheResultsAndThenClosesTheBox() async throws {
        window.contentView = NSHostingView(rootView: OutlineScreen(shell: shell, searching: true))
        try await waitUntil("the search box has the cursor") { self.searchField()?.currentEditor() != nil }
        let typing = try XCTUnwrap(searchField()?.currentEditor() as? NSTextView)
        typing.insertText("screen", replacementRange: typing.selectedRange())
        try await waitUntil("the results are shown") { self.shell.view.search.showDropdown }

        typing.doCommand(by: #selector(NSResponder.cancelOperation(_:)))

        XCTAssertFalse(shell.view.search.showDropdown)
        XCTAssertNotNil(searchField())
        typing.doCommand(by: #selector(NSResponder.cancelOperation(_:)))
        try await waitUntil("the search box is closed") { self.searchField() == nil }
    }

    // 検索欄でいま開いているページを選ぶと、検索欄の文字は消える。
    func testTheSearchBoxIsEmptiedWhenThePageThatIsOpenIsChosen() async throws {
        window.contentView = NSHostingView(rootView: OutlineScreen(shell: shell, searching: true))
        try await waitUntil("the search box has the cursor") { self.searchField()?.currentEditor() != nil }
        let typing = try XCTUnwrap(searchField()?.currentEditor() as? NSTextView)
        typing.insertText("screen", replacementRange: typing.selectedRange())
        try await waitUntil("the page is found") { self.shell.view.search.results.first?.title == "screen" }

        typing.doCommand(by: #selector(NSResponder.moveDown(_:)))
        typing.doCommand(by: #selector(NSResponder.insertNewline(_:)))

        try await waitUntil("the query is empty") { self.shell.view.search.query.isEmpty }
        try await waitUntil("the search box is empty") { self.searchField().map { $0.stringValue.isEmpty } ?? true }
    }

    // 付箋の下端にかかった項目の中で文字をドラッグしても、付箋はスクロールしない。項目は選ばれない。
    func testADragOfLettersInAnItemAtTheBottomEdgeDoesNotScroll() async throws {
        try await longPage()
        let (scroll, _) = try list()
        let shown = scroll.convert(scroll.bounds, to: nil)
        // The lowest editor that can be seen whole, and a place on its text in the band at the
        // bottom edge
        let editor = try XCTUnwrap(editors().last { $0.convert($0.bounds, to: nil).minY >= shown.minY })
        let text = editor.convert(editor.bounds, to: nil)
        let edge = text.minY + 2
        XCTAssertNotEqual(EdgeScroll.step(y: shown.maxY - edge, top: 0, bottom: shown.height), 0)

        try drag(from: editor, through: [NSPoint(x: text.minX + 1, y: edge)], holding: 0.5)

        XCTAssertEqual(scroll.contentView.bounds.minY, 0)
        XCTAssertFalse(shell.view.outline.selectionMode)
    }

    /// A press of the left button at the place of the window, as the window takes it from the
    /// queue. The monitors of the app see it there.
    private func press(at place: NSPoint) throws {
        NSApp.postEvent(try mouse(.leftMouseDown, at: place), atStart: true)
        let taken = try XCTUnwrap(
            NSApp.nextEvent(matching: .leftMouseDown, until: .distantPast, inMode: .default, dequeue: true))
        NSApp.sendEvent(taken)
    }

    // 選んでいるあいだに、項目のないところを押すと、選択が消える。
    func testAPressBesideTheItemsEndsTheSelection() async throws {
        _ = try await secondOfTwoSelected()

        try press(at: NSPoint(x: 300, y: 20))

        XCTAssertFalse(shell.view.outline.selectionMode)
    }

}

/// The view of the core, each time it changed, and the steps of a test, with the milliseconds since
/// the test began. A test that fails tells it, to show which change came, and which never came.
@MainActor
private final class Timeline {
    private let began = Date()
    private var lines: [String] = []
    private var watching: AnyCancellable?
    private var hearing: AnyCancellable?
    private var responding: NSKeyValueObservation?
    private let shell: Shell
    /// The order that the screen carries out, as the last line told it.
    private var ready = "none"
    private let editors: () -> [NSTextView]
    private let focused: () -> NSTextView?

    init(
        shell: Shell, window: NSWindow, editors: @escaping () -> [NSTextView], focused: @escaping () -> NSTextView?
    ) {
        self.shell = shell
        self.editors = editors
        self.focused = focused
        watching = shell.$view.sink { [weak self] view in self?.saw(view.outline) }
        // The order is ready for the screen once the shell has the request of the core for it,
        // which is no change of the view: read after any change of the shell
        hearing = shell.objectWillChange.sink { [weak self] in
            DispatchQueue.main.async { self?.sawReady() }
        }
        // Who gave an editor the cursor: the frames of the code that did it
        responding = window.observe(\.firstResponder, options: [.new]) { [weak self] _, _ in
            let frames = Thread.callStackSymbols.dropFirst(2).compactMap(Timeline.frame).prefix(12)
            MainActor.assumeIsolated {
                self?.lines.append("\(self?.at ?? "") first responder changed by: \(frames.joined(separator: " < "))")
            }
        }
    }

    /// The name of the function of a frame of the stack, for the code of the screen, SwiftUI and
    /// AppKit only.
    nonisolated private static func frame(_ symbol: String) -> String? {
        let parts = symbol.split(separator: " ", omittingEmptySubsequences: true)
        guard parts.count > 3 else { return nil }
        let module = parts[1]
        guard
            ["PetaScreens", "PetaBorder", "SwiftUI", "AppKit", "PetaBorderTests", "PetaShared"].contains(where: {
                module.hasPrefix($0)
            })
        else { return nil }
        let name = parts[3...].joined(separator: " ")
        let readable = (try? demangled(String(parts[3]))) ?? name
        return "\(module):\(readable.prefix(90))"
    }

    nonisolated private static func demangled(_ name: String) throws -> String {
        typealias Demangle =
            @convention(c) (
                UnsafePointer<CChar>?, Int, UnsafeMutablePointer<CChar>?, UnsafeMutablePointer<Int>?, UInt32
            ) -> UnsafeMutablePointer<CChar>?
        guard let handle = dlopen(nil, RTLD_NOW), let symbol = dlsym(handle, "swift_demangle") else { return name }
        let demangle = unsafeBitCast(symbol, to: Demangle.self)
        guard let result = name.withCString({ demangle($0, strlen($0), nil, nil, 0) }) else { return name }
        defer { free(result) }
        return String(cString: result)
    }

    private func sawReady() {
        let now = Timeline.told(shell.readyOrder)
        guard now != ready else { return }
        ready = now
        lines.append("\(at) ready order \(now); \(responder)")
    }

    private static func told(_ order: FocusOrder?) -> String {
        order.map { "#\($0.number) \($0.itemId.map { String($0.suffix(4)) } ?? "first")" } ?? "none"
    }

    /// A step of the test.
    func note(_ step: String) {
        lines.append("\(at) \(step); \(responder)")
    }

    /// The lines, one for each step and change.
    func told() -> String {
        "timeline:\n" + lines.joined(separator: "\n") + "\n\(at) now; \(responder)"
    }

    private func saw(_ outline: OutlineView) {
        let rows = outline.rows.map { "\($0.item.id.suffix(4))\($0.isEditing ? "*" : "") \($0.item.body)" }
        let request = outline.focusRequest.map {
            "#\($0.seq) \($0.itemId.suffix(4)) at \($0.cursor.map(String.init) ?? "-")"
        }
        let order = outline.focusOrder.map { Timeline.told($0) }
        lines.append(
            "\(at) view: rows \(rows), focused \(outline.focusedItemId.map { String($0.suffix(4)) } ?? "none"), "
                + "request \(request ?? "none"), order \(order ?? "none"), holding \(outline.keyRelayHolding); "
                + responder)
    }

    private var at: String { String(format: "%6.0f ms", Date().timeIntervalSince(began) * 1000) }

    /// Which editor has the cursor, of how many, as the window has them now: before the screen
    /// draws a change of the view that comes with this line.
    private var responder: String {
        let editors = editors()
        let index = editors.firstIndex { $0 === focused() }.map(String.init) ?? "none"
        let place = focused().map { "at \($0.selectedRange().location)" } ?? ""
        return "cursor in editor \(index) \(place) of \(editors.count) \(editors.map(\.string))"
    }
}
