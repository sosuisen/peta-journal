namespace PetaBorder;

/// <summary>
/// Keeps the focus in the editor of a row that stays, while the window applies a change of the
/// rows. The list of WinUI may move the focus then, by itself: after Up, Up and Ctrl+Up, it
/// moved the focus from the editor the core edits to the editor of a row it took away, and from
/// there to no editor. The edit ended, and the keys after went to no item (#1301).
/// Only then: a move by the user, or away from an editor that leaves or hides, goes.
/// Changes are not applied inside one another: the inner one, as it ends, would let the rest of
/// the outer one move the focus.
/// </summary>
public sealed class RowsChanging
{
    private bool now;

    /// <summary>Applies a change of the rows.</summary>
    public void During(Action change)
    {
        ArgumentNullException.ThrowIfNull(change);
        now = true;
        try
        {
            change();
        }
        finally
        {
            now = false;
        }
    }

    /// <summary>
    /// Whether a move of the focus away from an editor is stopped. The editor stays when its row
    /// is still in the list, and it is shown.
    /// </summary>
    public bool KeepsFocus(bool editorStays) => now && editorStays;
}
