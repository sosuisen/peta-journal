using PetaTypes;

namespace PetaBorder;

/// <summary>
/// The orders of the core to put the cursor in an editor that wait for an answer, and the keys
/// that the core holds for them (ADR 087, ADR 104 decisions 2 and 3). An order is answered when
/// the field of its editor took the keyboard, and not before: a key typed in between would go
/// to no field. While the core moves the edit to another item, a key goes to the core, which
/// gives it back with its next order.
/// </summary>
/// <param name="hold">Gives the core a key to hold (<c>Event.KeyHeld</c>).</param>
/// <param name="answer">Answers the request of an order (<c>UiOutput.Done</c>).</param>
public sealed class FocusOrders(Action<DeferredKey> hold, Action<uint> answer)
{
    private sealed record Order(uint Id, string? ItemId, IReadOnlyList<DeferredKey> Keys);

    private readonly List<Order> waiting = [];

    // A field that took the keyboard when no order waited for it, and how keys go into it. The
    // window may carry out an order before its address comes: the number of the order is in
    // the view at once, and the address comes later by the main thread (#1301)
    private (string ItemId, Action<IReadOnlyList<DeferredKey>> Insert)? early;

    /// <summary>Whether the core holds the keys now (<c>keyRelayHolding</c>).</summary>
    public bool Holding { get; set; }

    /// <summary>
    /// The core ordered the cursor into the editor of the item, the first editor when it names
    /// none, with the keys it held for it.
    /// </summary>
    public void Given(uint id, string? itemId, IReadOnlyList<DeferredKey> keys)
    {
        waiting.Add(new Order(id, itemId, keys));
        if (early is var (field, insert))
            KeyboardTaken(field, insert);
    }

    /// <summary>
    /// The user pressed a key. True when the core holds it: then it must not go to the field
    /// that has the keyboard now.
    /// </summary>
    public bool Pressed(DeferredKey key)
    {
        if (!Holding)
            return false;
        hold(key);
        return true;
    }

    /// <summary>
    /// The field of the item took the keyboard. The keys of the orders for it go into it, by
    /// <paramref name="insert"/>, and then the orders are answered. An order before them that
    /// waits for another editor is answered too: a later order took its place.
    /// </summary>
    public void KeyboardTaken(string itemId, Action<IReadOnlyList<DeferredKey>> insert)
    {
        var last = waiting.FindLastIndex(order => order.ItemId is null || order.ItemId == itemId);
        if (last < 0)
        {
            early = (itemId, insert);
            return;
        }
        early = null;
        var done = waiting.Take(last + 1).ToList();
        waiting.RemoveRange(0, last + 1);
        foreach (var order in done)
        {
            if (order.Keys.Count > 0 && (order.ItemId is null || order.ItemId == itemId))
                insert(order.Keys);
            answer(order.Id);
        }
    }

    /// <summary>The field of the item lost the keyboard.</summary>
    public void KeyboardLeft(string itemId)
    {
        if (early?.ItemId == itemId)
            early = null;
    }
}
