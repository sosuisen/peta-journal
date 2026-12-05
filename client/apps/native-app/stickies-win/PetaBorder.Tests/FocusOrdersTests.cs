using System.Collections.ObjectModel;
using System.Text.Json;
using PetaTypes;

namespace PetaBorder.Tests;

/// <summary>
/// The orders of the core to put the cursor in an editor, and the keys that the core holds for
/// them (ADR 104, decisions 2 and 3).
/// </summary>
public sealed class FocusOrdersTests
{
    private static DeferredKey Key(string key) => new() { Key = key, Code = "" };

    /// <summary>The lines a step writes in the log: a key the shell inserts is a line of its own.</summary>
    private static IEnumerable<string> Lines(JsonElement step)
    {
        var by = step.GetProperty("by").GetString();
        if (step.TryGetProperty("enter", out var enter))
            return
            [
                $"user enter {enter.GetProperty("item").GetString()} {enter.GetProperty("cursor").GetInt32()}",
            ];
        if (step.TryGetProperty("key", out var key))
            return [$"user key {key.GetString()}"];
        // Only the core hears of it: what follows comes from the core
        if (step.TryGetProperty("does", out var does))
            return [$"{by} {does.GetString()}"];
        if (step.TryGetProperty("focusEditor", out var order))
            return
            [
                $"core focusEditor {order.GetProperty("item").GetString()} [{string.Join(' ', Keys(order))}]",
            ];
        if (step.TryGetProperty("keyRelayHolding", out var holding))
            return [$"core keyRelayHolding {holding.GetBoolean()}"];
        if (step.TryGetProperty("keyboardTaken", out var taken))
            return [$"os keyboardTaken {taken.GetBoolean()}"];
        if (step.TryGetProperty("keyHeld", out var held))
            return [$"shell keyHeld {held.GetString()}"];
        if (step.TryGetProperty("insertKeys", out var inserted))
            return inserted.EnumerateArray().Select(key => $"shell insert {key.GetString()}");
        return [$"{by} answer {step.GetProperty("answer").GetString()}"];
    }

    private static IEnumerable<string> Keys(JsonElement order) =>
        order.GetProperty("replayKeys").EnumerateArray().Select(key => key.GetString()!);

    // races.json の focus の例（共通のテスト focus-races）を、すべて回す。シェルは、預かる間のキーをコアに預け、入力欄がキーボードを取ってから、注文のキーを入れて答える。
    [Fact]
    public void The_shell_holds_the_keys_in_the_core_and_answers_after_the_field_took_the_keyboard()
    {
        using var file = JsonDocument.Parse(File.ReadAllText(ToldBodiesTests.RacesFile()));
        var examples = file.RootElement.GetProperty("focus").EnumerateArray().ToList();
        List<string> ran = [];

        foreach (var example in examples)
        {
            List<string> log = [];
            var orders = new FocusOrders(
                hold: key => log.Add($"shell keyHeld {key.Key}"),
                answer: _ => log.Add("shell answer focusEditor")
            );
            var field = example.GetProperty("start").GetProperty("editing").GetString()!;
            var number = 0U;
            var steps = example.GetProperty("steps").EnumerateArray().ToList();

            foreach (var step in steps.Where(step => step.GetProperty("by").GetString() != "shell"))
            {
                log.AddRange(Lines(step));
                if (step.TryGetProperty("key", out var key))
                {
                    Assert.True(orders.Pressed(Key(key.GetString()!)));
                }
                else if (step.TryGetProperty("focusEditor", out var order))
                {
                    field = order.GetProperty("item").GetString()!;
                    orders.Given(
                        ++number,
                        field,
                        new ObservableCollection<DeferredKey>(Keys(order).Select(Key))
                    );
                }
                else if (step.TryGetProperty("keyRelayHolding", out var holding))
                {
                    orders.Holding = holding.GetBoolean();
                }
                else if (step.TryGetProperty("keyboardTaken", out _))
                {
                    orders.KeyboardTaken(field, keys =>
                        log.AddRange(keys.Select(key => $"shell insert {key.Key}"))
                    );
                }
            }

            Assert.Equal(steps.SelectMany(Lines), log);
            ran.Add(example.GetProperty("id").GetString()!);
        }

        Assert.NotEmpty(ran);
        Assert.Equal(examples.Select(example => example.GetProperty("id").GetString()), ran);
    }

    // コアが預かっていない間のキーは、預けず、入力欄に入る。
    [Fact]
    public void A_key_goes_to_the_field_while_the_core_holds_none()
    {
        List<string> held = [];
        var orders = new FocusOrders(key => held.Add(key.Key), _ => { });

        Assert.False(orders.Pressed(Key("x")));
        Assert.Empty(held);
    }

    // ほかの項目の注文は、その項目の入力欄がキーボードを取るまで、答えられずに待つ。
    [Fact]
    public void An_order_for_another_item_waits_for_its_own_field()
    {
        List<uint> answered = [];
        var orders = new FocusOrders(_ => { }, answered.Add);
        orders.Given(1, "b", []);

        orders.KeyboardTaken("a", _ => Assert.Fail("no keys for a"));
        Assert.Empty(answered);

        orders.KeyboardTaken("b", _ => { });
        Assert.Equal([1U], answered);
    }

    // 利用者のクリックでキーボードを持つ入力欄の項目に、キーつきの注文の宛先が先に届いても、その注文で入力欄がキーボードを取るまで、キーを入れず、答えない。窓は、注文と一緒に来た描き直しを当て、カーソルを置いてから、キーを入れる（ADR 104 の決定2と3、#1669 の見直し）。
    [Fact]
    public void An_order_for_the_field_the_user_clicked_waits_until_the_order_takes_the_keyboard()
    {
        List<string> events = [];
        var orders = new FocusOrders(_ => { }, id => events.Add($"answer {id}"));
        void Insert(IReadOnlyList<DeferredKey> keys) =>
            events.AddRange(keys.Select(key => key.Key));
        orders.KeyboardTaken("a", Insert);

        orders.Given(7, "a", [Key("x")]);
        Assert.Empty(events);

        orders.KeyboardTaken("a", Insert);
        Assert.Equal(["x", "answer 7"], events);
    }

    // 窓は、宛先がまだ届いていない注文の番号を実行しない。宛先が届いたら、その番号と、それより前の番号を実行してよい。番号は、コアが注文を出すとすぐにビューに入り、宛先は、あとでメインスレッドを通って届く（#1301）。
    [Fact]
    public void The_window_carries_out_an_order_only_once_its_address_is_here()
    {
        var orders = new FocusOrders(_ => { }, _ => { });
        Assert.False(orders.Ready(1));

        orders.Given(5, "a", []);
        Assert.True(orders.Ready(1));
        Assert.False(orders.Ready(2));

        orders.Given(6, "b", []);
        Assert.True(orders.Ready(2));
    }

    // 項目を名指さない注文の、預けたキーは、キーボードを取った入力欄に入る。コアは、最初の項目の入力欄を意味する。
    [Fact]
    public void The_keys_of_an_order_for_no_item_go_into_the_field_that_takes_the_keyboard()
    {
        List<string> events = [];
        var orders = new FocusOrders(_ => { }, id => events.Add($"answer {id}"));
        orders.Given(3, null, [Key("x")]);

        orders.KeyboardTaken("a", keys => events.AddRange(keys.Select(key => key.Key)));

        Assert.Equal(["x", "answer 3"], events);
    }

    // あとの注文に置き換えられた、ほかの項目への注文は、答えるが、そのキーはこの入力欄に入れない。
    [Fact]
    public void The_keys_of_an_order_that_a_later_one_replaced_do_not_go_into_the_field()
    {
        List<string> events = [];
        var orders = new FocusOrders(_ => { }, id => events.Add($"answer {id}"));
        orders.Given(3, "b", [Key("x")]);
        orders.Given(4, "a", [Key("y")]);

        orders.KeyboardTaken("a", keys => events.AddRange(keys.Select(key => key.Key)));

        Assert.Equal(["answer 3", "y", "answer 4"], events);
    }
}
