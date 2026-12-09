import AppKit
import Combine
import Foundation
import PetaCore
import PetaShared
@preconcurrency import PetaTypes

/// What one window shows, kept up to date with the core. The views draw `view` and tell this
/// what the user did. All of it runs on the main thread.
@MainActor
public final class Shell: ObservableObject {
    @Published public private(set) var view: ViewModel {
        // Not set again when it is the same: everything that watches the title would run
        didSet { if title != view.title { title = view.title } }
    }
    /// The name of what is open, as the core gives it in the view model. For a journal it is
    /// the date of the day at the top of the window, with "(Today)" behind the date of today.
    @Published public private(set) var title = ""
    /// What is open, as the URL that opens it again. `nil` when nothing was opened yet.
    @Published public private(set) var url: String?
    /// What the core asks the user now. The core waits until it is answered, and asks the
    /// next question only after that.
    @Published public private(set) var question: Question?
    private let border: Border
    /// The numbers of the bodies told to the core, by which a field takes a body of the core
    /// (ADR 104, decision 1).
    private var told = ToldBodies()
    private let clipboard: () -> String?
    private let image: () -> URL?
    private let copy: (String, String?) -> Void
    /// The address of the journal server. It serves the web frontend too, so a link that
    /// another app is to open starts with it.
    private let server: String
    private let browse: (URL) -> Void
    private let openSticky: (String) -> Void
    /// The images of the pages, from the journal server.
    public let images: AssetImages

    /// Starts a core for the journal server at `server` and opens what `url` names, or nothing
    /// when there is no URL: a page is then to be searched for. `clipboard`
    /// gives the text on the clipboard when the core asks for it, and `copy` puts text there,
    /// with the same as HTML when there is any. `image` writes the image on the clipboard to a
    /// file of its own and gives the file, or `nil` when there is no image.
    /// `browse` opens an address outside the journal, and `openSticky` asks for a new sticky
    /// with what a URL names.
    public init(
        server: String, url: String?,
        clipboard: @escaping () -> String? = { NSPasteboard.general.string(forType: .string) },
        image: @escaping () -> URL? = { PastedImage.write(from: .general) },
        copy: @escaping (String, String?) -> Void = { text, html in
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(text, forType: .string)
            // An app that takes rich text reads this, and keeps lists, bold and links
            if let html { NSPasteboard.general.setString(html, forType: .html) }
        },
        browse: @escaping (URL) -> Void = { NSWorkspace.shared.open($0) },
        openSticky: @escaping (String) -> Void = { _ in }
    ) {
        let inbox = Inbox()
        let border = Border(server: server) { requests in
            // The core calls from its own threads. The main queue keeps the requests in order
            DispatchQueue.main.async {
                MainActor.assumeIsolated { inbox.shell?.handle(requests) }
            }
        }
        self.border = border
        self.clipboard = clipboard
        self.image = image
        self.copy = copy
        self.server = server
        self.browse = browse
        self.openSticky = openSticky
        images = AssetImages(server: server)
        view = ViewModel(first: Shell.must { try border.changes() })
        title = view.title
        told.follow(view.outline.rows)
        inbox.shell = self
        if let url { open(url) }
    }

    /// Opens what the URL names. A URL that names nothing changes nothing.
    public func open(_ url: String) {
        guard (try? border.open(url)) != nil else { return }
        self.url = url
    }

    /// Back to the page that was open before, as the core keeps the history (ADR 035).
    /// Nothing happens when `view.history.canGoBack` is false.
    public func goBack() {
        turn(.back(today: Shell.today()))
    }

    /// Forward to the page that was open before `goBack`.
    public func goForward() {
        turn(.forward(today: Shell.today()))
    }

    private func turn(_ event: Event) {
        send(event)
        // The URL of the page that the core opened from its history
        if let shown = view.history.url { url = shown }
    }

    /// The local date, as `YYYY-MM-DD`.
    private static func today() -> String {
        let day = Calendar.current.dateComponents([.year, .month, .day], from: Date())
        return String(format: "%04d-%02d-%02d", day.year ?? 0, day.month ?? 0, day.day ?? 0)
    }

    /// The user clicked a link of a shown item, with the keys `held`. The core decides how it
    /// opens (ADR 083): here, in a new sticky, or in the browser. Option means nothing to it, and
    /// Control+click comes as a right click.
    public func follow(_ link: RichLink, holding held: NSEvent.ModifierFlags = []) {
        let keys = Held(
            shift: held.contains(.shift), ctrl: held.contains(.control), cmd: held.contains(.command))
        send(.linkClicked(link: link, held: keys))
    }

    private func browse(_ address: String) {
        if let url = URL(string: address) { browse(url) }
    }

    /// The window was scrolled: the row at `top` is the first that can be seen, and the rows
    /// of `shown` are drawn. A journal tells the day at the top by this, and loads the days
    /// before when the end of what it has comes near.
    public func scrolled(top: Int, shown: ClosedRange<Int>) {
        send(
            .outlineScrolled(
                scrolledFromTop: top > 0, topVisibleIndex: UInt64(top), renderedStart: UInt64(shown.lowerBound),
                renderedEnd: UInt64(shown.upperBound + 1)))
    }

    /// The day may have changed while the core could not look at the clock, as when the Mac
    /// woke: the journal of today opens the new day at once (#796).
    public func dayMayHaveChanged() {
        send(.dateMayHaveChanged)
    }

    /// The user clicked the mark of a task: its state goes one step on, as with the key.
    public func clickedTask(of itemId: String) {
        send(.taskCycle(itemId: itemId))
    }

    /// The user clicked the shown text of the item after `letter` of its letters, as
    /// `RichParagraph.start` counts them. The item is edited with the cursor at that place in
    /// its Markdown (ADR 043). The core ends the edit of another item and a selection (ADR 057).
    public func touched(_ itemId: String, letter: Int) {
        send(.editRequested(itemId: itemId, place: .shownLetter(UInt64(letter))))
    }

    /// The user clicked something in the sticky that is no item, such as the title bar or a
    /// button. The core ends a selection, unless the items are being selected by a drag.
    public func clickedOutsideItems() {
        send(.selectionClickOutside)
    }

    /// The user put the cursor in the item, `cursor` characters into its Markdown. The core
    /// ends the edit of another item and a selection (ADR 057).
    public func startEditing(_ itemId: String, at cursor: Int = 0) {
        send(.editRequested(itemId: itemId, place: .markdown(UInt64(cursor))))
    }

    /// The cursor left the item. The core saves what was typed, and the item is shown with its
    /// decoration again.
    public func finishEditing(_ itemId: String) {
        send(.editFinished(itemId: itemId))
    }

    /// The window closes, or the app ends. The text typed and still waiting for its save is
    /// saved before this returns: the moment later would never come (#766).
    public func close() {
        border.close()
    }

    /// The user changed the text of the item. The core saves it a moment later.
    public func typed(_ body: String, into itemId: String) {
        typed(.changed(itemId: itemId, body: body, told: told.next(for: itemId)))
    }

    /// The user typed into the item, and the cursor is `cursor` UTF-16 units into `body`. The
    /// core closes an opening just typed (ADR 057), and saves the body a moment later.
    public func typed(_ body: String, into itemId: String, cursor: Int) {
        typed(.typed(itemId: itemId, body: body, cursor: UInt64(max(cursor, 0)), told: told.next(for: itemId)))
    }

    /// The text put into the field of the item a moment ago, which took the number `told` then
    /// (`nextTold`). The core closes an opening just typed (ADR 057), and saves the body a
    /// moment later.
    public func typed(_ body: String, into itemId: String, cursor: Int, told number: UInt64) {
        typed(.typed(itemId: itemId, body: body, cursor: UInt64(max(cursor, 0)), told: number))
    }

    /// The number of the next body of the item, for text that goes into its field now and to the
    /// core a moment later: no row of the core writes the field over it until the core has it
    /// (ADR 104, decision 1).
    public func nextTold(for itemId: String) -> UInt64 {
        told.next(for: itemId)
    }

    /// True while the core moves the edit to another item, as after Enter until the item is
    /// split. What is typed then is for the item the edit moves to, not for the editor that
    /// still has the cursor.
    ///
    /// It reads the core afresh: an answer to an order (`keyboardTaken`) may have ended the
    /// holding a moment ago, and the render that tells the view of it comes a turn of the main
    /// queue later. A key held meanwhile would wait for an order that never comes.
    public var holdsKeys: Bool {
        refresh()
        return view.outline.keyRelayHolding
    }

    /// The user pressed a key while the core moves the edit. The core holds it, and gives it
    /// back with the order to put the cursor in the next item (`keyboardTaken`).
    public func hold(_ key: DeferredKey) {
        send(.keyHeld(key))
    }

    /// The order of the core to put the cursor in an editor, once the keys the core held for it
    /// are here (`keyboardTaken`). The order is in the view model as soon as the core gives
    /// it, and its keys come a turn of the main queue later, with its request. A screen drawn
    /// in between would carry out the order without them, and the keys would go to no editor
    /// (#1224).
    ///
    /// An order that a request for another item overtook is not ready: the core asked for another
    /// item after it, as when the user clicked another item before the editor of the order was
    /// drawn, and the order was answered then (`KeyRelay.asked`). An editor that carried it out
    /// would take the keyboard back from the newer request (#1575). The core gives some orders
    /// with no request of their own, so a request for another item that was there before the
    /// order does not overtake it.
    public var readyOrder: FocusOrder? {
        guard let order = view.outline.focusOrder, order.number <= ordersGiven else { return nil }
        if let request = view.outline.focusRequest, request.itemId != order.itemId,
            request.seq != requestWhenOrdered
        {
            return nil
        }
        return order
    }

    /// The number of the request to put the cursor in an editor when the last orders came.
    private var requestWhenOrdered: UInt64?

    /// How many orders to put the cursor in an editor came with their keys. The core counts its
    /// orders from 1, and gives each with one request (`UiOp.focusEditor`).
    @Published private var ordersGiven: UInt64 = 0

    /// The editor of the item took the keyboard: it became the first responder, or had it
    /// already. The orders for it are answered, and the core stops holding keys, or gives the
    /// keys held since with an order of its own (ADR 104, decision 2). Returns the keys that the
    /// core held for the editor, once.
    public func keyboardTaken(_ itemId: String) -> [DeferredKey] {
        var keys: [DeferredKey] = []
        relay.taken(itemId) { keys = $0 }
        return keys
    }

    /// The editor of the item took the keyboard: it became the first responder, or had it
    /// already. The keys that the core held for it go in, with `insert` for the letters and
    /// `press` for the other keys, and then its orders are answered (`KeyRelay.taken`). The
    /// screen may be drawn now: the keys pressed, and the answer, wait for the next turn of the
    /// main queue (PR #826).
    public func keyboardTaken(
        _ itemId: String, insert: @escaping (String) -> Void, press: @escaping (DeferredKey) -> Void
    ) {
        relay.taken(itemId, insert: insert, press: press) { DispatchQueue.main.async(execute: $0) }
    }

    /// The editor of the item lost the keyboard, or cannot take it. An order for it is answered:
    /// no editor takes the keyboard for it now, and the keys held for it are for no item.
    public func keyboardLost(_ itemId: String) {
        relay.lost(itemId)
    }

    /// True while an order of the core to put the cursor in an editor waits for its answer.
    public var waitsForTheKeyboard: Bool { relay.waits }

    /// The orders of the core to put the cursor in an editor, answered once that editor has the
    /// keyboard.
    private lazy var relay = KeyRelay(
        holding: { [unowned self] in view.outline.keyRelayHolding },
        hold: { [unowned self] in hold($0) },
        answer: { [unowned self] id in Shell.must { try border.answer(id, with: .done) } })

    /// The user pasted into the item, with the cursor `cursor` UTF-16 units into `body`. An
    /// image on the clipboard goes to the core as a file, which links it at the cursor. Else the
    /// text on the clipboard goes to the core, which asks the server to cut it into items (ADR
    /// 011). A raw paste puts the text into the item as it is. Nothing happens when the
    /// clipboard has neither.
    public func paste(into itemId: String, body: String, cursor: Int, raw: Bool) {
        if let file = image() {
            pasteImage(file, into: itemId, body: body, cursor: cursor)
            return
        }
        guard let text = clipboard() else { return }
        // AppKit counts in UTF-16 units, the core in characters (ADR 043)
        let chars = charsOfUtf16(text: body, units: UInt64(max(cursor, 0)))
        // The core reads no HTML yet: it pastes the text
        send(.pasteText(itemId: itemId, text: text, html: "", cursor: chars, raw: raw))
    }

    /// The user pasted the image in `file` into the item, with the cursor `cursor` UTF-16 units
    /// into `body`. The core uploads the image to the server, puts a link to it at the cursor,
    /// and deletes the file (ADR 071).
    public func pasteImage(_ file: URL, into itemId: String, body: String, cursor: Int) {
        let chars = charsOfUtf16(text: body, units: UInt64(max(cursor, 0)))
        border.pasteImage(file, into: itemId, cursor: chars)
    }

    /// The core adds the time, and counts the cursor in its own characters.
    private func typed(_ typing: Typing) {
        Shell.must { try border.typed(typing) }
        // As after `send`: a text view that reads its old text back after a key loses the key
        refresh()
    }

    /// Answers the confirmation on screen.
    /// A notice waits for no answer: it only goes away.
    public func answer(yes: Bool) {
        guard let asked = question else { return }
        question = later.isEmpty ? nil : later.removeFirst()
        if asked.kind != .notice { Shell.must { try border.answer(asked.id, with: .bool(yes)) } }
        refresh()
    }

    /// What came while another question was shown, in the order it came.
    private var later: [Question] = []

    /// A notice may come at any time: it waits behind what is shown, which may be a question
    /// that the core waits for.
    private func ask(_ asked: Question) {
        if question == nil { question = asked } else { later.append(asked) }
    }

    /// Sends what the user did to the core.
    func send(_ event: Event) {
        Shell.must { try border.send(event) }
        // Not left to the render request. It comes a turn of the main queue later, and a text
        // field that reads its old text back after a key loses the key. Some events, such as
        // the start of an edit, send no render request at all
        refresh()
    }

    /// The user pressed a key. The core decides what it means (ADR 052). False when it means
    /// nothing to the outline there, and the editor does with it what it does in any text.
    public func pressed(_ key: KeyPress) -> Bool {
        guard Shell.must({ try border.press(key) }) else { return false }
        // As after `send`: a text view that reads its old text back after a key loses the key
        refresh()
        return true
    }

    /// A step of a drag of the mouse that started on the text of an item. The core decides when
    /// the drag leaves the text and selects items, and which items.
    public func dragged(_ step: DragMove) {
        guard Shell.must({ try border.drag(step) }) else { return }
        refresh()
    }

    func handle(_ requests: [Request]) {
        var cursors: [(id: UInt32, itemId: String?, keys: [DeferredKey])] = []
        for request in requests {
            switch request.effect {
            case .render:
                refresh()
            case .navigate(let op):
                open(op.url)
            case .ui(.focusEditor(let itemId, let keys)):
                cursors.append((request.id, itemId, keys))
            case .ui(let op):
                show(op, asked: request.id)
            }
        }
        // After the render: the item to put the cursor in may have come with these very requests
        // The order itself is in the view model, as `outline.focusOrder`. It is read again
        // here: no render request has to come with the order
        // The editor of the item answers, once it has the keyboard (`keyboardTaken`): it carries
        // out the order when it is drawn, even when it has the keyboard already
        // Not answered here, even for the editor that has the keyboard: its text is drawn anew
        // only with the screen, and keys put in before would go into the text before the order
        // (as the body that a join made). An address with no number is answered by no editor:
        // the core gives every address with its number (#1700, PR #1701)
        for order in cursors {
            relay.ordered(
                order.id, item: order.itemId, keys: order.keys, request: view.outline.focusRequest?.seq)
        }
        if !cursors.isEmpty {
            requestWhenOrdered = view.outline.focusRequest?.seq
            ordersGiven += UInt64(cursors.count)
            refresh()
        }
    }

    /// Only some requests wait for an answer. The core takes an answer to any other as an error.
    private func show(_ op: UiOp, asked id: UInt32) {
        switch op {
        case .confirm(let message):
            ask(Question(id: id, message: message, kind: .confirm))
        case .confirmDestructive(let message):
            ask(Question(id: id, message: message, kind: .confirmDestructive))
        case .alert(let message):
            // As when a page of a name that cannot be made is made from the search box
            ask(Question(id: id, message: message, kind: .notice))
        // No prompt is shown. The core asks one only for a new page without a name, and this
        // app has no way to make one: its search box makes a page with the typed name
        case .prompt:
            break
        case .copyMarkdown(let markdown, let ast):
            // The HTML is for other apps (ADR 027). Its links to pages open the web frontend,
            // as those of a copy made there: this app has no address that another app opens
            let html = copiedHtml(ast: ast, appUrl: server, tagsDir: view.config.tagsDir)
            copy(markdown, html.isEmpty ? nil : html)
        case .readClipboardText:
            Shell.must { try border.answer(id, with: .text(clipboard())) }
        // A new view of the app is a new sticky (ADR 083)
        case .openNewView(let url):
            openSticky(url)
        // The bridge has put the address of the server before an address of the server
        case .openInBrowser(let address):
            browse(address)
        // `handle` answers it with the other orders of the cursor, so it never comes here
        case .focusEditor:
            break
        // It waits for no answer, and a window shows the title of the view model instead
        case .setTitle:
            break
        // It waits for no answer, and the app scrolls to no item
        case .scrollToItem:
            break
        // Never asked for yet: the app gives the core no PageDown or PageUp (#1836)
        case .scrollPage:
            break
        // Shift with an arrow asks for it (#1838). It waits for no answer, and the app scrolls
        // to no item
        case .revealItem:
            break
        // The app has no atlas, so it keeps no page seen as its atlas
        case .saveViews:
            break
        // The app writes the clipboard only for CopyMarkdown, so it began no write to give up
        case .copyFailed:
            break
        // client-native-bridge answers it with the clock, so it never reaches the app
        case .localNow:
            break
        }
    }

    /// Brings `view` up to date with what changed in the core (ADR 076). Nothing is published
    /// when nothing changed, so the views that watch the shell are not drawn again for it.
    private func refresh() {
        let changes = Shell.must { try border.changes() }
        guard !changes.isEmpty else { return }
        view.apply(changes)
        if !changes.rows.isEmpty {
            told.follow(view.outline.rows)
            relay.shown(Set(view.outline.rows.map(\.item.id)))
        }
        // An order that waits is over once the core asks for another item (#1575)
        if let request = view.outline.focusRequest { relay.asked(request.seq, item: request.itemId) }
    }

    /// Whether the field of the item takes the body of a row that tells `told`, while the input
    /// method does or does not compose a word in it (ADR 104, decision 1). Not when the field
    /// has text that the core has not taken yet.
    public func mayOverwrite(_ itemId: String, told number: UInt64, composing: Bool) -> Bool {
        told.mayOverwrite(itemId, told: number, composing: composing)
    }

    /// Runs what crosses the border. The types on both sides are generated from one source, so
    /// a failure here is a build that mixes two versions.
    private static func must<T>(_ crossing: () throws -> T) -> T {
        do {
            return try crossing()
        } catch {
            fatalError("The border cannot be crossed: \(error)")
        }
    }
}

/// Something the core asks the user and waits for, or tells the user.
public struct Question: Equatable, Identifiable {
    /// The number of the request of the core.
    public let id: UInt32
    public let message: String
    public let kind: Kind

    public enum Kind {
        /// Yes or no.
        case confirm
        /// Yes or no to something hard to undo: the dialog must answer no by default.
        case confirmDestructive
        /// Only OK: the core tells something, as why a page cannot be made, and waits for no
        /// answer.
        case notice
    }
}

/// Where the requests of the core find the shell, which is made after the core.
private final class Inbox: @unchecked Sendable {
    weak var shell: Shell?
}
