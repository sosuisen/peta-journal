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
/// It also tells a GotFocus or a LostFocus that is old: WinUI raises both on a later turn of
/// the main thread, and the core may have moved the cursor again before. A LostFocus of the
/// field it had before then ended the edit the core had just begun there (#1301).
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

    /// <summary>The row left the editor: a GotFocus after this is the user's.</summary>
    public void Forget() => waiting = false;

    /// <summary>
    /// A LostFocus came. True when the cursor left the editor: it has no focus now, or the window
    /// is not <paramref name="windowActive"/>. WinUI leaves the focus in the editor of a window
    /// that the user left. A LostFocus that comes while the window is active and the editor
    /// <paramref name="hasFocus"/> again is old, and the echo of the focus given since is still to
    /// come.
    /// </summary>
    public bool LostFocus(bool hasFocus, bool windowActive)
    {
        if (hasFocus && windowActive)
            return false;
        waiting = false;
        return true;
    }

    /// <summary>
    /// A GotFocus came. It is old when the editor has no focus now: the LostFocus that ended
    /// that focus comes after it. The echo is not waited for after it, old or not: a later
    /// GotFocus is the user's.
    /// </summary>
    public GotFocusIs GotFocus(bool hasFocus)
    {
        var echo = waiting;
        waiting = false;
        if (!hasFocus)
            return GotFocusIs.Old;
        return echo ? GotFocusIs.Echo : GotFocusIs.Users;
    }
}
