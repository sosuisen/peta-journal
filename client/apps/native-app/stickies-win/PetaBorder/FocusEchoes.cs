namespace PetaBorder;

/// <summary>
/// Tells the GotFocus that only echoes the focus the shell gave an editor. The core knows of
/// that cursor already: it ordered it, or the shell told it of the click at once.
/// Why: the GotFocus comes later, and keys may come before it. After Shift+Up made a selection
/// in between, the window took the late GotFocus for a click in an editor during the
/// selection, and ended the selection (ADR 057, #1688).
/// </summary>
public sealed class FocusEchoes
{
    private bool waiting;

    /// <summary>
    /// The shell gave the editor the focus. An editor that <paramref name="hadFocus"/> already
    /// gets no GotFocus.
    /// </summary>
    public void Gave(bool hadFocus) => waiting = !hadFocus;

    /// <summary>The editor did not take the focus that the shell gave.</summary>
    public void Failed() => waiting = false;

    /// <summary>
    /// The editor lost the focus, or the row left it: a GotFocus after this is the user's.
    /// </summary>
    public void Forget() => waiting = false;

    /// <summary>A LostFocus came.</summary>
    public bool LostFocus(bool hasFocus)
    {
        if (hasFocus)
            return false;
        waiting = false;
        return true;
    }

    /// <summary>A GotFocus came. True when it only echoes the focus the shell gave.</summary>
    public bool GotFocus()
    {
        var echo = waiting;
        waiting = false;
        return echo;
    }
}
