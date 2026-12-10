namespace PetaBorder;

/// <summary>Whether the window applies a change of the rows now.</summary>
public sealed class RowsChanging
{
    /// <summary>Applies a change of the rows.</summary>
    public void During(Action change) => change();

    /// <summary>Whether a move of the focus away from an editor is stopped.</summary>
    public bool KeepsFocus(bool editorStays) => true;
}
