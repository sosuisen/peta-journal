using System.Runtime.InteropServices;
using System.Text;

namespace PetaScreens.Tests;

/// <summary>
/// PROBE (#1301, not for main): what the thread of the windows got of a move of the mouse. Hooks
/// of the thread note each mouse or pointer message it took from its queue, and each hit test or
/// cursor message sent to its windows, with the window, the place and the answer.
/// </summary>
internal sealed class InputProbe : IDisposable
{
    private delegate IntPtr HookProc(int code, IntPtr wParam, IntPtr lParam);

    [DllImport("user32.dll", SetLastError = true)]
    private static extern IntPtr SetWindowsHookExW(
        int id,
        HookProc proc,
        IntPtr module,
        uint thread
    );

    [DllImport("user32.dll")]
    private static extern bool UnhookWindowsHookEx(IntPtr hook);

    [DllImport("user32.dll")]
    private static extern IntPtr CallNextHookEx(
        IntPtr hook,
        int code,
        IntPtr wParam,
        IntPtr lParam
    );

    [DllImport("kernel32.dll")]
    private static extern uint GetCurrentThreadId();

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetClassNameW(IntPtr window, StringBuilder name, int size);

    [DllImport("user32.dll")]
    private static extern IntPtr WindowFromPoint(POINT point);

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);

    [DllImport("user32.dll")]
    private static extern IntPtr GetWindowLongPtrW(IntPtr window, int index);

    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(IntPtr window);

    [DllImport("user32.dll")]
    private static extern bool IsWindowEnabled(IntPtr window);

    [DllImport("user32.dll")]
    private static extern IntPtr GetAncestor(IntPtr window, uint flags);

    [DllImport("user32.dll")]
    private static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    private static extern IntPtr GetCapture();

    [DllImport("user32.dll")]
    private static extern uint GetMessagePos();

    [DllImport("dwmapi.dll")]
    private static extern int DwmGetWindowAttribute(
        IntPtr window,
        int attribute,
        out int value,
        int size
    );

    [StructLayout(LayoutKind.Sequential)]
    private struct POINT
    {
        public int X;
        public int Y;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct MSG
    {
        public IntPtr hwnd;
        public uint message;
        public IntPtr wParam;
        public IntPtr lParam;
        public uint time;
        public POINT pt;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct CWPRETSTRUCT
    {
        public IntPtr lResult;
        public IntPtr lParam;
        public IntPtr wParam;
        public uint message;
        public IntPtr hwnd;
    }

    private const int WhGetMessage = 3;
    private const int WhCallWndProcRet = 12;

    private static readonly Dictionary<uint, string> Names = new()
    {
        [0x0020] = "SETCURSOR",
        [0x0084] = "NCHITTEST",
        [0x00A0] = "NCMOUSEMOVE",
        [0x0200] = "MOUSEMOVE",
        [0x02A3] = "MOUSELEAVE",
        [0x02A1] = "MOUSEHOVER",
        [0x0241] = "POINTERUPDATE",
        [0x0245] = "POINTERUPDATE",
        [0x0249] = "POINTERENTER",
        [0x024A] = "POINTERLEAVE",
        [0x0246] = "POINTERDOWN",
        [0x0247] = "POINTERUP",
        [0x0201] = "LBUTTONDOWN",
        [0x0202] = "LBUTTONUP",
    };

    private readonly System.Diagnostics.Stopwatch clock;
    private readonly List<string> notes = [];
    private readonly HookProc onMessage;
    private readonly HookProc onSent;
    private readonly IntPtr messageHook;
    private readonly IntPtr sentHook;
    private readonly List<IntPtr> others = [];
    private readonly uint thread = GetCurrentThreadId();
    private int dropped;
    private readonly Dictionary<ulong, int> seen = [];

    public InputProbe(System.Diagnostics.Stopwatch clock)
    {
        this.clock = clock;
        onMessage = OnMessage;
        onSent = OnSent;
        messageHook = SetWindowsHookExW(WhGetMessage, onMessage, IntPtr.Zero, thread);
        sentHook = SetWindowsHookExW(WhCallWndProcRet, onSent, IntPtr.Zero, thread);
        if (messageHook == IntPtr.Zero || sentHook == IntPtr.Zero)
            Note($"hooks failed: {Marshal.GetLastWin32Error()}");
    }

    public void Note(string what)
    {
        lock (notes)
            NoteLocked(what);
    }

    private void NoteLocked(string what)
    {
        if (notes.Count < 120)
            notes.Add($"{what}@{clock.ElapsedMilliseconds}ms");
        else
            dropped++;
    }

    /// <summary>The window at the place, as Windows sees it now.</summary>
    public void NoteWindowAt(int x, int y, IntPtr sticky)
    {
        var window = WindowFromPoint(new POINT { X = x, Y = y });
        var root = GetAncestor(window, 2);
        var windowThread = GetWindowThreadProcessId(window, out _);
        DwmGetWindowAttribute(root, 14, out var cloaked, sizeof(int));
        var style = (long)GetWindowLongPtrW(window, -20);
        var rootStyle = (long)GetWindowLongPtrW(root, -20);
        var pos = GetMessagePos();
        Note(
            $"at {x},{y}: {Describe(window)} root={Describe(root)} cloaked={cloaked} exstyle={style:x} root exstyle={rootStyle:x} visible={IsWindowVisible(window)} enabled={IsWindowEnabled(window)} this thread={windowThread == thread} front={Describe(GetForegroundWindow())} capture={Describe(GetCapture())} sticky={Describe(sticky)} message pos={(short)(pos & 0xFFFF)},{(short)(pos >> 16)}"
        );
    }

    public override string ToString()
    {
        lock (notes)
            return string.Join(" | ", notes)
                + (dropped > 0 ? $" | (+{dropped} more)" : "")
                + " | seen="
                + string.Join(
                    ",",
                    seen.Select(p => $"t{p.Key >> 32}:{p.Key & 0xFFFFFFFF:x}x{p.Value}")
                );
    }

    private IntPtr OnMessage(int code, IntPtr wParam, IntPtr lParam)
    {
        if (code >= 0)
            lock (notes)
            {
                var message = Marshal.PtrToStructure<MSG>(lParam);
                var key = message.message | ((ulong)GetCurrentThreadId() << 32);
                seen[key] = seen.GetValueOrDefault(key) + 1;
                if (Names.TryGetValue(message.message, out var name))
                    Note(
                        $"t{GetCurrentThreadId()} {(wParam == 1 ? "took" : "peeked")} {name} {Describe(message.hwnd)} at {message.pt.X},{message.pt.Y}"
                    );
            }
        return CallNextHookEx(messageHook, code, wParam, lParam);
    }

    private IntPtr OnSent(int code, IntPtr wParam, IntPtr lParam)
    {
        if (code >= 0)
            lock (notes)
            {
                var sent = Marshal.PtrToStructure<CWPRETSTRUCT>(lParam);
                if (sent.message is 0x0084 or 0x0020)
                {
                    var at =
                        sent.message == 0x0084
                            ? $" at {(short)((long)sent.lParam & 0xFFFF)},{(short)(((long)sent.lParam >> 16) & 0xFFFF)}"
                            : $" hit={(short)((long)sent.lParam & 0xFFFF)} msg={((long)sent.lParam >> 16) & 0xFFFF:x}";
                    Note(
                        $"t{GetCurrentThreadId()} sent {Names[sent.message]} {Describe(sent.hwnd)}{at} -> {(long)sent.lResult}"
                    );
                }
            }
        return CallNextHookEx(sentHook, code, wParam, lParam);
    }

    private static readonly Dictionary<IntPtr, string> Classes = [];

    private static string Describe(IntPtr window)
    {
        if (window == IntPtr.Zero)
            return "none";
        if (!Classes.TryGetValue(window, out var name))
        {
            var text = new StringBuilder(128);
            GetClassNameW(window, text, text.Capacity);
            name = text.ToString();
            Classes[window] = name;
        }
        return $"{name}#{(long)window:x}";
    }

    public void Dispose()
    {
        if (messageHook != IntPtr.Zero)
            UnhookWindowsHookEx(messageHook);
        foreach (var h in others)
            UnhookWindowsHookEx(h);
        if (sentHook != IntPtr.Zero)
            UnhookWindowsHookEx(sentHook);
    }
}

/// <summary>PROBE (#1301, not for main): the windows of the thread, and what they are now.</summary>
internal static class ThreadWindows
{
    private delegate bool EnumProc(IntPtr window, IntPtr data);

    [DllImport("user32.dll")]
    private static extern bool EnumThreadWindows(uint thread, EnumProc proc, IntPtr data);

    [DllImport("kernel32.dll")]
    private static extern uint GetCurrentThreadId();

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetClassNameW(IntPtr window, StringBuilder name, int size);

    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(IntPtr window);

    [DllImport("user32.dll")]
    private static extern bool IsIconic(IntPtr window);

    [DllImport("user32.dll")]
    private static extern bool IsZoomed(IntPtr window);

    [DllImport("user32.dll")]
    private static extern IntPtr GetWindowLongPtrW(IntPtr window, int index);

    [DllImport("user32.dll")]
    private static extern bool GetWindowRect(IntPtr window, out RECT rect);

    [DllImport("dwmapi.dll")]
    private static extern int DwmGetWindowAttribute(
        IntPtr window,
        int attribute,
        out int value,
        int size
    );

    [StructLayout(LayoutKind.Sequential)]
    private struct RECT
    {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    public static string Now()
    {
        var found = new List<string>();
        EnumThreadWindows(
            GetCurrentThreadId(),
            (window, _) =>
            {
                var name = new StringBuilder(128);
                _ = GetClassNameW(window, name, name.Capacity);
                _ = DwmGetWindowAttribute(window, 14, out var cloaked, sizeof(int));
                var style = (long)GetWindowLongPtrW(window, -20);
                GetWindowRect(window, out var r);
                if (IsWindowVisible(window) || IsIconic(window) || cloaked != 0)
                    found.Add(
                        $"{name}#{(long)window:x} visible={IsWindowVisible(window)} min={IsIconic(window)} max={IsZoomed(window)} cloaked={cloaked} top={(style & 8) != 0} at={r.Left},{r.Top},{r.Right},{r.Bottom}"
                    );
                return true;
            },
            IntPtr.Zero
        );
        return string.Join("; ", found);
    }
}
