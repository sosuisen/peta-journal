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
    private readonly Dictionary<string, ulong> last = [];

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
}
