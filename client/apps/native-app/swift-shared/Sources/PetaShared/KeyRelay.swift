import OSLog
import PetaTypes

/// The keys typed while the core moves the edit to another item, and the orders of the core to put
/// the keyboard in the field of an item (ADR 087, ADR 104 decisions 2 and 3).
///
/// While `holding` says the core holds keys, what is typed goes to the core with `hold`, and not
/// into the field that still has the keyboard. An order is answered with `answer` only once the
/// field of its item took the keyboard: it became the first responder, or it had the keyboard
/// already. The keys that the core gave with the order are played into the field first.
public final class KeyRelay {
    /// An order of the core with the number `id`, for the item `item`, and its keys.
    private struct Order {
        let id: UInt32
        let item: String
        let keys: [DeferredKey]
        /// The number of the request to put the cursor in a field when the order came, if there
        /// was one.
        let request: UInt64?
    }

    private let holding: () -> Bool
    private let hold: (DeferredKey) -> Void
    private let answer: (UInt32) -> Void

    /// The orders not answered yet, the first first.
    private var unanswered: [Order] = []

    public init(
        holding: @escaping () -> Bool, hold: @escaping (DeferredKey) -> Void, answer: @escaping (UInt32) -> Void
    ) {
        self.holding = holding
        self.hold = hold
        self.answer = answer
    }

    /// True while an order waits for the field of its item to take the keyboard.
    public var waits: Bool { !unanswered.isEmpty || answering > 0 }

    /// How many takings of the keyboard play the keys of their orders, and answer them, a turn
    /// later.
    private var answering = 0

    /// The user typed `text` where the field would take it. True when the core holds it: each
    /// letter, and a line break as the key Enter. The field takes nothing then.
    public func typed(_ text: String) -> Bool {
        guard holding() else { return false }
        for letter in text {
            hold(letter == "\n" ? KeyRelay.named("Enter") : KeyRelay.letter(letter))
        }
        return true
    }

    /// The user pressed Backspace. True when the core holds it.
    public func backspace() -> Bool {
        guard holding() else { return false }
        hold(KeyRelay.named("Backspace"))
        return true
    }

    /// The core ordered the field of `item` to take the keyboard, with the number `id`, and gave
    /// `keys` to play into it. The field answers it with `taken` once the screen carried the
    /// order out, also when it had the keyboard already. An order for no item is answered at
    /// once: no field takes the keyboard for it.
    ///
    /// An order for another item that waits is answered now: the newer order took its place, and
    /// the field of the older item takes the keyboard no more. Its keys are dropped, as
    /// stickies-win drops them, so that a named key does not act in another item. This is for
    /// now: where they go is the developer's to decide (ADR 104, 3a says that the core drops no
    /// key it held).
    ///
    /// `request` is the number of the request of the core to put the cursor in a field when the
    /// order came (`asked`). Nil says two things that this cannot tell apart: there was no
    /// request then, or the shell does not follow the requests. Any request for another item
    /// overtakes an order with nil, so a shell that calls `asked` passes the number with each
    /// order, also when there is no request yet (#1705).
    public func ordered(_ id: UInt32, item: String?, keys: [DeferredKey], request: UInt64? = nil) {
        guard let item else {
            answer(id)
            return
        }
        for other in Set(unanswered.map(\.item)) where other != item { lost(other) }
        unanswered.append(Order(id: id, item: item, keys: keys, request: request))
    }

    /// The core asks now, with the request `seq`, to put the cursor in the field of `item`. An
    /// order for another item that came before this request is answered as when its field lost
    /// the keyboard: the request overtook it, as when the user clicked another item before the
    /// field of the order took the keyboard, and the field takes the keyboard for it no more
    /// (#1575). Its keys are dropped, as for an order that a newer order took the place of.
    public func asked(_ seq: UInt64, item: String) {
        let overtaken = unanswered.filter { $0.item != item && $0.request != seq }
        for other in Set(overtaken.map(\.item)) { lost(other) }
    }

    /// The rows of the view are now those of `items`. An order for an item that is no longer
    /// in them, as one gone in a reload, is answered as when its field lost the keyboard, and
    /// its keys are dropped. An item made anew under another id is not one of them: the core
    /// moves its order to the new id.
    public func shown(_ items: Set<String>) {
        for item in Set(unanswered.map(\.item)) where !items.contains(item) { lost(item) }
    }

    /// The field of `item` took the keyboard. The keys of its orders go to `play`, and then the
    /// orders are answered: the core stops holding, or gives the keys held since with an order of
    /// its own.
    public func taken(_ item: String, play: ([DeferredKey]) -> Void) {
        let orders = unanswered.filter { $0.item == item }
        guard !orders.isEmpty else { return }
        unanswered.removeAll { $0.item == item }
        let keys = orders.flatMap(\.keys)
        if !keys.isEmpty { play(keys) }
        for order in orders { answer(order.id) }
    }

    /// The field of `item` took the keyboard. The keys of its orders go in as they were typed:
    /// the letters into the field with `insert`, and each other key, as Enter, straight to the
    /// core with `press`. A key that the core gave back is not held again (ADR 104, decision 3).
    /// The orders are answered last, once their keys are in (decision 2): a pressed key may move
    /// the edit, and the core reads at the answer where the keys it still holds go.
    ///
    /// The letters before the first other key go in at once: a keyboard reads the letters before
    /// the cursor as the field takes it. The rest, and the answer, wait for `later`, a turn of
    /// the main queue: the field may take the keyboard while the screen is drawn, and a pressed
    /// key changes what the core shows (PR #826). The core holds a key typed meanwhile, behind
    /// the keys of the order, as the order is not answered yet.
    public func taken(
        _ item: String, insert: @escaping (String) -> Void, press: @escaping (DeferredKey) -> Void,
        later: (@escaping () -> Void) -> Void
    ) {
        let orders = unanswered.filter { $0.item == item }
        guard !orders.isEmpty else { return }
        unanswered.removeAll { $0.item == item }
        let keys = orders.flatMap(\.keys)
        let letters = keys.prefix(while: KeyRelay.isLetter).map(\.key).joined()
        let rest = Array(keys.drop(while: KeyRelay.isLetter))
        if !letters.isEmpty { insert(letters) }
        guard !rest.isEmpty else {
            for order in orders { answer(order.id) }
            return
        }
        answering += 1
        later { [self] in
            play(rest, insert: insert, press: press)
            answering -= 1
            for order in orders { answer(order.id) }
        }
    }

    /// Plays keys that start with one that is not a letter. A pressed key may move the edit to
    /// another item: while the core holds then, the keys behind it are held, for the field of
    /// that item.
    private func play(_ keys: [DeferredKey], insert: (String) -> Void, press: (DeferredKey) -> Void) {
        var letters = ""
        var pressed = false
        for key in keys {
            if pressed && holding() {
                hold(key)
            } else if KeyRelay.isLetter(key) {
                letters += key.key
            } else {
                if !letters.isEmpty { insert(letters) }
                letters = ""
                press(key)
                pressed = true
            }
        }
        if !letters.isEmpty { insert(letters) }
    }

    /// Whether the core holds the key as a letter, which has no code, and not as a key such as
    /// Enter.
    private static func isLetter(_ key: DeferredKey) -> Bool {
        key.code.isEmpty
    }

    /// The field of `item` lost the keyboard. An order for it that waits is answered: the field no
    /// longer takes the keyboard for it, and the keys held for it are for no field.
    public func lost(_ item: String) {
        let orders = unanswered.filter { $0.item == item }
        unanswered.removeAll { $0.item == item }
        let keys = orders.flatMap(\.keys)
        if !keys.isEmpty {
            KeyRelay.log.notice("Dropped \(keys.count) keys held for an item that takes the keyboard no more")
        }
        for order in orders { answer(order.id) }
    }

    private static let log = Logger(subsystem: "PetaShared", category: "KeyRelay")

    /// A key that is not a letter, by the name the core keeps it under (the `key` of a keyboard
    /// event of the web).
    public static func named(_ name: String) -> DeferredKey {
        DeferredKey(key: name, code: name, shiftKey: false, ctrlKey: false, altKey: false, metaKey: false)
    }

    /// A letter, which has no code.
    public static func letter(_ letter: Character) -> DeferredKey {
        DeferredKey(key: String(letter), code: "", shiftKey: false, ctrlKey: false, altKey: false, metaKey: false)
    }
}
