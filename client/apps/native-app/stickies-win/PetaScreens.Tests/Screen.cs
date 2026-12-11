using System.Globalization;
using System.Runtime.InteropServices;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using PetaBorder;
using PetaBorder.Tests;
using PetaTypes;
using Windows.ApplicationModel.DataTransfer;
using Windows.System;

namespace PetaScreens.Tests;

/// <summary>
/// The stickies of a test, on a journal server of its own. The windows are real, and they are
/// brought to the front: the keys and the clicks of a test go to them through Windows.
/// </summary>
internal sealed class Screen : IAsyncDisposable
{
    private readonly JournalServer server;
    private readonly string folder;

    /// <summary>The desks of the runs of the app before this one, which a test ended.</summary>
    private readonly List<StickyDesk> earlier = [];

    private Screen(int port)
    {
        server = new JournalServer(port);
        folder = Path.Combine(Path.GetTempPath(), $"peta-screens-test-{Guid.NewGuid()}");
        File = Path.Combine(folder, "stickies.json");
        Desk = NewDesk();
    }

    /// <summary>The file that keeps the stickies for the next run of the app.</summary>
    public string File { get; }

    public StickyDesk Desk { get; private set; }

    /// <summary>The sticky that was opened first.</summary>
    public StickyWindow Window => Desk.Stickies[0];

    public Shell Shell => Window.Shell;

    public IReadOnlyList<Row> Rows => Shell.View.Outline.Rows;

    /// <summary>The address of the journal server of the test.</summary>
    public string Server => server.Address;

    /// <summary>
    /// A sticky that shows the page at <paramref name="url"/>, once its first item is there.
    /// Without a URL, the desk opens the stickies that were kept.
    /// </summary>
    public static Task<Screen> Open(int port, string? url = "/pages/screen") =>
        Start(new Screen(port), async screen =>
        {
            if (url is null)
                screen.Desk.Open();
            else
            {
                screen.Desk.Add(url);
                await Until("the item is there", () => screen.Items().Count == 1);
            }
        });

    /// <summary>
    /// A sticky that shows a page of <paramref name="items"/> items, once all of them are
    /// there. The page is made on the server before the sticky opens. Each item has a line of
    /// text, at one of three levels.
    /// </summary>
    public static Task<Screen> OpenLong(int port, int items) =>
        Start(new Screen(port), async screen =>
        {
            screen.MakePage(
                "long",
                [
                    .. Enumerable
                        .Range(0, items)
                        .Select(n => (n % 3 + 1, n == 0 ? "" : $"Item {n} with some text to draw")),
                ]
            );
            screen.Desk.Add("/pages/long");
            await Until("the items are there", () => screen.Rows.Count == items);
            await Until("the first items are drawn", () => screen.Items().Count > 0);
        });

    /// <summary>
    /// A sticky that shows a page with an item for each of <paramref name="bodies"/>, once all
    /// of them are drawn. The page is made on the server before the sticky opens.
    /// </summary>
    public static Task<Screen> OpenWritten(int port, params string[] bodies) =>
        Start(new Screen(port), async screen =>
        {
            screen.MakePage("written", [.. bodies.Select(body => (1, body))]);
            screen.Desk.Add("/pages/written");
            await Until("the items are drawn", () => screen.Items().Count == bodies.Length);
        });

    /// <summary>Makes a page on the server with the items, each at its level.</summary>
    private void MakePage(string title, IReadOnlyList<(int Level, string Body)> items)
    {
        var made = server.Answer(HttpMethod.Post, "/api/pages/doc", $$"""{"title":"{{title}}"}""");
        var page = System.Text.Json.JsonElement.Parse(made!);
        var pageId = page.GetProperty("page").GetProperty("id").GetString();
        // A new page has one empty item: it becomes the first
        var first = page.GetProperty("items")[0].GetProperty("id").GetString();
        Assert.IsTrue(
            server.Send(
                HttpMethod.Put,
                $"/api/items/{first}",
                System.Text.Json.JsonSerializer.Serialize(
                    new Dictionary<string, object?>
                    {
                        ["body"] = items[0].Body,
                        ["level"] = items[0].Level,
                    }
                )
            )
        );
        foreach (var (level, body) in items.Skip(1))
        {
            var item = System.Text.Json.JsonSerializer.Serialize(
                new Dictionary<string, object?>
                {
                    ["pageId"] = pageId,
                    ["position"] = "last",
                    ["level"] = level,
                    ["body"] = body,
                }
            );
            Assert.IsTrue(server.Send(HttpMethod.Post, "/api/items", item));
        }
    }

    /// <summary>Makes the journal of the day on the server, with one item.</summary>
    public void MakeJournal(string day, string body)
    {
        var made = server.Answer(HttpMethod.Post, $"/api/journals/{day}", "{}");
        var first = System
            .Text.Json.JsonElement.Parse(made!)
            .GetProperty("items")[0]
            .GetProperty("id")
            .GetString();
        Assert.IsTrue(
            server.Send(
                HttpMethod.Put,
                $"/api/items/{first}",
                System.Text.Json.JsonSerializer.Serialize(
                    new Dictionary<string, object?> { ["body"] = body }
                )
            )
        );
    }

    /// <summary>Makes the item show the item <paramref name="sourceId"/>, as the server does.</summary>
    public void Transclude(string itemId, string sourceId) =>
        Assert.IsTrue(
            server.Send(
                HttpMethod.Post,
                $"/api/items/{itemId}/transclude",
                $$"""{"sourceItemId":"{{sourceId}}"}"""
            )
        );

    private static async Task<Screen> Start(Screen screen, Func<Screen, Task> open)
    {
        current = screen;
        FocusManager.GotFocus += screen.FocusMoved;
        try
        {
            await open(screen);
            screen.Watch();
            screen.ToFront();
            return screen;
        }
        catch
        {
            // The test has no screen to end yet: without this, its windows keep the app open
            await screen.DisposeAsync();
            throw;
        }
    }

    /// <summary>Ends the run of the app, and starts the next one on the same file.</summary>
    public void RunAgain()
    {
        Desk.End();
        earlier.Add(Desk);
        Desk = NewDesk();
        Desk.Open();
    }

    private StickyDesk NewDesk() => new(server.Address, new StickyStore(File));

    /// <summary>Where the focus went while the test ran, the last moves last.</summary>
    private readonly List<string> moves = [];

    /// <summary>
    /// What happened, and when: what the core shows of the selection and the edit, the keys
    /// pressed and the moves of the focus. Why: a selection made by Shift+Up was gone again in
    /// the CI, and the report told only how the screen looked at the end.
    /// </summary>
    private readonly List<string> timeline = [];

    private readonly System.Diagnostics.Stopwatch clock = System.Diagnostics.Stopwatch.StartNew();

    private string lastLook = "";

    private void Note(string what) => timeline.Add($"{what}@{clock.ElapsedMilliseconds}ms");

    /// <summary>Notes what the core shows each time it changes, from now until the end.</summary>
    private void Watch()
    {
        var shell = Shell;
        void Changed() => NoteLook(shell);
        shell.ViewChanged += Changed;
        untie.Add(() => shell.ViewChanged -= Changed);
        NoteLook(shell);
    }

    private void NoteLook(Shell shell)
    {
        var outline = shell.View.Outline;
        string Body(string id) =>
            outline.Rows.FirstOrDefault(row => row.Item.Id == id)?.Item.Body ?? id;
        var look =
            $"selecting={outline.SelectionMode} "
            + $"core focus={(outline.FocusedItemId is { } focused ? Body(focused) : "none")} "
            + $"editing=[{string.Join(",", outline.Rows.Where(row => row.IsEditing).Select(row => row.Item.Body))}] "
            + $"selected=[{string.Join(",", outline.Rows.Where(row => row.IsSelected).Select(row => row.Item.Body))}] "
            + $"rows=[{string.Join("|", outline.Rows.Select(row => row.Item.Body))}]";
        if (look == lastLook)
            return;
        lastLook = look;
        Note(look);
    }

    private void FocusMoved(object? sender, FocusManagerGotFocusEventArgs e)
    {
        var view = e.NewFocusedElement as DependencyObject;
        while (view is not null and not RowView)
            view = VisualTreeHelper.GetParent(view);
        var item = (view as RowView)?.ItemId is { } id
            ? Rows.FirstOrDefault(row => row.Item.Id == id)?.Item.Body ?? id
            : null;
        moves.Add($"{e.NewFocusedElement?.GetType().Name}{(item is null ? "" : $"({item})")}");
        Note($"focus to {moves[^1]}");
    }

    /// <summary>The screen of the test that runs now. A wait that fails tells how it looks.</summary>
    private static Screen? current;

    /// <summary>
    /// Waits until <paramref name="done"/>, while the windows go on. A wait that fails tells
    /// <paramref name="more"/> too, after how the screen looks.
    /// </summary>
    public static async Task Until(string what, Func<bool> done, Func<string>? more = null)
    {
        var deadline = DateTime.Now.AddSeconds(10);
        while (!done())
        {
            if (DateTime.Now > deadline)
                Assert.Fail(
                    $"never happened: {what}\n{current?.Describe()}"
                        + (more is null ? "" : $"\n{more()}")
                );
            // The time between two looks at the state, not a wait for time: the windows go on
            // in it. A turn of the UI thread at once would keep the thread busy
            await Task.Delay(10);
        }
    }

    /// <summary>
    /// Waits until the UI thread has done the work that waits before work of low priority, such
    /// as the GotFocus that a Focus raises later.
    /// </summary>
    public static Task Settled()
    {
        var done = new TaskCompletionSource();
        Assert.IsTrue(
            Microsoft
                .UI.Dispatching.DispatcherQueue.GetForCurrentThread()
                .TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, done.SetResult)
        );
        return done.Task;
    }

    /// <summary>
    /// What the test sees on the screen now, for the message of a check that comes after the
    /// waits: such a check fails without telling where the focus went (#1175).
    /// </summary>
    public string Looks =>
        $"{Describe()}\nthe item of the last edit saw=[{string.Join(", ", lastEdit)}]";

    /// <summary>What the test sees on the screen, and what the core holds.</summary>
    private string Describe()
    {
        if (Desk.Stickies.Count == 0)
            return "no sticky is open";
        var focused = FocusManager.GetFocusedElement(Window.Content.XamlRoot);
        var rows = Rows.Select(row =>
            $"{row.Item.Body}{(row.IsEditing ? " editing" : "")}{(row.IsSelected ? " selected" : "")}"
        );
        return $"front={GetForegroundWindow() == Handle(Window)} focus={focused?.GetType().Name} "
            + $"cursor={Focused?.ToString(CultureInfo.InvariantCulture) ?? "none"} views={Items().Count} "
            + $"rows=[{string.Join(" | ", rows)}] selecting={Shell.View.Outline.SelectionMode} "
            + $"focus moves=[{string.Join(" > ", moves.TakeLast(12))}] "
            + Orders()
            + $"\ntimeline=[{string.Join(", ", timeline.TakeLast(16))}]";
    }

    /// <summary>
    /// What the core asked of the editors: whether it holds keys, its last order to put the
    /// cursor in an editor, and its last request of a cursor (ADR 104).
    /// </summary>
    private string Orders()
    {
        var outline = Shell.View.Outline;
        var order = outline.FocusOrder;
        var request = outline.FocusRequest;
        return $"holding={outline.KeyRelayHolding} "
            + $"order={order?.Number.ToString(CultureInfo.InvariantCulture) ?? "none"}:{order?.ItemId} "
            + $"request={request?.Seq.ToString(CultureInfo.InvariantCulture) ?? "none"}:{request?.ItemId}@{request?.Cursor} "
            + Waiting();
    }

    /// <summary>
    /// What the shell has not done yet of the orders of the core (#1301): the orders that wait
    /// for the keyboard, with their keys, and the last order and request that the window carried
    /// out. Read from private fields: the app has no reason to show them.
    /// </summary>
    private string Waiting()
    {
        var orders = Private(Shell, "orders");
        var waiting = orders is null
            ? null
            : Private(orders, "waiting") as System.Collections.IList;
        var shown = waiting is null
            ? "?"
            : string.Join(
                ", ",
                waiting
                    .Cast<object>()
                    .Select(order =>
                        $"{Property(order, "Id")}:{Property(order, "ItemId")}[{string.Join(" ", ((Property(order, "Keys") as IEnumerable<DeferredKey>) ?? []).Select(key => key.Key))}]"
                    )
            );
        return $"waiting=[{shown}] addresses={(orders is null ? "?" : Private(orders, "given"))} "
            + $"window carried out order={Private(Window, "cursorOrder")} request={Private(Window, "cursorRequest")} "
            + $"takes cursor={Private(Window, "takesCursor")} cursor waits={Private(Window, "cursorWaits")}";
    }

    // A field or a property that is not there any more shows as "?": the report must not throw
    // in place of the failure it tells of, nor show nothing as if the value were empty
    private static object? Private(object owner, string name) =>
        owner
            .GetType()
            .GetField(
                name,
                System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Instance
            )
            is { } field
            ? field.GetValue(owner)
            : "?";

    private static object? Property(object owner, string name) =>
        owner.GetType().GetProperty(name) is { } property ? property.GetValue(owner) : "?";

    /// <summary>Brings the first sticky to the front, where the keys of Windows go.</summary>
    public void ToFront() => BringToFront(Handle(Window));

    /// <summary>
    /// Puts the window in front. Windows refuses SetForegroundWindow to a process that did not
    /// send the last input. A move of the mouse by nothing makes the tests that process.
    /// </summary>
    private static void BringToFront(IntPtr window)
    {
        if (GetForegroundWindow() == window)
            return;
        UserInput.Nudge();
        SetForegroundWindow(window);
    }

    /// <summary>The items of the first sticky as it shows them, from the top down.</summary>
    public List<RowView> Items() => Items(Window);

    /// <summary>
    /// The views of the items that the core shows, in its order. Not in the order of their
    /// places on the screen: the view of a new item is at the top until it is laid out.
    /// </summary>
    public static List<RowView> Items(StickyWindow window)
    {
        var order = window.Shell.View.Outline.Rows.Select(row => row.Item.Id).ToList();
        return
        [
            .. Under<RowView>((UIElement)window.Content)
                .Where(item => item.ActualHeight > 0 && order.Contains(item.ItemId ?? ""))
                .OrderBy(item => order.IndexOf(item.ItemId ?? "")),
        ];
    }

    /// <summary>The text box that edits the item. It is hidden while the item is not edited.</summary>
    public static TextBox EditorOf(RowView item) => Under<TextBox>(item).First();

    /// <summary>The bullet before the text of the item: the dots are drawn in it.</summary>
    public static UIElement BulletOf(RowView item) =>
        (UIElement)
            VisualTreeHelper.GetParent(Under<Microsoft.UI.Xaml.Shapes.Ellipse>(item).First());

    /// <summary>The number of the item whose editor has the cursor, if one has it.</summary>
    public int? Focused =>
        FocusManager.GetFocusedElement(Window.Content.XamlRoot) is TextBox focused
        && Items().FindIndex(item => EditorOf(item) == focused) is var at
        && at >= 0
            ? at
            : null;

    public List<string> Bodies() => [.. Rows.Select(row => row.Item.Body)];

    public bool BodiesAre(params string[] bodies) => Bodies().SequenceEqual(bodies);

    public bool SelectedAre(params string[] bodies) => Selected().SequenceEqual(bodies);

    /// <summary>
    /// Clicks the element of the sticky with the mouse, at <paramref name="across"/> of its
    /// width, or clicks it twice. The sticky is the first one when none is named.
    /// </summary>
    public async Task Click(
        FrameworkElement element,
        StickyWindow? sticky = null,
        double across = 0.5,
        Held held = Held.None,
        bool right = false,
        bool twice = false
    )
    {
        sticky ??= Window;
        var target = await PlaceToPress(element, sticky, across);
        // A place beside the element, such as the title bar, is not in it: the element hears
        // no mouse there
        if (across is >= 0 and <= 1)
            await ClickIn(element, sticky, target, held, right, twice);
        else
            await ClickTitleBarAt(sticky, target, held, right, twice);
    }

    /// <summary>
    /// Clicks the element at the place, and waits until it has heard each step: the mouse
    /// there, the button down, and the button up. A step sent before the element heard the one
    /// before is not seen as a part of a tap.
    /// </summary>
    private async Task ClickIn(
        FrameworkElement element,
        StickyWindow sticky,
        (int X, int Y) target,
        Held held,
        bool right,
        bool twice
    )
    {
        await Hover(element, sticky, target);
        if (twice)
        {
            await Heard(
                element,
                UIElement.DoubleTappedEvent,
                "the element heard the double click",
                UserInput.DoubleClick
            );
            return;
        }
        UserInput.HoldDown(held);
        try
        {
            await Heard(
                element,
                UIElement.PointerPressedEvent,
                "the element heard the button go down",
                () => UserInput.ButtonDown(right)
            );
            // A button that closes its window, and an entry of a menu or a button of a dialog
            // that closes its popup, take the element away before it hears the button come up
            await Heard(
                element,
                UIElement.PointerReleasedEvent,
                "the element heard the button come up",
                () => UserInput.ButtonUp(right),
                gone: () => !Desk.Stickies.Contains(sticky) || !element.IsLoaded
            );
        }
        finally
        {
            UserInput.LetGo(held);
        }
    }

    /// <summary>
    /// Clicks the title bar of the sticky at the place, and waits until its window got each
    /// press. No element hears a click there (<see cref="WindowMessages"/>).
    /// </summary>
    private static async Task ClickTitleBarAt(
        StickyWindow sticky,
        (int X, int Y) target,
        Held held,
        bool right,
        bool twice
    )
    {
        if (held != Held.None)
            throw new ArgumentException("no key is held with a click on the title bar");
        using var messages = new WindowMessages(Handle(sticky));
        UserInput.Place(target.X, target.Y);
        if (twice)
        {
            UserInput.DoubleClick();
            await Until("the title bar got the double click", () =>
                messages.Got(WindowMessages.LeftDoubleClick)
            );
            return;
        }
        if (right)
        {
            // Why no wait for the press: the window of the sticky is not told of the right
            // button going down in the title bar (the CI waited for it in vain, #1609). It is
            // told when the button comes up, and the sticky shows its menu then
            UserInput.ButtonDown(right: true);
            UserInput.ButtonUp(right: true);
            await Until("the title bar got the right button up", () =>
                messages.Got(WindowMessages.RightUp)
            );
            return;
        }
        UserInput.ButtonDown();
        try
        {
            await Until("the title bar got the button down", () =>
                messages.Got(WindowMessages.LeftDown)
            );
        }
        finally
        {
            UserInput.ButtonUp();
        }
        // Windows takes the left button up while it waits in the press for a move of the
        // window: the press is done then
        await Until("the title bar got the button up", () =>
            messages.Done(WindowMessages.LeftDown)
        );
    }

    /// <summary>
    /// Does <paramref name="act"/>, and waits until the element has heard the event, also one
    /// that a part of it handled. A wait whose element is <paramref name="gone"/> is done.
    /// </summary>
    private static async Task Heard(
        UIElement element,
        RoutedEvent happened,
        string what,
        Action act,
        Func<bool>? gone = null
    )
    {
        var heard = false;
        Delegate handler =
            happened == UIElement.DoubleTappedEvent
                ? new DoubleTappedEventHandler((_, _) => heard = true)
                : new PointerEventHandler((_, _) => heard = true);
        element.AddHandler(happened, handler, true);
        try
        {
            act();
            await Until(what, () => heard || gone?.Invoke() == true);
        }
        finally
        {
            element.RemoveHandler(happened, handler);
        }
    }

    /// <summary>
    /// Moves the mouse onto the element at <paramref name="target"/>, as a mouse does, and
    /// waits until the element has heard it there.
    /// </summary>
    /// <remarks>
    /// Why: a click whose press came before the window heard where the mouse is did not tap
    /// the element in the CI (#1505). The mouse was put there with <c>SetCursorPos</c>, which
    /// the window does not hear. The item heard the mouse come only with the press, and leave
    /// at once: a move from before, at another place, came after the press. No tap came.
    /// Once the element has heard this move, the moves from before it are done.
    /// <para>
    /// Why the mouse goes on moving: WinUI may drop a move, and then hears nothing more of a
    /// mouse that stays still (#1301; microsoft-ui-xaml#12753 drops the first move after a
    /// window is shown). In the CI a menu entry heard no move in ten seconds, and a move sent
    /// again was heard at once. A real mouse never moves once and stops: the hand goes on
    /// moving it a little. So the mouse goes to the place beside the target and back, one move
    /// at a time, until the element hears it at the target (the developer chose this on
    /// 2026-12-11).
    /// </para>
    /// </remarks>
    private static async Task Hover(
        FrameworkElement element,
        StickyWindow sticky,
        (int X, int Y) target
    )
    {
        // Why: a sticky in front is not always what the place shows. Another window may lie
        // over it there, and the sticky may not hit the element there yet. A move to the place
        // then never reaches the element: the CI waited for it in vain once (#1538)
        await Until(
            "the place shows the element",
            () => Shows(element, sticky, target),
            () => AtPlace(element, sticky, target)
        );
        // Why beside it in the element: a move from before that comes late, after a press, stays
        // in the element and does not leave it (#1505). Windows may not tell of a move to where
        // the mouse already is, so the mouse goes beside the target and back
        var beside = HitAt(element, sticky, (target.X, target.Y + 1)).Contains(element)
            ? (target.X, target.Y + 1)
            : (target.X, target.Y - 1);
        var atTarget = HostPlace(element, sticky, target);
        var atBeside = HostPlace(element, sticky, beside);
        var heard = false;
        var atTargetNow = false;
        var places = new List<string>();
        // Only a move heard at the target counts, with the mouse still there: one heard beside
        // it, or one from before at another place, is not where the click goes.
        // Why the nearer of the two, not the very place: an absolute move counts in 65536ths of
        // the screen, and WinUI hears the place in them, up to most of a pixel off (in the CI)
        var handler = new PointerEventHandler(
            (_, e) =>
            {
                var place = e.GetCurrentPoint(null).Position;
                if (places.Count < 8)
                    places.Add($"{place.X:0.##},{place.Y:0.##}");
                if (
                    atTargetNow
                    && Distance(place, atTarget) < Distance(place, atBeside)
                    && Distance(place, atTarget) < 2 * Distance(atTarget, atBeside)
                )
                    heard = true;
            }
        );
        element.AddHandler(UIElement.PointerEnteredEvent, handler, true);
        element.AddHandler(UIElement.PointerMovedEvent, handler, true);
        // Why: the element of a menu heard no move in the CI, with the mouse on it (#1301).
        // These tell whether the tree of the element (that of a menu is its own) heard any
        // pointer at all, and the tree of the sticky: a move that went to the window under the
        // menu is heard in the second
        var clock = System.Diagnostics.Stopwatch.StartNew();
        var tree = new List<string>();
        var under = new List<string>();
        UIElement root = element;
        while (VisualTreeHelper.GetParent(root) is UIElement parent)
            root = parent;
        var window = (UIElement)sticky.Content;
        PointerEventHandler Hear(List<string> heard) =>
            (_, e) =>
            {
                if (heard.Count < 8)
                    heard.Add($"{e.OriginalSource?.GetType().Name}@{clock.ElapsedMilliseconds}ms");
            };
        var inTree = Hear(tree);
        var inWindow = Hear(under);
        root.AddHandler(UIElement.PointerEnteredEvent, inTree, true);
        root.AddHandler(UIElement.PointerMovedEvent, inTree, true);
        if (window != root)
        {
            window.AddHandler(UIElement.PointerEnteredEvent, inWindow, true);
            window.AddHandler(UIElement.PointerMovedEvent, inWindow, true);
        }
        // A try is one move to the target. Why one move at a time: two moves sent at once come
        // in the same frame, and WinUI may hear only one of them
        var tries = 0;
        var sinceMove = System.Diagnostics.Stopwatch.StartNew();
        void Move()
        {
            atTargetNow = !atTargetNow;
            if (atTargetNow)
            {
                tries++;
                UserInput.MoveTo(target.X, target.Y);
            }
            else
                UserInput.MoveTo(beside.Item1, beside.Item2);
            sinceMove.Restart();
        }
        try
        {
            // Windows may not tell of a move to where the mouse already is: then the first
            // move goes beside
            GetCursorPos(out var mouse);
            atTargetNow = mouse.X == target.X && mouse.Y == target.Y;
            Move();
            await Until(
                "the element has heard the mouse",
                () =>
                {
                    if (heard)
                        return true;
                    if (sinceMove.Elapsed >= Between)
                        Move();
                    return false;
                },
                () =>
                    $"{AtPlace(element, sticky, target)} {Hearing(element)} "
                    + $"tries={tries} beside={beside.Item1},{beside.Item2} "
                    + $"target at {atTarget.X:0.##},{atTarget.Y:0.##} beside at {atBeside.X:0.##},{atBeside.Y:0.##} "
                    + $"heard at=[{string.Join(" ", places)}] "
                    + $"its tree heard=[{string.Join(", ", tree)}] (root {root.GetType().Name}) "
                    + $"the sticky heard=[{(window == root ? "the same tree" : string.Join(", ", under))}]"
            );
            // The yardstick of #1301: how often a try after the first was needed
            current?.Note($"heard at {target.X},{target.Y} on try {tries}");
            if (Environment.GetEnvironmentVariable("PETA_HOVER_TRIES") is { Length: > 0 } tally)
                System.IO.File.AppendAllText(tally, $"{tries}\n");
        }
        finally
        {
            element.RemoveHandler(UIElement.PointerEnteredEvent, handler);
            element.RemoveHandler(UIElement.PointerMovedEvent, handler);
            root.RemoveHandler(UIElement.PointerEnteredEvent, inTree);
            root.RemoveHandler(UIElement.PointerMovedEvent, inTree);
            window.RemoveHandler(UIElement.PointerEnteredEvent, inWindow);
            window.RemoveHandler(UIElement.PointerMovedEvent, inWindow);
        }
    }

    /// <summary>
    /// The time between two moves of <see cref="Hover"/>. Why this long: on a developer's PC the
    /// element hears a move 15 to 30 ms after it is sent (2026-12-11). A shorter time would send
    /// the next move before the last one is heard, as a matter of course: the tries would no
    /// longer tell how often WinUI dropped a move.
    /// </summary>
    private static readonly TimeSpan Between = TimeSpan.FromMilliseconds(100);

    private static double Distance(Windows.Foundation.Point a, Windows.Foundation.Point b) =>
        Math.Abs(a.X - b.X) + Math.Abs(a.Y - b.Y);

    /// <summary>
    /// Whether the place on the screen shows the element: the window there is one of this app,
    /// and the element is hit there. A menu or a dialog has a window of its own, over the
    /// sticky, and a tree of its own.
    /// </summary>
    private static bool Shows(
        FrameworkElement element,
        StickyWindow sticky,
        (int X, int Y) target
    ) => OfThisApp(WindowAt(target)) && HitAt(element, sticky, target).Contains(element);

    /// <summary>The top window at the place on the screen.</summary>
    private static IntPtr WindowAt((int X, int Y) target) =>
        GetAncestor(WindowFromPoint(new Point { X = target.X, Y = target.Y }), RootWindow);

    private static bool OfThisApp(IntPtr window)
    {
        // No thread (0): no window there
        return GetWindowThreadProcessId(window, out var process) != 0
            && process == Environment.ProcessId;
    }

    /// <summary>
    /// The elements hit at the place on the screen, in the tree of the element: that of the
    /// sticky, or that of the menu or the dialog that shows it.
    /// </summary>
    private static List<UIElement> HitAt(
        FrameworkElement element,
        StickyWindow sticky,
        (int X, int Y) target
    )
    {
        DependencyObject top = element;
        while (VisualTreeHelper.GetParent(top) is { } parent)
            top = parent;
        return
        [
            .. VisualTreeHelper.FindElementsInHostCoordinates(
                HostPlace(element, sticky, target),
                (UIElement)top
            ),
        ];
    }

    /// <summary>
    /// The place on the screen, in the coordinates of the window of the sticky, in which a
    /// menu or a dialog of it is placed too.
    /// </summary>
    private static Windows.Foundation.Point HostPlace(
        FrameworkElement element,
        StickyWindow sticky,
        (int X, int Y) target
    )
    {
        var corner = new Point();
        ClientToScreen(Handle(sticky), ref corner);
        var scale = element.XamlRoot.RasterizationScale;
        return new Windows.Foundation.Point(
            (target.X - corner.X) / scale,
            (target.Y - corner.Y) / scale
        );
    }

    /// <summary>
    /// Whether the element can hear the mouse now: it is in the tree, shown, enabled and hit,
    /// what has the pointer captured, and which window is in front and has the mouse captured.
    /// </summary>
    private static string Hearing(FrameworkElement element)
    {
        string Kind(IntPtr window)
        {
            if (window == IntPtr.Zero)
                return "none";
            var name = new char[256];
            var length = GetClassName(window, name, name.Length);
            return (length > 0 ? new string(name, 0, length) : "unknown")
                + (OfThisApp(window) ? " of this app" : " of another app");
        }
        var enabled = (element as Control)?.IsEnabled.ToString() ?? "-";
        return $"loaded={element.IsLoaded} visible={element.Visibility} enabled={enabled} "
            + $"hit test={element.IsHitTestVisible} captures={element.PointerCaptures?.Count ?? 0} "
            + $"in front={Kind(GetForegroundWindow())} captured by={Kind(GetCapture())}";
    }

    /// <summary>What is at the place on the screen, for a wait that fails.</summary>
    private static string AtPlace(
        FrameworkElement element,
        StickyWindow sticky,
        (int X, int Y) target
    )
    {
        GetCursorPos(out var mouse);
        var window = WindowAt(target);
        var name = new char[256];
        var length = GetClassName(window, name, name.Length);
        var kind = length > 0 ? new string(name, 0, length) : "unknown";
        var owner =
            window == Handle(sticky) ? "the sticky"
            : OfThisApp(window) ? "another of this app"
            : "one of another app";
        var hit = HitAt(element, sticky, target).Take(6).Select(found => found.GetType().Name);
        return $"place={target.X},{target.Y} mouse={mouse.X},{mouse.Y} "
            + $"window there={owner} ({kind}) "
            + $"hit=[{string.Join(" < ", hit)}]";
    }

    /// <summary>
    /// Drags with the left button from the middle of <paramref name="from"/> to
    /// <paramref name="to"/>, at <paramref name="down"/> of its height. <paramref name="held"/>
    /// runs before the button comes up.
    /// </summary>
    public async Task Drag(
        FrameworkElement from,
        FrameworkElement to,
        double down = 0.5,
        Func<Task>? held = null
    )
    {
        var sticky = Window;
        var start = await PlaceToPress(from, sticky, 0.5);
        var end = ScreenPlace(to, sticky, 0.5, down);
        await Hover(from, sticky, start);
        await Heard(from, UIElement.PointerPressedEvent, "the item heard the button go down", () =>
            UserInput.ButtonDown()
        );
        var root = (UIElement)sticky.Content;
        // A sticky closed during the drag hears no more of the mouse
        bool Gone() => !Desk.Stickies.Contains(sticky);
        var released = false;
        var up = new PointerEventHandler((_, _) => released = true);
        root.AddHandler(UIElement.PointerReleasedEvent, up, true);
        // A button that stays down after a failed test holds the mouse of the whole desktop
        try
        {
            const int steps = 10;
            var last = start;
            for (var step = 1; step <= steps; step++)
            {
                var place = (
                    start.X + (end.X - start.X) * step / steps,
                    start.Y + (end.Y - start.Y) * step / steps
                );
                // Windows tells of no move to where the mouse already is
                if (place == last)
                    continue;
                last = place;
                await Heard(
                    root,
                    UIElement.PointerMovedEvent,
                    $"the window heard step {step} of the drag",
                    () => UserInput.MoveTo(place.Item1, place.Item2),
                    Gone
                );
            }
            if (held is not null)
                await held();
        }
        finally
        {
            UserInput.ButtonUp();
        }
        try
        {
            await Until("the window heard the button come up", () => released || Gone());
        }
        finally
        {
            root.RemoveHandler(UIElement.PointerReleasedEvent, up);
        }
    }

    /// <summary>
    /// The place on the screen to press the element, once the element is laid out, its sticky
    /// is in front and the place stays the same.
    /// </summary>
    private static async Task<(int X, int Y)> PlaceToPress(
        FrameworkElement element,
        StickyWindow sticky,
        double across
    )
    {
        // A window that was just opened is not laid out yet
        await Until("the element is on the screen", () =>
            element.XamlRoot is not null && element.ActualWidth > 0
        );
        await Until("the sticky is in front", () =>
        {
            BringToFront(Handle(sticky));
            return GetForegroundWindow() == Handle(sticky);
        });
        // A window that was just opened may still move or grow, and a click on the place of a
        // moment ago lands beside the element. The place has to stay the same for a while
        (int X, int Y) target = default;
        var still = 0;
        await Until("the element stays in place", () =>
        {
            var now = ScreenPlace(element, sticky, across);
            still = now == target ? still + 1 : 0;
            target = now;
            return still >= 5;
        });
        return target;
    }

    /// <summary>
    /// The place on the screen, in pixels, of a point of the element: at
    /// <paramref name="across"/> of its width and <paramref name="down"/> of its height.
    /// </summary>
    private static (int X, int Y) ScreenPlace(
        FrameworkElement element,
        StickyWindow sticky,
        double across,
        double down = 0.5
    )
    {
        var root = (UIElement)sticky.Content;
        var place = element
            .TransformToVisual(root)
            .TransformPoint(new(element.ActualWidth * across, element.ActualHeight * down));
        var scale = root.XamlRoot.RasterizationScale;
        var corner = new Point();
        ClientToScreen(Handle(sticky), ref corner);
        return (
            corner.X + (int)Math.Round(place.X * scale),
            corner.Y + (int)Math.Round(place.Y * scale)
        );
    }

    /// <summary>The entry with the text in the menu that the first sticky shows now.</summary>
    public async Task<MenuFlyoutItem> MenuEntry(string text)
    {
        MenuFlyoutItem? found = null;
        await Until($"the menu has {text}", () =>
        {
            found = VisualTreeHelper
                .GetOpenPopupsForXamlRoot(Window.Content.XamlRoot)
                .Where(popup => popup.Child is not null)
                .SelectMany(popup => Under<MenuFlyoutItem>(popup.Child))
                .FirstOrDefault(entry => entry.Text == text && entry.ActualWidth > 0);
            return found is not null;
        });
        return found!;
    }

    /// <summary>The button with the text in the dialog that the first sticky shows now.</summary>
    public async Task<Button> DialogButton(string text)
    {
        Button? found = null;
        await Until($"the dialog has {text}", () =>
        {
            found = Dialogs()
                .SelectMany(Under<Button>)
                .FirstOrDefault(button =>
                    button.Content as string == text && button.ActualWidth > 0
                );
            return found is not null;
        });
        return found!;
    }

    /// <summary>The dialogs that the first sticky shows now.</summary>
    public IEnumerable<ContentDialog> Dialogs() =>
        VisualTreeHelper
            .GetOpenPopupsForXamlRoot(Window.Content.XamlRoot)
            .Select(popup => popup.Child)
            .OfType<ContentDialog>();

    /// <summary>
    /// Clicks the title bar of the sticky, in the room left of the Back button, or clicks it
    /// twice.
    /// </summary>
    public Task ClickTitleBar(
        StickyWindow? sticky = null,
        bool right = false,
        bool twice = false
    ) =>
        Click(
            ButtonOf(sticky ?? Window, "Back (Alt+Left)"),
            sticky,
            across: -3,
            right: right,
            twice: twice
        );

    /// <summary>The button of the title bar of the sticky that has the tip.</summary>
    public static Button ButtonOf(StickyWindow sticky, string tip) =>
        Under<Button>((UIElement)sticky.Content)
            .First(button => ToolTipService.GetToolTip(button) as string == tip);

    /// <summary>Clicks the item and waits until its editor has the cursor.</summary>
    public async Task Edit(int item)
    {
        var view = Items()[item];
        var editor = EditorOf(view);
        // Why the marks: the cursor did not come into a clicked item in the CI once, and the core
        // did not hear of a click that put it there (#1175). They tell which part of the click
        // the item saw, and when
        var clock = System.Diagnostics.Stopwatch.StartNew();
        var seen = new List<string>();
        void Mark(string what) => seen.Add($"{what}@{clock.ElapsedMilliseconds}ms");
        // With the focus of the editor: whether it had the cursor before the click, and after
        // the view took the tap
        var tapped = new TappedEventHandler((_, _) => Mark($"tapped ({editor.FocusState})"));
        // Why the rest: the item saw the button go down and come up in the CI, and no tap
        // came (#1301). Nobody knows yet why. These tell what may have taken the tap away:
        // a mouse that moved between the press and the release (their places are in the
        // item, in pixels of the view), a pointer that was taken from the item, a click
        // counted as the second of a double click, rows that changed, and a view that left
        // the window
        string Place(PointerRoutedEventArgs e)
        {
            var place = e.GetCurrentPoint(view).Position;
            return string.Create(CultureInfo.InvariantCulture, $"{place.X:0},{place.Y:0}");
        }
        // The mouse of a click does not move. A mouse that moves on and on must not fill
        // the message
        var moves = 0;
        var pointer = new (RoutedEvent Event, PointerEventHandler Handler)[]
        {
            (UIElement.PointerPressedEvent, (_, e) =>
                Mark($"pressed at {Place(e)} ({editor.FocusState})")
            ),
            (UIElement.PointerReleasedEvent, (_, e) => Mark($"released at {Place(e)}")),
            (UIElement.PointerEnteredEvent, (_, _) => Mark("entered")),
            (UIElement.PointerExitedEvent, (_, _) => Mark("exited")),
            (UIElement.PointerMovedEvent, (_, e) =>
            {
                if (++moves <= 5)
                    Mark($"moved to {Place(e)}");
            }),
            (UIElement.PointerCanceledEvent, (_, _) => Mark("canceled")),
            (UIElement.PointerCaptureLostEvent, (_, _) => Mark("lost the capture")),
        };
        var tappedTwice = new DoubleTappedEventHandler((_, _) => Mark("tapped twice"));
        void RowsChanged(IReadOnlyList<RowChange> changes) =>
            Mark(
                $"rows changed ({string.Join(" ", changes.Select(change => change.GetType().Name))})"
            );
        void Left(object sender, RoutedEventArgs e) => Mark("the view left the window");
        // The view tells the core before this handler runs, as it subscribed first. A core
        // with no item that has the cursor here was not told (#1175)
        void GotFocus(object sender, RoutedEventArgs e) =>
            Mark(
                $"editor got focus (core: {(Shell.View.Outline.FocusedItemId is null ? "no item" : "an item")})"
            );
        void LostFocus(object sender, RoutedEventArgs e) => Mark("editor lost focus");
        foreach (var (happened, handler) in pointer)
            view.AddHandler(happened, handler, true);
        view.AddHandler(UIElement.TappedEvent, tapped, true);
        view.AddHandler(UIElement.DoubleTappedEvent, tappedTwice, true);
        view.Unloaded += Left;
        Shell.RowsChanged += RowsChanged;
        // Not taken away when the click is done: a check after it tells whether the editor
        // lost the cursor later (Looks). Taken away with the screen: once the windows close,
        // GotFocus would read a sticky that is gone, and the throw would end the test run
        editor.GotFocus += GotFocus;
        editor.LostFocus += LostFocus;
        untie.Add(() =>
        {
            editor.GotFocus -= GotFocus;
            editor.LostFocus -= LostFocus;
        });
        lastEdit = seen;
        try
        {
            await Click(view);
            Mark("sent");
            await Until(
                $"item {item} has the cursor",
                // Why the hold too: the core holds the keys until the editor took the
                // keyboard, and the shell sees that it stopped only at the next draw. A key
                // pressed before that went to the core, which threw it away (#1610)
                () => Focused == item && !Shell.View.Outline.KeyRelayHolding,
                () =>
                    $"item saw=[{string.Join(", ", seen)}] "
                    + $"editor visible={editor.Visibility == Visibility.Visible}"
            );
        }
        finally
        {
            foreach (var (happened, handler) in pointer)
                view.RemoveHandler(happened, handler);
            view.RemoveHandler(UIElement.TappedEvent, tapped);
            view.RemoveHandler(UIElement.DoubleTappedEvent, tappedTwice);
            view.Unloaded -= Left;
            Shell.RowsChanged -= RowsChanged;
        }
    }

    /// <summary>What the item of the last <see cref="Edit"/> saw, and when.</summary>
    private List<string> lastEdit = [];

    /// <summary>Takes away the handlers that <see cref="Edit"/> left on the editors.</summary>
    private readonly List<Action> untie = [];

    /// <summary>The editor that has the cursor.</summary>
    public TextBox Editor
    {
        get
        {
            Assert.IsNotNull(Focused, "no editor has the cursor");
            return EditorOf(Items()[Focused.Value]);
        }
    }

    /// <summary>Types into the editor that has the cursor, as the keyboard does.</summary>
    public async Task Type(string text)
    {
        var editor = Editor;
        // What the editor showed on the way, for the report when the text does not come
        // (#1301): letters that never came, or letters that came and were written over
        List<string> shown = [];
        void Changed(object sender, TextChangedEventArgs e) => shown.Add(editor.Text);
        editor.TextChanged += Changed;
        try
        {
            UserInput.Type(text);
            await Until(
                $"the editor shows {text}",
                () => editor.Text.Contains(text, StringComparison.Ordinal),
                () =>
                    $"the editor showed=[{string.Join(" > ", shown.TakeLast(20))}] "
                    + $"its item in the core={(Focused is { } at && at < Rows.Count ? Rows[at].Item.Body : "none")}"
            );
        }
        finally
        {
            editor.TextChanged -= Changed;
        }
    }

    /// <summary>
    /// Puts the cursor of the editor that has it after <paramref name="letters"/>, with the
    /// keys: Home, and the right arrow.
    /// </summary>
    public async Task MoveCursor(int letters)
    {
        var editor = Editor;
        Press(VirtualKey.Home);
        for (var i = 0; i < letters; i++)
            Press(VirtualKey.Right);
        await Until($"the cursor is after {letters} letters", () =>
            editor.SelectionStart == letters && editor.SelectionLength == 0
        );
    }

    /// <summary>Two items, "first" and "second", with the cursor at the end of the second.</summary>
    public async Task TwoItems()
    {
        await Edit(0);
        await Type("first");
        // Why: the editor of the first item tells the core that it lost the cursor a moment after
        // the next one got it. A key pressed before that ends a selection that it starts. A user
        // is not that fast. The view heard it first: it took this event before the test did
        var first = EditorOf(Items()[0]);
        var lost = false;
        void Lost(object sender, RoutedEventArgs e) => lost = true;
        first.LostFocus += Lost;
        untie.Add(() => first.LostFocus -= Lost);
        Press(VirtualKey.Enter);
        await Until("the cursor is in the new item", () => Items().Count == 2 && Focused == 1);
        await Type("second");
        await Until("the core has both and edits the second", () =>
            BodiesAre("first", "second")
            && Rows[1].IsEditing
            && Shell.View.Outline.FocusedItemId == Rows[1].Item.Id
            && Focused == 1
            && !Shell.View.Outline.KeyRelayHolding
        );
        await Until("the editor of the first item has told that it lost the cursor", () => lost);
        // Why a time still: with the waits above and no time, Shift+Up right after this did not
        // start a selection now and then in the CI (#1609, run 47319880851). Something else
        // that WinUI sends late is not seen yet, and this machine cannot run the screen tests
        // to find it. A user is not that fast
        await Task.Delay(100);
    }

    /// <summary>
    /// Moves, sizes or minimizes the window of the sticky by <paramref name="change"/>, and waits
    /// until the window has heard it. WinUI tells the sticky of the change late, and the sticky
    /// keeps its place then. The window heard it first: it took this event before the test did.
    /// </summary>
    public static async Task Changed(StickyWindow sticky, Action change)
    {
        var heard = false;
        void Heard(
            Microsoft.UI.Windowing.AppWindow window,
            Microsoft.UI.Windowing.AppWindowChangedEventArgs e
        )
        {
            if (e.DidPositionChange || e.DidSizeChange)
                heard = true;
        }
        sticky.AppWindow.Changed += Heard;
        try
        {
            change();
            await Until("the window has heard that it changed", () => heard);
        }
        finally
        {
            sticky.AppWindow.Changed -= Heard;
        }
    }

    /// <summary>Whether the search box of the first sticky has the cursor, where the keys go.</summary>
    public bool SearchBoxHasTheCursor()
    {
        var view = FocusManager.GetFocusedElement(Window.Content.XamlRoot) as DependencyObject;
        while (view is not null and not SearchBox)
            view = VisualTreeHelper.GetParent(view);
        return view is not null;
    }

    /// <summary>The bodies of the selected items.</summary>
    public List<string> Selected() =>
        [.. Rows.Where(row => row.IsSelected).Select(row => row.Item.Body)];

    /// <summary>
    /// Two items, with the second one selected by Shift+Up in its editor. The keys go to the
    /// sticky then: no editor has the cursor while items are selected.
    /// </summary>
    public async Task SecondOfTwoSelected()
    {
        await TwoItems();
        Press(VirtualKey.Up, Held.Shift);
        await Until("the second item is selected and no editor has the cursor", () =>
            SelectedAre("second") && Focused is null
        );
    }

    /// <summary>Puts the text on the clipboard of Windows, as another app does.</summary>
    public static void PutOnClipboard(string text)
    {
        var content = new DataPackage();
        content.SetText(text);
        Clipboard.SetContent(content);
    }

    /// <summary>
    /// Puts a picture of one pixel on the clipboard of Windows as a bitmap, as a screenshot
    /// tool does.
    /// </summary>
    public static async Task PutImageOnClipboard()
    {
        var stream = new Windows.Storage.Streams.InMemoryRandomAccessStream();
        var encoder = await Windows.Graphics.Imaging.BitmapEncoder.CreateAsync(
            Windows.Graphics.Imaging.BitmapEncoder.PngEncoderId,
            stream
        );
        encoder.SetPixelData(
            Windows.Graphics.Imaging.BitmapPixelFormat.Bgra8,
            Windows.Graphics.Imaging.BitmapAlphaMode.Premultiplied,
            1,
            1,
            96,
            96,
            [0, 0, 255, 255]
        );
        await encoder.FlushAsync();
        var content = new DataPackage();
        content.SetBitmap(
            Windows.Storage.Streams.RandomAccessStreamReference.CreateFromStream(stream)
        );
        Clipboard.SetContent(content);
    }

    /// <summary>Waits until the clipboard of Windows has the text.</summary>
    public static async Task UntilClipboardHas(string text)
    {
        var deadline = DateTime.Now.AddSeconds(10);
        string? found = null;
        while (found != text)
        {
            if (DateTime.Now > deadline)
                Assert.Fail(
                    $"the clipboard never had {text}: it has {found}\n{current?.Describe()}"
                );
            // The time between two looks at the clipboard, as in Until: Windows tells this
            // process of no change to it
            await Task.Delay(10);
            var content = Clipboard.GetContent();
            found = content.Contains(StandardDataFormats.Text)
                ? (await content.GetTextAsync()).Replace("\r\n", "\n")
                : null;
        }
    }

    /// <summary>Presses the key in the window in front.</summary>
    public static void Press(VirtualKey key, Held held = Held.None)
    {
        current?.Note($"pressed {(held == Held.None ? "" : $"{held}+")}{key}");
        UserInput.Press(key, held);
    }

    private static IntPtr Handle(StickyWindow window) =>
        WinRT.Interop.WindowNative.GetWindowHandle(window);

    /// <summary>The elements of the type under the parent, at every depth.</summary>
    public static IEnumerable<T> Under<T>(DependencyObject parent)
        where T : DependencyObject
    {
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(parent); i++)
        {
            var child = VisualTreeHelper.GetChild(parent, i);
            if (child is T found)
                yield return found;
            foreach (var deeper in Under<T>(child))
                yield return deeper;
        }
    }

    public async ValueTask DisposeAsync()
    {
        current = null;
        FocusManager.GotFocus -= FocusMoved;
        foreach (var handlers in untie)
            handlers();
        Desk.End();
        // The windows close on a later turn of the UI thread
        await Until("the stickies are closed", () => Desk.Stickies.Count == 0);
        server.Dispose();
        try
        {
            Directory.Delete(folder, recursive: true);
        }
        catch (DirectoryNotFoundException)
        {
            // No sticky was kept
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct Point
    {
        public int X;
        public int Y;
    }

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool SetForegroundWindow(IntPtr window);

    [DllImport("user32.dll")]
    private static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    private static extern IntPtr GetCapture();

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool ClientToScreen(IntPtr window, ref Point point);

    [DllImport("user32.dll")]
    private static extern IntPtr WindowFromPoint(Point point);

    /// <summary>The top window of a window, for <see cref="GetAncestor"/>.</summary>
    private const uint RootWindow = 2;

    [DllImport("user32.dll")]
    private static extern IntPtr GetAncestor(IntPtr window, uint which);

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr window, out int process);

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetCursorPos(out Point point);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetClassName(IntPtr window, [Out] char[] name, int capacity);
}
