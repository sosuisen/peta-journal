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
    }

    private let holding: () -> Bool
    private let hold: (DeferredKey) -> Void
    private let answer: (UInt32) -> Void

    /// The orders not answered yet, the first first.
    private var unanswered: [Order] = []

    /// The item whose field has the keyboard, or nil.
    private var keyboardIn: String?

    public init(
        holding: @escaping () -> Bool, hold: @escaping (DeferredKey) -> Void, answer: @escaping (UInt32) -> Void
    ) {
        self.holding = holding
        self.hold = hold
        self.answer = answer
    }

    /// True while an order waits for the field of its item to take the keyboard.
    public var waits: Bool { !unanswered.isEmpty }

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
    /// `keys` to play into it. True when that field has the keyboard already: it becomes the first
    /// responder no more, so it should call `taken` by itself. An order for no item is answered at
    /// once: no field takes the keyboard for it.
    public func ordered(_ id: UInt32, item: String?, keys: [DeferredKey]) -> Bool {
        guard let item else {
            answer(id)
            return false
        }
        unanswered.append(Order(id: id, item: item, keys: keys))
        return keyboardIn == item
    }

    /// Whether the field of `item` has the keyboard.
    public func hasKeyboard(_ item: String) -> Bool { keyboardIn == item }

    /// The field of `item` took the keyboard. The keys of its orders go to `play`, and then the
    /// orders are answered: the core stops holding, or gives the keys held since with an order of
    /// its own.
    public func taken(_ item: String, play: ([DeferredKey]) -> Void) {
        keyboardIn = item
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
    /// A pressed key may move the edit to another item: while the core holds then, the keys
    /// behind it are held, for the field of that item. The orders are answered last, once their
    /// keys are in (decision 2): the core tells by then where the keys it still holds go.
    public func taken(_ item: String, insert: (String) -> Void, press: (DeferredKey) -> Void) {
        keyboardIn = item
        let orders = unanswered.filter { $0.item == item }
        guard !orders.isEmpty else { return }
        unanswered.removeAll { $0.item == item }
        var letters = ""
        var pressed = false
        for key in orders.flatMap(\.keys) {
            if pressed && holding() {
                hold(key)
            } else if key.code.isEmpty {
                letters += key.key
            } else {
                if !letters.isEmpty { insert(letters) }
                letters = ""
                press(key)
                pressed = true
            }
        }
        if !letters.isEmpty { insert(letters) }
        for order in orders { answer(order.id) }
    }

    /// The field of `item` lost the keyboard. An order for it that waits is answered: the field no
    /// longer takes the keyboard for it, and the keys held for it are for no field.
    public func lost(_ item: String) {
        if keyboardIn == item { keyboardIn = nil }
        let orders = unanswered.filter { $0.item == item }
        unanswered.removeAll { $0.item == item }
        for order in orders { answer(order.id) }
    }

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
