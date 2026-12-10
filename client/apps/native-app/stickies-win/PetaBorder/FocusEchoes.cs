namespace PetaBorder;

/// <summary>What a GotFocus of an editor means.</summary>
public enum GotFocusIs
{
    /// <summary>The user put the cursor in the editor: the core is told.</summary>
    Users,

    /// <summary>It echoes the focus the shell gave: the core knows of that cursor already.</summary>
    Echo,

    /// <summary>It is about a focus the editor has lost again: nothing is told.</summary>
    Old,
}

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

    /// <summary>A GotFocus came.</summary>
    public GotFocusIs GotFocus(bool hasFocus)
    {
        if (!hasFocus)
            return GotFocusIs.Old;
        var echo = waiting;
        waiting = false;
        return echo ? GotFocusIs.Echo : GotFocusIs.Users;
    }
}
