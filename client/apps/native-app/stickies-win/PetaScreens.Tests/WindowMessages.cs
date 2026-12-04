using PetaScreens;

namespace PetaScreens.Tests;

/// <summary>
/// The messages of the mouse in the title bar that Windows gave the window of a sticky. No
/// element of WinUI hears a click there: the title bar is no part of the content. A test waits
/// for them before the next step of a click, as it waits for the pointer events of an element.
/// </summary>
internal sealed class WindowMessages : IDisposable
{
    public const uint LeftDown = Native.WmNcLeftButtonDown;
    public const uint LeftDoubleClick = Native.WmNcLeftButtonDoubleClick;
    public const uint RightDown = 0x00A4;
    public const uint RightUp = Native.WmNcRightButtonUp;

    /// <summary>The id of this subclass beside the one of the app (1).</summary>
    private static readonly UIntPtr Id = 2;

    private readonly IntPtr window;

    /// <summary>Kept here: Windows calls it, and the collector must not take it away.</summary>
    private readonly Native.SubclassProc hear;

    private readonly List<uint> got = [];
    private readonly List<uint> done = [];

    public WindowMessages(IntPtr window)
    {
        this.window = window;
        hear = Hear;
        if (!Native.SetWindowSubclass(window, hear, Id, 0))
            throw new InvalidOperationException("Windows did not let the test hear the window");
    }

    /// <summary>Whether the window got the message.</summary>
    public bool Got(uint message) => got.Contains(message);

    /// <summary>
    /// Whether the window is done with the message. A press of the left button in the title bar
    /// is done once the button came up: Windows waits in it to see whether the window is moved.
    /// </summary>
    public bool Done(uint message) => done.Contains(message);

    private IntPtr Hear(
        IntPtr window,
        uint message,
        IntPtr wParam,
        IntPtr lParam,
        UIntPtr id,
        UIntPtr data
    )
    {
        got.Add(message);
        var answer = Native.DefSubclassProc(window, message, wParam, lParam);
        done.Add(message);
        return answer;
    }

    public void Dispose() => Native.RemoveWindowSubclass(window, hear, Id);
}
