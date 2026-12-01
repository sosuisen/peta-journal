//! A callout of an atlas page as it is written (ADR 097): an item whose body is one NOTE alert
//! of Markdown.

/// The mark of the alert a callout is, in any case of its letters
const NOTE: &str = "[!NOTE]";

/// The body of a callout of the text, as the core writes it: the text inside a fence. The
/// core writes no other form (ADR 097).
pub fn body(text: &str) -> String {
    format!(">>> {NOTE}\n{text}\n>>>")
}

/// The text of a callout: what is written inside the alert, without the spaces around it.
/// None for a body that is no callout: one that is not one NOTE alert and nothing else.
///
/// The alert is read in both forms of Markdown: inside a fence (`>>> [!NOTE]` to `>>>`), and
/// quoted line by line (`> [!NOTE]`, then `> text`).
pub fn text(body: &str) -> Option<String> {
    let mut lines = body.lines().skip_while(|line| is_blank(line));
    let (marks, title) = opening(lines.next()?)?;
    let lines: Vec<&str> = lines.collect();
    if lines.iter().any(|line| may_define_footnote(line)) {
        return None;
    }
    let inside = if marks == 1 {
        quoted(&lines)?
    } else {
        fenced(&lines, marks)?.to_vec()
    };
    let inside = inside.join("\n");
    let text = match title {
        "" => inside,
        title => format!("[{title}] {inside}"),
    };
    Some(text.trim().to_string())
}

/// The number of `>` a line opens a NOTE alert with, and the title of the alert: what follows
/// the mark, empty without one. The number is one for a quote and three or more for a fence.
/// None for any other line.
fn opening(line: &str) -> Option<(usize, &str)> {
    let line = unindented(line);
    let marks = line.len() - line.trim_start_matches('>').len();
    let rest = line[marks..].strip_prefix(' ')?;
    let (mark, title) = rest.split_at_checked(NOTE.len())?;
    (matches!(marks, 1 | 3..) && mark.eq_ignore_ascii_case(NOTE)).then_some((marks, title.trim()))
}

/// The lines of a quote, each without its `>` and the one space after it. Blank lines may
/// follow the quote. None when any other line has no `>`: Markdown reads such a line as more
/// of the last paragraph or as a block after the quote, and only a parser can tell which.
fn quoted<'a>(lines: &[&'a str]) -> Option<Vec<&'a str>> {
    let blank = lines.iter().rev().take_while(|line| is_blank(line)).count();
    lines[..lines.len() - blank]
        .iter()
        .map(|line| {
            let line = unindented(line).strip_prefix('>')?;
            Some(line.strip_prefix(' ').unwrap_or(line))
        })
        .collect()
}

/// The lines inside a fence of `marks` marks: those before the line that closes it, or all of
/// them in a fence that is not closed. None when something is written after the closing line:
/// the body is more than the alert then.
fn fenced<'a, 'b>(lines: &'b [&'a str], marks: usize) -> Option<&'b [&'a str]> {
    let Some(end) = lines.iter().position(|line| closes(line, marks)) else {
        return Some(lines);
    };
    lines[end + 1..]
        .iter()
        .all(|line| is_blank(line))
        .then_some(&lines[..end])
}

/// Whether a line may define a footnote (`[^name]: text`). Markdown lifts the definition out
/// of the alert, so the body is more than the alert then. Only a parser can tell whether the
/// line does define one, so any line with `[^` and a later `]:` counts.
fn may_define_footnote(line: &str) -> bool {
    line.split_once("[^")
        .is_some_and(|(_, rest)| rest.contains("]:"))
}

/// Whether a line is blank as Markdown reads it: nothing but spaces and tabs.
fn is_blank(line: &str) -> bool {
    line.trim_matches([' ', '\t']).is_empty()
}

/// Whether a line closes a fence of `marks` marks: it has that many `>` or more and nothing
/// else but spaces after them.
fn closes(line: &str, marks: usize) -> bool {
    let line = unindented(line).trim_end_matches([' ', '\t']);
    line.len() >= marks && line.bytes().all(|byte| byte == b'>')
}

/// A line without the spaces a block of Markdown may be indented by: three at most. A line
/// with more is code and is left as it is.
fn unindented(line: &str) -> &str {
    let rest = line.trim_start_matches(' ');
    if line.len() - rest.len() <= 3 {
        rest
    } else {
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 複数行の形（`>>> [!NOTE]`の行と`>>>`の行の間）の本文から、中の文が取り出される。前後の空白は除かれる。
    #[test]
    fn the_text_of_a_callout_is_what_is_written_inside_its_fence() {
        assert_eq!(text(">>> [!NOTE]\nHello\n>>>").as_deref(), Some("Hello"));
        assert_eq!(
            text(">>> [!NOTE]\n\n one\n\ntwo \n\n>>>\n").as_deref(),
            Some("one\n\ntwo")
        );
        assert_eq!(text(">>> [!NOTE]\n>>>").as_deref(), Some(""));
    }

    // フェンスは、開きの印の数以上の`>`だけの行で閉じる。閉じの行は3つまでの空白で字下げでき、後ろに空白を持てる。閉じていないフェンスは、最後までが中の文である。
    #[test]
    fn a_fence_is_closed_by_a_line_of_no_fewer_marks_than_it_opens_with() {
        assert_eq!(
            text(">>>> [!NOTE]\na\n>>>\nb\n>>>>").as_deref(),
            Some("a\n>>>\nb")
        );
        assert_eq!(text(">>> [!NOTE]\na\n>>>>>").as_deref(), Some("a"));
        assert_eq!(text(">>> [!NOTE]\na\n   >>> \t").as_deref(), Some("a"));
        assert_eq!(
            text(">>> [!NOTE]\na\n    >>>").as_deref(),
            Some("a\n    >>>")
        );
        assert_eq!(text(">>> [!NOTE]\na\n>>> b").as_deref(), Some("a\n>>> b"));
        assert_eq!(
            text(">>> [!NOTE]\r\na\r\nb\r\n>>>\r\n").as_deref(),
            Some("a\nb")
        );
    }

    // NOTEのアラート1つだけの本文が、吹き出しである。`[!note]`は大文字と小文字を区別しない。開きの行は3つまでの空白で字下げでき、前に空の行を持てる。閉じの行のあとは、空の行だけである。
    #[test]
    fn a_body_that_is_one_note_alert_and_nothing_else_is_a_callout() {
        for body in [
            ">>> [!note]\na\n>>>",
            ">>> [!Note]\na\n>>>",
            "   >>> [!NOTE]\na\n>>>",
            "\n \t\n>>> [!NOTE]\na\n>>>",
            ">>> [!NOTE]\na\n>>>\n\n \t\n",
        ] {
            assert_eq!(text(body).as_deref(), Some("a"), "{body:?}");
        }
    }

    // NOTEのアラート1つでない本文は、吹き出しではない。ほかの種類のアラート、印の数が2つの行、印のあとの空白が1つでない行、閉じの行のあとに文のある本文などである。
    #[test]
    fn a_body_that_is_not_one_note_alert_is_no_callout() {
        for body in [
            "",
            "Hello",
            "[!NOTE]",
            ">>> [!TIP]\na\n>>>",
            ">>> [!NOTES]\na\n>>>",
            ">>>\n[!NOTE]\na\n>>>",
            ">>>[!NOTE]\na\n>>>",
            ">>>  [!NOTE]\na\n>>>",
            ">> [!NOTE]\n>> a",
            "    >>> [!NOTE]\na\n>>>",
            "\u{3000}\n>>> [!NOTE]\na\n>>>",
            "Hello\n>>> [!NOTE]\na\n>>>",
            ">>> [!NOTE]\na\n>>>\nafter",
            ">>> [!NOTE]\na\n>>>\n\n>>> [!NOTE]\nb\n>>>",
            ">>> [!NOTE]\na\n>>>\nb\n>>>",
        ] {
            assert_eq!(text(body), None, "{body:?}");
        }
    }

    // 1行ずつ`>`を付ける形の本文からも、中の文が取り出される。行の頭の`>`と、そのあとの空白1つは除かれる。
    #[test]
    fn the_text_of_a_callout_quoted_line_by_line_is_its_lines_without_their_marks() {
        assert_eq!(text("> [!NOTE]\n> one\n> two").as_deref(), Some("one\ntwo"));
        assert_eq!(
            text("> [!note]\n>one\n   >  two\n>\n> three\n\n \n").as_deref(),
            Some("one\n two\n\nthree")
        );
        assert_eq!(text("> [!NOTE]").as_deref(), Some(""));
    }

    // 1行ずつ`>`を付ける形で、`>`のない行が文の途中にある本文は、吹き出しではない。
    #[test]
    fn a_quote_with_a_line_without_its_mark_is_no_callout() {
        for body in [
            "> [!NOTE]\n> a\nlazy",
            "> [!NOTE]\n> a\n\n> b",
            "> [!NOTE]\n> a\n    > b",
            ">[!NOTE]\n> a",
            "> [!TIP]\n> a",
        ] {
            assert_eq!(text(body), None, "{body:?}");
        }
    }

    // 題の付いたアラートの文は、`[]`で囲んだ題、半角スペース1つ、中の文の順である。題は、印のあとに書いた文字から前後の空白を除いたものである。
    #[test]
    fn the_text_of_a_callout_with_a_title_has_the_title_in_brackets_before_it() {
        assert_eq!(
            text(">>> [!NOTE] Title\none\ntwo\n>>>").as_deref(),
            Some("[Title] one\ntwo")
        );
        assert_eq!(
            text("> [!note]  My title \t\n> one").as_deref(),
            Some("[My title] one")
        );
        assert_eq!(text(">>> [!NOTE]x\none\n>>>").as_deref(), Some("[x] one"));
        // Spaces after the mark are no title
        assert_eq!(text(">>> [!NOTE] \t\none\n>>>").as_deref(), Some("one"));
        // A title alone is shown
        assert_eq!(text(">>> [!NOTE] Title\n>>>").as_deref(), Some("[Title]"));
    }

    // 文を包むと、`>>> [!NOTE]`の行と`>>>`の行に挟まれた本文になる。その本文からは、同じ文が取り出される。
    #[test]
    fn a_text_is_wrapped_in_the_fence_of_a_note_alert() {
        assert_eq!(body("Hello"), ">>> [!NOTE]\nHello\n>>>");
        assert_eq!(body("one\n\n> two"), ">>> [!NOTE]\none\n\n> two\n>>>");
        assert_eq!(text(&body("one\n\n> two")).as_deref(), Some("one\n\n> two"));
    }

    // 脚注の定義の行（`[^1]: 注`）を中に持つNOTEのアラートも、吹き出しであり、その文は書いたとおりである。Markdownは定義をアラートの外に出すが、例外の場合は文字を書いたとおりに見せるためである。
    #[test]
    fn a_note_alert_with_a_footnote_definition_inside_is_a_callout_with_its_text_as_written() {
        assert_eq!(
            text(">>> [!NOTE]\n会議は月曜[^1]\n\n[^1]: 祝日なら火曜\n>>>").as_deref(),
            Some("会議は月曜[^1]\n\n[^1]: 祝日なら火曜")
        );
        assert_eq!(
            text("> [!NOTE]\n> 会議は月曜[^1]\n>\n> [^1]: 祝日なら火曜").as_deref(),
            Some("会議は月曜[^1]\n\n[^1]: 祝日なら火曜")
        );
        assert_eq!(
            text("> [!NOTE]\n> a\n> > [^n]: note").as_deref(),
            Some("a\n> [^n]: note")
        );
        // The mark of a footnote in a text defines none
        assert_eq!(
            text(">>> [!NOTE]\nsee[^1] it\n>>>").as_deref(),
            Some("see[^1] it")
        );
    }
}
