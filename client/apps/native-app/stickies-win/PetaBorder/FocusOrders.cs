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

    // How many orders came with their address. The core counts its orders from 1 and gives each
    // with one request
    private ulong given;

    /// <summary>Whether the core holds the keys now (<c>keyRelayHolding</c>).</summary>
    public bool Holding { get; set; }

    /// <summary>
    /// The core ordered the cursor into the editor of the item, the first editor when it names
    /// none, with the keys it held for it.
    /// </summary>
    public void Given(uint id, string? itemId, IReadOnlyList<DeferredKey> keys)
    {
        waiting.Add(new Order(id, itemId, keys));
        given++;
    }

    /// <summary>
    /// Whether the window may carry out the order of the number now: its address and its keys
    /// are here. The number is in the view as soon as the core gives the order, and the address
    /// comes later by the main thread. An order carried out before would take the keyboard
    /// with no order to answer, and the core would hold the keys on (#1301). Waiting for the
    /// address keeps one order for both: the view, the cursor, the keys, the answer (ADR 104).
    /// </summary>
    public bool Ready(ulong number) => number <= given;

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
            return;
        var done = waiting.Take(last + 1).ToList();
        waiting.RemoveRange(0, last + 1);
        foreach (var order in done)
        {
            if (order.Keys.Count > 0 && (order.ItemId is null || order.ItemId == itemId))
                insert(order.Keys);
            answer(order.Id);
        }
    }
}
