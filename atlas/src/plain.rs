//! Reads the outline of an atlas page that is a plain page (ADR 053): anybody may write it,
//! in the outline or in the `.md`, so what an item is comes from its body and its place in the
//! tree, and not from marks the server once left on it.
//!
//! Every item is a card, and any item may be the parent of others (ADR 053). A page card is
//! an item whose first line is one wiki link, a plain card one whose first line is anything
//! else, and a callout an item whose body is one NOTE alert (ADR 097). An item with items under it is a
//! parent: the screen draws a blob around them, with the text of the parent along it.
//!
//! The `atlas_bounds` of an item are counted from the item it is right under, and those of an
//! item of the top from the center of the canvas. [`entries`] walks the parents, so a reader
//! takes the place of an item on the canvas from [`Entry::place`] and does no walk of its own.
//! An item without `atlas_bounds` is not drawn, and neither is any item under it.

use crate::{bounds_of, callout, card_label, link_target, AtlasItem, Bounds};

/// What an item of a plain atlas page is, by its body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An item whose first line is one wiki link and nothing else, whatever follows on the
    /// later lines. [`card_link`] names its page.
    Card,
    /// An item whose first line is not one wiki link: its text is the card.
    Plain,
    /// An item whose body is one NOTE alert, at any level. [`callout::text`] is its text.
    Callout,
}

/// An item of the atlas with what it is, whether items are under it, and the items it is
/// under.
#[derive(Debug)]
pub struct Entry<'a, T> {
    pub item: &'a T,
    pub kind: Kind,
    /// True when items are under it: it is drawn as a blob around them
    pub is_parent: bool,
    /// The items it is under, the outermost first
    pub parents: Vec<&'a T>,
    /// Where it lies on the canvas, with its own size: its `atlas_bounds` moved by those of
    /// every item it is under. None when it or an item it is under has no `atlas_bounds`: it
    /// is not drawn then.
    pub place: Option<Bounds>,
    /// The point of the canvas its `atlas_bounds` are counted from: where the item it is
    /// right under lies, or the center of the canvas at the top. None when an item it is
    /// under is not drawn.
    pub frame: Option<(f64, f64)>,
}

impl<'a, T> Entry<'a, T> {
    /// The item it is right under; none at the top
    pub fn group(&self) -> Option<&'a T> {
        self.parents.last().copied()
    }
}

/// The items of a plain atlas page that the screen can show, in their order. An item with
/// nothing written and nothing under it is left out: there is nothing to draw. So is a
/// callout with nothing written inside it.
pub fn entries<'a, T: AtlasItem + 'a>(items: impl IntoIterator<Item = &'a T>) -> Vec<Entry<'a, T>> {
    // The items the next one may be under, each with where it lies on the canvas
    let mut open: Vec<(&'a T, Option<Bounds>)> = Vec::new();
    let mut entries = Vec::new();
    let mut items = items.into_iter().peekable();
    while let Some(item) = items.next() {
        let is_parent = items.peek().is_some_and(|next| next.level() > item.level());
        while open
            .last()
            .is_some_and(|(above, _)| above.level() >= item.level())
        {
            open.pop();
        }
        let parents = open.iter().map(|(parent, _)| *parent).collect();
        let frame = match open.last() {
            Some((_, place)) => place.map(|place| (place.x, place.y)),
            None => Some((0.0, 0.0)),
        };
        let place = frame.and_then(|(x, y)| Some(bounds_of(item)?.moved_by(x, y)));
        let callout = callout::text(item.body());
        let written = callout.as_deref().unwrap_or(item.body());
        if is_parent {
            open.push((item, place));
        } else if written.trim().is_empty() {
            continue;
        }
        let kind = if callout.is_some() {
            Kind::Callout
        } else if card_link(item.body()).is_some() {
            Kind::Card
        } else {
            Kind::Plain
        };
        entries.push(Entry {
            item,
            kind,
            is_parent,
            parents,
            place,
            frame,
        });
    }
    entries
}

/// The link of a card: the wiki link that is the first line of its body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardLink<'a> {
    /// The path of the page the link names. The page of the card is found by it.
    pub target: &'a str,
    /// The label of `[[path|label]]`; none without one
    pub label: Option<&'a str>,
}

impl CardLink<'_> {
    /// What the card shows: the label, or else the name of the page the link names.
    pub fn shown(&self) -> String {
        self.label
            .map_or_else(|| card_label(self.target), str::to_string)
    }
}

/// The first line of a body, and the rest from its line break on.
fn first_line(body: &str) -> (&str, &str) {
    body.split_at(body.find('\n').unwrap_or(body.len()))
}

/// The link of a card, when the first line of the body is one wiki link with a path and
/// nothing else.
pub fn card_link(body: &str) -> Option<CardLink<'_>> {
    let inner = link_target(first_line(body).0)?;
    let (target, label) = match inner.split_once('|') {
        Some((target, label)) => (target.trim(), Some(label.trim())),
        None => (inner, None),
    };
    (!target.is_empty()).then_some(CardLink {
        target,
        label: label.filter(|label| !label.is_empty()),
    })
}

/// The title of a group item; none while its body is empty. A group whose body is the link
/// of a card is titled as that card is named, as its brackets are no title. A group that is
/// a callout is titled with the text of the callout, as its fence is no title.
pub fn group_title<T: AtlasItem>(group: &T) -> Option<String> {
    let callout = callout::text(group.body());
    let text = callout.as_deref().unwrap_or(group.body()).trim();
    match card_link(text) {
        Some(link) => Some(link.shown()),
        None => (!text.is_empty()).then(|| text.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::item;
    use crate::{BOUNDS_KEY, SIDE_KEY};

    fn read(items: &[crate::tests::Item]) -> Vec<(&str, Kind, Option<&str>)> {
        entries(items)
            .iter()
            .map(|e| (e.item.body(), e.kind, e.group().map(|g| g.body())))
            .collect()
    }

    // 本文が1つのwiki linkだけの項目は、カードである。
    #[test]
    fn an_item_whose_body_is_one_wiki_link_is_a_card() {
        let items = [
            item(1, "[[d/a]]", &[(BOUNDS_KEY, "0,0,0,40")]),
            item(1, " [[x/b]] ", &[]),
        ];

        assert_eq!(
            read(&items),
            [
                ("[[d/a]]", Kind::Card, None),
                (" [[x/b]] ", Kind::Card, None)
            ]
        );
    }

    // 子を持つ項目は親であり、その下のカードが属する。本文が空の親も読まれる。
    #[test]
    fn an_item_with_items_under_it_is_a_parent_of_them() {
        let items = [
            item(1, "Tools", &[(SIDE_KEY, "left")]),
            item(2, "[[d/a]]", &[]),
            item(2, "[[x/b]]", &[]),
            item(1, "", &[]),
            item(2, "[[d/c]]", &[]),
        ];

        assert_eq!(
            read(&items),
            [
                ("Tools", Kind::Plain, None),
                ("[[d/a]]", Kind::Card, Some("Tools")),
                ("[[x/b]]", Kind::Card, Some("Tools")),
                ("", Kind::Plain, None),
                ("[[d/c]]", Kind::Card, Some("")),
            ]
        );
    }

    // レベル1のカードは、どのグループにも属さない。前のグループはそこで終わる。
    #[test]
    fn a_card_of_level_1_is_in_no_group() {
        let items = [
            item(1, "G", &[]),
            item(2, "[[d/a]]", &[]),
            item(1, "[[d/b]]", &[]),
        ];

        assert_eq!(read(&items)[2], ("[[d/b]]", Kind::Card, None));
    }

    // 本文がNOTEのアラート1つの項目は、どのレベルでもコールアウトである。コールアウトも親になれる。`atlas_type`は見ない：値がcalloutでも、本文がアラートでなければノーマルカードである。
    #[test]
    fn an_item_whose_body_is_one_note_alert_is_a_callout_at_any_level() {
        let (hi, parent, deep) = (
            callout::body("Hi"),
            "> [!NOTE]\n> Parent",
            callout::body("Deep"),
        );
        let items = [
            item(1, &hi, &[]),
            item(1, parent, &[]),
            item(2, &deep, &[]),
            item(1, "Typed", &[("atlas_type", "callout")]),
        ];

        assert_eq!(
            read(&items),
            [
                (hi.as_str(), Kind::Callout, None),
                (parent, Kind::Callout, None),
                (deep.as_str(), Kind::Callout, Some(parent)),
                ("Typed", Kind::Plain, None),
            ]
        );
    }

    // 何も書かれていない、子のない項目は、読み飛ばされる。中の文が空のコールアウトも同じである。子を持つ空のコールアウトは、親として読まれる。
    #[test]
    fn an_item_with_nothing_written_is_left_out() {
        let empty = callout::body(" ");
        let items = [
            item(1, " ", &[]),
            item(1, " \n ", &[]),
            item(1, &empty, &[]),
            item(1, "> [!NOTE]", &[]),
            item(1, &empty, &[]),
            item(2, "[[d/a]]", &[]),
        ];

        assert_eq!(
            read(&items),
            [
                (empty.as_str(), Kind::Callout, None),
                ("[[d/a]]", Kind::Card, Some(empty.as_str()))
            ]
        );
    }

    // 最初の1行が1つのwiki linkだけでない項目は、ノーマルカードである。文中にリンクがあっても同じである。
    #[test]
    fn an_item_whose_first_line_is_not_one_wiki_link_is_a_plain_card() {
        let items = [
            item(1, "plain text", &[]),
            item(1, "[[d/a]] and more", &[]),
            item(1, "text\n[[d/a]]", &[]),
        ];

        assert_eq!(
            read(&items),
            [
                ("plain text", Kind::Plain, None),
                ("[[d/a]] and more", Kind::Plain, None),
                ("text\n[[d/a]]", Kind::Plain, None),
            ]
        );
    }

    // どの項目も、どのレベルでも親になれる。項目は、その上の親をすべて、外から順に持つ。
    #[test]
    fn any_item_can_be_a_parent_and_an_item_has_all_its_parents() {
        let items = [
            item(1, "[[d/top]]", &[]),
            item(2, "inner", &[]),
            item(3, "[[d/a]]", &[]),
            item(2, "[[d/b]]", &[]),
            item(1, "[[d/c]]", &[]),
        ];

        let read: Vec<(&str, bool, Vec<&str>)> = entries(&items)
            .iter()
            .map(|e| {
                let parents = e.parents.iter().map(|p| p.body()).collect();
                (e.item.body(), e.is_parent, parents)
            })
            .collect();

        assert_eq!(
            read,
            [
                ("[[d/top]]", true, vec![]),
                ("inner", true, vec!["[[d/top]]"]),
                ("[[d/a]]", false, vec!["[[d/top]]", "inner"]),
                ("[[d/b]]", false, vec!["[[d/top]]"]),
                ("[[d/c]]", false, vec![]),
            ]
        );
    }

    // `atlas_type`を持つ項目は、持たない項目と同じに読まれる。移行の前のgroupも同じである。
    #[test]
    fn an_item_with_an_atlas_type_is_read_as_one_without_it() {
        let items = [
            item(1, "G", &[("atlas_type", "group")]),
            item(2, "[[d/a]]", &[("atlas_type", "other")]),
        ];

        assert_eq!(
            read(&items),
            [("G", Kind::Plain, None), ("[[d/a]]", Kind::Card, Some("G"))]
        );
    }

    // コールアウトの下のカードは、そのコールアウトに属する。
    #[test]
    fn a_card_under_a_callout_belongs_to_it() {
        let hi = callout::body("Hi");
        let items = [
            item(1, "G", &[]),
            item(2, "[[d/a]]", &[]),
            item(1, &hi, &[]),
            item(2, "[[d/b]]", &[]),
        ];

        assert_eq!(read(&items)[3], ("[[d/b]]", Kind::Card, Some(hi.as_str())));
    }

    // グループのタイトルは本文である。本文がwiki linkだけなら、そのカードのラベルである。空ならタイトルはない。
    #[test]
    fn the_title_of_a_group_is_its_body_or_the_label_of_its_link() {
        let title = |body: &str| group_title(&item(1, body, &[]));

        assert_eq!(title(" Tools ").as_deref(), Some("Tools"));
        assert_eq!(title("[[d/e/page]]").as_deref(), Some("page"));
        assert_eq!(title("[[d/e/page|Shown]]").as_deref(), Some("Shown"));
        assert_eq!(title(" "), None);
    }

    // コールアウトが親のグループのタイトルは、中の文である。題の付いたアラートなら、`[題] 中の文`である。中の文が空なら、タイトルはない。
    #[test]
    fn the_title_of_a_group_that_is_a_callout_is_the_text_of_the_callout() {
        let title = |body: &str| group_title(&item(1, body, &[]));

        assert_eq!(
            title(">>> [!NOTE]\none\ntwo\n>>>").as_deref(),
            Some("one\ntwo")
        );
        assert_eq!(
            title("> [!NOTE] Title\n> one").as_deref(),
            Some("[Title] one")
        );
        assert_eq!(title(">>> [!NOTE]\n>>>"), None);
    }

    // 最初の1行が1つのwiki linkだけの項目は、2行目より後に何があってもカードである。
    #[test]
    fn an_item_whose_first_line_is_one_wiki_link_is_a_card_whatever_follows() {
        let items = [
            item(1, "[[d/a]]\nmore text\n[[d/b]]", &[]),
            item(1, "text\n[[d/a]]", &[]),
        ];

        assert_eq!(
            read(&items)[0],
            ("[[d/a]]\nmore text\n[[d/b]]", Kind::Card, None)
        );
        assert_eq!(read(&items)[1].1, Kind::Plain);
    }

    // カードのリンクは、最初の1行のパスとラベルである。ラベルがなければ、リンク先の名前を出す。
    #[test]
    fn the_link_of_a_card_is_the_path_and_the_label_of_its_first_line() {
        let link = |body: &'static str| card_link(body).map(|l| (l.target, l.label, l.shown()));

        assert_eq!(
            link(" [[ d/e/page ]] \nmore"),
            Some(("d/e/page", None, "page".to_string()))
        );
        assert_eq!(
            link("[[d/e/page| My page ]]"),
            Some(("d/e/page", Some("My page"), "My page".to_string()))
        );
        // An empty label is no label
        assert_eq!(
            link("[[d/e/index| ]]"),
            Some(("d/e/index", None, "e/".to_string()))
        );
    }

    // リンクでない1行目、パスのないリンク、2つのリンクは、カードのリンクではない。
    #[test]
    fn a_first_line_that_is_not_one_link_with_a_path_is_no_card_link() {
        for body in [
            "d/p",
            "[[]]",
            "[[|label]]",
            "[[a]] and [[b]]",
            "see [[a]]",
            "",
        ] {
            assert_eq!(card_link(body), None, "{body}");
        }
    }

    fn places(items: &[crate::tests::Item]) -> Vec<(&str, Option<(f64, f64)>)> {
        entries(items)
            .iter()
            .map(|e| (e.item.body(), e.place.map(|b| (b.x, b.y))))
            .collect()
    }

    // 子の`atlas_bounds`は、すぐ上の親からの相対の座標である。項目の全体での位置は、親をたどって足したものである。入れ子でも同じである。
    #[test]
    fn the_place_of_an_item_is_counted_from_the_parents_above_it() {
        let items = [
            item(1, "outer", &[(BOUNDS_KEY, "100,200,0,40")]),
            item(2, "inner", &[(BOUNDS_KEY, "10,20,0,40")]),
            item(3, "[[d/a]]", &[(BOUNDS_KEY, "1,2,0,60")]),
            item(2, "[[d/b]]", &[(BOUNDS_KEY, "-5,-6,0,40")]),
            item(1, "[[d/c]]", &[(BOUNDS_KEY, "7,8,0,40")]),
        ];

        assert_eq!(
            places(&items),
            [
                ("outer", Some((100.0, 200.0))),
                ("inner", Some((110.0, 220.0))),
                ("[[d/a]]", Some((111.0, 222.0))),
                ("[[d/b]]", Some((95.0, 194.0))),
                ("[[d/c]]", Some((7.0, 8.0))),
            ]
        );
        // The size is the item's own
        assert_eq!(entries(&items)[2].place.map(|b| b.height), Some(60.0));
    }

    // `atlas_bounds`のない親は描かれず、その下の項目も、自分の`atlas_bounds`の有無によらず、位置を持たない。読めない値も、ないものとして扱う。
    #[test]
    fn nothing_under_a_parent_without_bounds_has_a_place() {
        let items = [
            item(1, "outer", &[]),
            item(2, "inner", &[(BOUNDS_KEY, "10,20,0,40")]),
            item(3, "[[d/a]]", &[(BOUNDS_KEY, "1,2,0,40")]),
            item(1, "broken", &[(BOUNDS_KEY, "1,2")]),
            item(2, "[[d/b]]", &[(BOUNDS_KEY, "3,4,0,40")]),
            item(1, "placed", &[(BOUNDS_KEY, "5,6,0,40")]),
            item(2, "[[d/c]]", &[]),
        ];

        assert_eq!(
            places(&items),
            [
                ("outer", None),
                ("inner", None),
                ("[[d/a]]", None),
                ("broken", None),
                ("[[d/b]]", None),
                ("placed", Some((5.0, 6.0))),
                ("[[d/c]]", None),
            ]
        );
        let frames: Vec<Option<(f64, f64)>> = entries(&items).iter().map(|e| e.frame).collect();
        assert_eq!(
            frames,
            [
                Some((0.0, 0.0)),
                None,
                None,
                Some((0.0, 0.0)),
                None,
                Some((0.0, 0.0)),
                Some((5.0, 6.0)),
            ]
        );
    }
}
