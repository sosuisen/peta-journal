//! A callout of an atlas page as it is written (ADR 097): an item whose body is one NOTE alert
//! of Markdown.

/// The text of a callout: what is written inside the alert, without the spaces around it.
/// None for a body that is no callout.
pub fn text(body: &str) -> Option<String> {
    let mut lines = body.lines();
    lines.next().filter(|first| *first == ">>> [!NOTE]")?;
    let inside: Vec<&str> = lines.take_while(|line| *line != ">>>").collect();
    Some(inside.join("\n").trim().to_string())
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
}
