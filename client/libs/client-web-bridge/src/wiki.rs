//! What the dialog of a text of an atlas asks about its text, which the core does not keep: how
//! an opening just typed closes, and where a picked page name goes in a `[[wiki link]]` (#1386).

use client_core_api::util::utf16::{chars_of_utf16, utf16_of_chars};

/// What a text typed from `before` to `text` becomes with the cursor at the UTF-16 place
/// `cursor`, as the editor of a page closes an opening just typed. None when it stays as it is.
pub fn closed_at(before: &str, text: &str, cursor: u64) -> Option<String> {
    let units = usize::try_from(cursor).unwrap_or(usize::MAX);
    client_core_api::candidate::ops::outline_events::closed_typing(
        before,
        text,
        chars_of_utf16(text, units),
    )
}

/// The text with the page name `title` put into the link that the cursor at the UTF-16 place
/// `cursor` is in, and the UTF-16 place right after the name. None outside a link.
pub fn picked_at(text: &str, cursor: u64, title: &str) -> Option<(String, usize)> {
    let units = usize::try_from(cursor).unwrap_or(usize::MAX);
    let (picked, chars) =
        client_core_api::candidate::ops::wiki::picked_at(text, chars_of_utf16(text, units), title)?;
    let after = utf16_of_chars(&picked, chars);
    Some((picked, after))
}

#[cfg(test)]
mod tests {
    use super::*;

    // 打った`[[`は、ページの編集欄と同じく閉じる。位置はUTF-16で数える。短くなった文は閉じない。
    #[test]
    fn an_opening_typed_is_closed_with_the_cursor_counted_in_utf16() {
        assert_eq!(closed_at("👍", "👍[[", 4), Some("👍[[]]".into()));
        assert_eq!(closed_at("👍[[a", "👍[[", 4), None);
    }

    // 選んだページ名を入れた文と、その後のカーソルを答える。位置はUTF-16で数える。リンクの外では何も答えない。
    #[test]
    fn a_picked_name_gives_the_text_and_the_cursor_after_it_in_utf16() {
        assert_eq!(
            picked_at("👍[[no]]", 5, "Notes"),
            Some(("👍[[Notes]]".into(), 9))
        );
        assert_eq!(picked_at("ab [[no]]", 1, "Notes"), None);
    }
}
