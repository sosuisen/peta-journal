namespace PetaBorder.Tests;

/// <summary>
/// The focus stays in the editor of a row that stays, while the window applies a change of the
/// rows: the list of WinUI moves it then by what it knows of the focus, which may be old (#1301).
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
}
