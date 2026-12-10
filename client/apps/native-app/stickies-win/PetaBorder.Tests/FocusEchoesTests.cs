namespace PetaBorder.Tests;

/// <summary>
/// The GotFocus that only echoes the focus the shell gave an editor, which the core knows of
/// already (#1688), and the GotFocus and the LostFocus that are old (#1301).
/// </summary>
public sealed class FocusEchoesTests
{
    // シェルがフォーカスを与えた欄の GotFocus は、こだまで、コアに伝えない。
    [Fact]
    public void The_GotFocus_of_the_focus_the_shell_gave_is_an_echo()
    {
        var echoes = new FocusEchoes();

        echoes.Gave(hadFocus: false);

        Assert.Equal(GotFocusIs.Echo, echoes.GotFocus(hasFocus: true));
    }

    // シェルが与えていないフォーカスの GotFocus は、こだまではなく、コアに伝える。
    [Fact]
    public void A_GotFocus_the_shell_did_not_give_is_not_an_echo()
    {
        var echoes = new FocusEchoes();

        Assert.Equal(GotFocusIs.Users, echoes.GotFocus(hasFocus: true));
    }

    // こだまは一度だけである。次の GotFocus は、コアに伝える。
    [Fact]
    public void Only_the_first_GotFocus_after_the_focus_was_given_is_an_echo()
    {
        var echoes = new FocusEchoes();
        echoes.Gave(hadFocus: false);
        echoes.GotFocus(hasFocus: true);

        Assert.Equal(GotFocusIs.Users, echoes.GotFocus(hasFocus: true));
    }

    // すでにフォーカスを持っていた欄には、GotFocus が来ない。そのため、こだまを待たない。
    [Fact]
    public void A_field_that_had_the_focus_already_waits_for_no_echo()
    {
        var echoes = new FocusEchoes();

        echoes.Gave(hadFocus: true);

        Assert.Equal(GotFocusIs.Users, echoes.GotFocus(hasFocus: true));
    }

    // フォーカスを与えられなかったときは、こだまを待たない。
    [Fact]
    public void No_echo_is_waited_for_when_the_focus_could_not_be_given()
    {
        var echoes = new FocusEchoes();
        echoes.Gave(hadFocus: false);

        echoes.Failed();

        Assert.Equal(GotFocusIs.Users, echoes.GotFocus(hasFocus: true));
    }

    // 行がその欄を離れたら、こだまを待たない。あとの本物のフォーカスを飲み込まないため。
    [Fact]
    public void No_echo_is_waited_for_after_the_row_left_the_field()
    {
        var echoes = new FocusEchoes();
        echoes.Gave(hadFocus: false);

        echoes.Forget();

        Assert.Equal(GotFocusIs.Users, echoes.GotFocus(hasFocus: true));
    }

    // 欄がまたフォーカスを持っているときに来た LostFocus は、前の移動の古い知らせである。カーソルが離れたことにしない（#1301）。
    [Fact]
    public void A_LostFocus_that_comes_when_the_field_has_the_focus_again_is_old()
    {
        var echoes = new FocusEchoes();

        Assert.False(echoes.LostFocus(hasFocus: true, windowActive: true));
    }

    // 欄がフォーカスを持たないときの LostFocus は、カーソルが欄を離れたことである。
    [Fact]
    public void A_LostFocus_that_comes_when_the_field_has_no_focus_means_the_cursor_left()
    {
        var echoes = new FocusEchoes();

        Assert.True(echoes.LostFocus(hasFocus: false, windowActive: true));
    }

    // 窓が非アクティブのときの LostFocus は、欄がフォーカスを持つと見えても、カーソルが離れたことである。窓を離れても、WinUI は欄のフォーカスを残すため（#1301、#1852 の見直し）。
    [Fact]
    public void A_LostFocus_that_comes_while_the_window_is_inactive_means_the_cursor_left()
    {
        var echoes = new FocusEchoes();

        Assert.True(echoes.LostFocus(hasFocus: true, windowActive: false));
    }

    // カーソルが離れた LostFocus のあとは、こだまを待たない。あとの本物のフォーカスを飲み込まないため。
    [Fact]
    public void No_echo_is_waited_for_after_a_LostFocus_that_means_the_cursor_left()
    {
        var echoes = new FocusEchoes();
        echoes.Gave(hadFocus: false);

        echoes.LostFocus(hasFocus: false, windowActive: true);

        Assert.Equal(GotFocusIs.Users, echoes.GotFocus(hasFocus: true));
    }

    // 古い LostFocus のあとも、シェルが与えたフォーカスの GotFocus は、こだまである。コアは、そのカーソルを知っている。
    [Fact]
    public void The_echo_is_still_waited_for_after_an_old_LostFocus()
    {
        var echoes = new FocusEchoes();
        echoes.Gave(hadFocus: false);

        echoes.LostFocus(hasFocus: true, windowActive: true);

        Assert.Equal(GotFocusIs.Echo, echoes.GotFocus(hasFocus: true));
    }

    // 欄がもうフォーカスを持たないときに来た GotFocus は、前の移動の古い知らせである。コアに伝えない（#1301）。
    [Fact]
    public void A_GotFocus_that_comes_when_the_field_has_lost_the_focus_again_is_old()
    {
        var echoes = new FocusEchoes();

        Assert.Equal(GotFocusIs.Old, echoes.GotFocus(hasFocus: false));
    }

    // シェルが与えたフォーカスの GotFocus が古い知らせとして来たら、そのこだまは来たものとして、もう待たない。待ち続けると、あとで利用者がその欄に入れたフォーカスを、こだまとして飲み込む（#1852 の見直し）。
    [Fact]
    public void No_echo_is_waited_for_after_an_old_GotFocus()
    {
        var echoes = new FocusEchoes();
        echoes.Gave(hadFocus: false);
        echoes.GotFocus(hasFocus: false);

        Assert.Equal(GotFocusIs.Users, echoes.GotFocus(hasFocus: true));
    }
}
