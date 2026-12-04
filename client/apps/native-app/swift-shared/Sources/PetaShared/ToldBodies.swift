@preconcurrency import PetaTypes

/// The numbers that the shell gave the bodies it told the core, the last one of each item (ADR
/// 104, decision 1). A row tells the last number that the core took for its item (`Row.told`).
/// The field of the item takes the body of the row only when that is the last number the shell
/// gave, and no word is being composed: else the field holds text that the core has not taken
/// yet, and would lose it.
///
/// An item without a number is at 0, as a new item is. The number moves with the item when the
/// item takes a new id, and goes when the item leaves the rows, as when another page opens.
public struct ToldBodies: Equatable {
    private var last: [String: UInt64] = [:]
    /// The ids of the rows, as `follow` last saw them.
    private var shown: [String] = []

    public init() {}

    /// The last number given to a body of the item, 0 when none was.
    public func last(of itemId: String) -> UInt64 {
        last[itemId] ?? 0
    }

    /// The number of the next body of the item that the shell tells the core. It is the last
    /// number from now on, before the core has taken it: the field is not written from a row
    /// of the core that is behind it.
    public mutating func next(for itemId: String) -> UInt64 {
        let number = last(of: itemId) + 1
        last[itemId] = number
        return number
    }

    /// Whether the field of the item may take the body of a row that tells `told`, while the
    /// input method does or does not compose a word in it.
    public func mayOverwrite(_ itemId: String, told: UInt64, composing: Bool) -> Bool {
        !composing && told == last(of: itemId)
    }

    /// Whether the field of the item of `row` may take its body.
    public func mayOverwrite(with row: Row, composing: Bool) -> Bool {
        mayOverwrite(row.item.id, told: row.told, composing: composing)
    }

    /// Follows the rows that the shell has now. The number of an item that left them goes. An
    /// item that took a new id is in the place of the old one, with the number of the old one,
    /// as the core moves it too: the number goes to the new id.
    public mutating func follow(_ rows: [Row]) {
        let ids = rows.map(\.item.id)
        defer { shown = ids }
        guard !last.isEmpty else { return }
        let now = Set(ids)
        let before = Set(shown)
        var kept = last.filter { now.contains($0.key) }
        for (place, id) in shown.enumerated() where !now.contains(id) {
            guard let number = last[id], place < rows.count else { continue }
            let row = rows[place]
            if !before.contains(row.item.id), kept[row.item.id] == nil, row.told == number {
                kept[row.item.id] = number
            }
        }
        last = kept
    }
}
