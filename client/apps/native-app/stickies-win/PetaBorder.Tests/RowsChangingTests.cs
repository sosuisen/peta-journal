namespace PetaBorder.Tests;

/// <summary>
/// The focus stays in the editor of a row that stays, while the window applies a change of the
/// rows: the list of WinUI may move it then, by itself (#1301).
/// </summary>
public sealed class RowsChangingTests
{
    // 行の変化を当てている間、まだ一覧に残り、入力欄が見えている行からのフォーカスの移動は、止める。
    [Fact]
    public void The_focus_stays_in_the_editor_of_a_row_that_stays_while_the_rows_change()
    {
        var changing = new RowsChanging();
        var kept = false;

        changing.During(() => kept = changing.KeepsFocus(editorStays: true));

        Assert.True(kept);
    }

    // 行の変化を当てていないときのフォーカスの移動は、止めない。利用者のクリック、Tab、ほかの窓への移動である。
    [Fact]
    public void A_move_of_the_focus_while_no_rows_change_is_not_stopped()
    {
        var changing = new RowsChanging();

        Assert.False(changing.KeepsFocus(editorStays: true));
    }

    // 行の変化を当てている間でも、外される行や、隠れた入力欄からのフォーカスの移動は、止めない。止めると、フォーカスが見えない欄に残る。
    [Fact]
    public void A_move_away_from_an_editor_that_leaves_or_hides_is_not_stopped_while_the_rows_change()
    {
        var changing = new RowsChanging();
        var kept = true;

        changing.During(() => kept = changing.KeepsFocus(editorStays: false));

        Assert.False(kept);
    }

    // 行の変化を当て終えたあとのフォーカスの移動は、止めない。利用者のクリックや Tab である。
    [Fact]
    public void A_move_of_the_focus_after_a_change_that_ended_is_not_stopped()
    {
        var changing = new RowsChanging();

        changing.During(() => { });

        Assert.False(changing.KeepsFocus(editorStays: true));
    }

    // 行の変化の途中で例外が出ても、当て終えたあとのフォーカスの移動は、止めない。止め続けると、利用者がどこにもカーソルを動かせなくなる。
    [Fact]
    public void A_move_of_the_focus_after_a_change_that_failed_is_not_stopped()
    {
        var changing = new RowsChanging();

        Assert.Throws<InvalidOperationException>(() =>
            changing.During(() => throw new InvalidOperationException())
        );

        Assert.False(changing.KeepsFocus(editorStays: true));
    }
}
