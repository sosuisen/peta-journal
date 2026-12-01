//! A callout of an atlas page as it is written (ADR 097): an item whose body is one NOTE alert
//! of Markdown.

/// The mark of the alert a callout is, in any case of its letters
const NOTE: &str = "[!NOTE]";

/// The text of a callout: what is written inside the alert, without the spaces around it.
/// None for a body that is no callout: one that is not one NOTE alert and nothing else.
pub fn text(body: &str) -> Option<String> {
    let mut lines = body.lines().skip_while(|line| is_blank(line));
    let marks = opening(lines.next()?)?;
    let lines: Vec<&str> = lines.collect();
    let inside = fenced(&lines, marks)?;
    Some(inside.join("\n").trim().to_string())
}

/// The number of `>` a line opens the fence of a NOTE alert with; none for any other line.
fn opening(line: &str) -> Option<usize> {
    let line = unindented(line);
    let marks = line.len() - line.trim_start_matches('>').len();
    let mark = line[marks..].strip_prefix(' ')?;
    (marks >= 3 && mark.eq_ignore_ascii_case(NOTE)).then_some(marks)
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
}
