using PetaTypes;

namespace PetaBorder;

/// <summary>
/// The numbers that the shell gave the bodies it told the core, the last one of each item (ADR
/// 104, decision 1). A row tells the last number that the core took for its item
/// (<c>Row.Told</c>). The field of the item takes the body of the row only when that is the last
/// number the shell gave, and no word is being composed: else the field holds text that the
/// core has not taken yet, and would lose it.
/// </summary>
public sealed class ToldBodies
{
    private Dictionary<string, ulong> last = [];

    /// <summary>The ids of the rows, as <see cref="Follow"/> last saw them.</summary>
    private List<string> shown = [];

    /// <summary>The last number given to a body of the item, 0 when none was.</summary>
    public ulong Last(string itemId) => last.GetValueOrDefault(itemId);

    /// <summary>
    /// The number of the next body of the item that the shell tells the core. It is the last
    /// number from now on, before the core has taken it: the field is not written from a row of
    /// the core that is behind it.
    /// </summary>
    public ulong Next(string itemId) => last[itemId] = Last(itemId) + 1;

    /// <summary>
    /// Whether the field of the item may take the body of a row that tells
    /// <paramref name="told"/>, while the input method does or does not compose a word in it.
    /// </summary>
    public bool MayOverwrite(string itemId, ulong told, bool composing) =>
        !composing && told == Last(itemId);

    /// <summary>
    /// Follows the rows that the shell has now. The number of an item that left them goes. An
    /// item that took a new id is in the place of the old one, with the number of the old one,
    /// as the core moves it too: the number goes to the new id.
    /// </summary>
    public void Follow(IReadOnlyList<Row> rows)
    {
        var ids = rows.Select(row => row.Item.Id).ToList();
        var before = shown.ToHashSet();
        var now = ids.ToHashSet();
        var kept = last.Where(number => now.Contains(number.Key)).ToDictionary();
        for (var place = 0; place < shown.Count && place < rows.Count; place++)
        {
            var id = shown[place];
            if (now.Contains(id))
                continue;
            if (!last.TryGetValue(id, out var number))
                continue;
            var row = rows[place];
            if (
                !before.Contains(row.Item.Id)
                && !kept.ContainsKey(row.Item.Id)
                && row.Told == number
            )
                kept[row.Item.Id] = number;
        }
        last = kept;
        shown = ids;
    }
}
