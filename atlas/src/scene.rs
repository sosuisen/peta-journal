//! The scene of an atlas as `atlas.js` reads it: the cards, with the link cards among them, and
//! the callouts. Each card carries its marks as SVG, so `atlas.js` draws no shape of its own
//! from a name.
//!
//! The places of the scene are the `atlas_bounds` as they are stored (ADR 053): a card, a
//! callout and a group are each counted from the group they are right under. `atlas.js` nests
//! a container for each group, so it needs no place on the whole canvas.

use serde::Serialize;

use crate::marks::{
    callout_face_svg, colored_blob_svg, group_color, hidden_blob_svg, link_blob_svg,
    missing_blob_svg, tag_blob_svg, tag_icon_svg,
};
use crate::{card_label, Bounds, CardColor};

/// The size of the icon of a card, in pixels of the canvas.
pub const ICON_SIZE: i32 = 48;
/// The size the icon is drawn at before it is scaled down to the card. The hatching of
/// picturesque-marks has a fixed size made for an icon of about 100px; drawn small, a shape
/// would hold only a few of its dots or lines.
pub const ICON_DRAW_SIZE: i32 = 100;
/// The size the character of a callout is drawn at, as the icons are
pub const CALLOUT_DRAW_SIZE: i32 = 100;

/// A group a card is in: the id of its item, its title, if it has one, how the title is
/// drawn, what its links open, and where its item lies.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupRef {
    pub id: String,
    /// The text of the title and the side of the outline it lies along
    pub title: Option<(String, String)>,
    pub look: GroupLook,
    /// What a click on the title opens: only when the first block of the body is one link and
    /// nothing else (#1306)
    pub opens: Option<Opens>,
    /// The links of the whole body, which the menu of the group opens
    pub links: Vec<CardLink>,
    /// Where the item of the group lies, counted from the group it is right under: the `x`
    /// and `y` of its `atlas_bounds`
    pub x: f64,
    pub y: f64,
}

/// How the title of a group is drawn along its outline.
#[derive(Debug, Clone, PartialEq)]
pub enum GroupLook {
    /// The text of the title, character by character along the outline
    Text,
    /// The label of a page card, with the icon of the tags before it
    Page { icon_tags: Vec<String> },
    /// The character of a callout beside the outline, with the title in its bubble
    Callout,
}

/// A group of a card as `atlas.js` reads it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    /// The id of the item of the group
    pub id: String,
    pub color: String,
    pub title: Option<String>,
    pub title_side: Option<String>,
    /// What a click on the title opens; none for a title that opens nothing
    pub opens: Option<Opens>,
    /// The links of the body of the item, which the menu of the group opens
    pub links: Vec<CardLink>,
    /// The icon of the page before the title, as SVG
    pub icon: Option<String>,
    /// The character of a callout that stands in place of the title, as SVG of `draw_size`
    pub character: Option<String>,
    pub draw_size: i32,
    /// Where the group lies, counted from the group it is right under. What is in the group
    /// is counted from here.
    pub x: f64,
    pub y: f64,
}

impl Group {
    fn of(group: &GroupRef) -> Group {
        let title = group.title.as_ref();
        let icon = match &group.look {
            GroupLook::Page { icon_tags } => {
                (!icon_tags.is_empty()).then(|| tag_icon_svg(icon_tags, ICON_DRAW_SIZE))
            }
            GroupLook::Text | GroupLook::Callout => None,
        };
        Group {
            id: group.id.clone(),
            color: group_color(&group.id),
            title: title.map(|(text, _)| text.clone()),
            title_side: title.map(|(_, side)| side.clone()),
            opens: group.opens.clone(),
            links: group.links.clone(),
            icon,
            character: (group.look == GroupLook::Callout)
                .then(|| title.map(|(text, _)| callout_face_svg(text, CALLOUT_DRAW_SIZE)))
                .flatten(),
            draw_size: CALLOUT_DRAW_SIZE,
            x: group.x,
            y: group.y,
        }
    }
}

/// A page as its card shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Page<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub is_dir: bool,
    /// The tags the icon of the card is drawn from; none for no icon
    pub icon_tags: &'a [String],
    pub published: bool,
}

/// A card as `atlas.js` reads it. `x` and `y` are its center, counted from the group it is
/// right under; `width` and `height` are its size as scaled, and a width of 0 leaves it to the
/// label. A card that is not `sized` grows taller when its text needs it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    /// The id of the page of a page card, or of the item of a link card
    pub id: String,
    pub label: String,
    /// What the card shows of the body of its item
    #[serde(flatten)]
    pub body: Body,
    pub is_dir: bool,
    /// True for a card named by its item and not by a page: a link card or a plain card
    pub is_link: bool,
    /// True for a plain card, whose first line is no link
    pub is_plain: bool,
    pub tone: Tone,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub scale: f64,
    /// True for a card whose size was set apart from its scale: it is drawn at its stored
    /// width and height, and a body taller than that is cut off
    pub sized: bool,
    /// The id of the group the card is right under, the last of `groups`
    pub group: Option<String>,
    /// The groups the card is in, the outermost first
    pub groups: Vec<Group>,
    pub icon: Option<String>,
    pub blob: String,
    pub icon_size: i32,
    pub icon_draw_size: i32,
    /// The label is hidden: the card shows its place and its blob only
    pub masked: bool,
}

/// What a card links to, which gives the color of its blob and its label.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    /// A page of the folder of the atlas
    Page,
    /// A page of another folder
    Link,
    /// A page of the folder that is not there
    Missing,
    /// No page: a plain card
    Plain,
}

/// The body of the item of a card as the card shows it: the HTML of the whole body, drawn as
/// the body of a page is, its links, and whether it is one link and nothing else. Only then
/// does a click on the text of the card open that link (#1306).
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Body {
    pub html: String,
    /// Each link of the body, in its order, which the menu of the card opens
    pub links: Vec<CardLink>,
    pub link_only: bool,
}

/// A link of the body of a card or a group: the letters it shows and what it opens.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CardLink {
    pub text: String,
    #[serde(flatten)]
    pub opens: Opens,
}

/// What a link of a card or a group opens: a page by the path that a click on a page card
/// opens (`{ path }`), or a link as a page follows it (`{ link }`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Opens {
    Path(String),
    Link(RunLink),
}

/// Where a link of a card leads: `kind` is `Page`, `Web` or `File`, as the core names the links
/// of a page, and `url` is its address.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunLink {
    pub kind: String,
    pub url: String,
}

impl Card {
    /// The card of a page. The icon is drawn from the icon tags of the page, and the blob from
    /// the first of them, or from the label when there are none, so every card has a blob. The
    /// blob of a published page has a line around it.
    pub fn page(body: Body, page: &Page, bounds: Bounds, groups: &[GroupRef]) -> Card {
        let blob_name = page
            .icon_tags
            .first()
            .map(String::as_str)
            .unwrap_or(page.label);
        Card {
            icon: (!page.icon_tags.is_empty())
                .then(|| tag_icon_svg(page.icon_tags, ICON_DRAW_SIZE)),
            blob: tag_blob_svg(blob_name, ICON_DRAW_SIZE, page.published),
            ..Card::new(
                page.id,
                page.label,
                body,
                bounds,
                groups,
                page.is_dir,
                false,
            )
        }
    }

    /// A link card: named by the last part of the path it links to, its blob drawn from that
    /// path in the color of `tone`.
    pub fn link(
        item_id: &str,
        target: &str,
        tone: Tone,
        body: Body,
        bounds: Bounds,
        groups: &[GroupRef],
    ) -> Card {
        let blob = match tone {
            Tone::Page => tag_blob_svg(target, ICON_DRAW_SIZE, false),
            Tone::Missing => missing_blob_svg(target, ICON_DRAW_SIZE),
            Tone::Link | Tone::Plain => link_blob_svg(target, ICON_DRAW_SIZE),
        };
        Card {
            blob,
            tone,
            ..Card::new(
                item_id,
                &card_label(target),
                body,
                bounds,
                groups,
                false,
                true,
            )
        }
    }

    /// A plain card, whose first line is no link, that has no color of its own: white, and
    /// else as [`Card::plain_in`] makes it.
    pub fn plain(
        item_id: &str,
        label: &str,
        body: Body,
        bounds: Bounds,
        groups: &[GroupRef],
    ) -> Card {
        Card::plain_in(item_id, label, body, bounds, groups, CardColor::WHITE)
    }

    /// A plain card in the color picked for it: its label is the text of its first line, and
    /// its blob is drawn from the label in that color.
    pub fn plain_in(
        item_id: &str,
        label: &str,
        body: Body,
        bounds: Bounds,
        groups: &[GroupRef],
        color: CardColor,
    ) -> Card {
        Card {
            is_plain: true,
            tone: Tone::Plain,
            blob: colored_blob_svg(label, ICON_DRAW_SIZE, color),
            ..Card::new(item_id, label, body, bounds, groups, false, true)
        }
    }

    /// The card with its label hidden, as a site shows a page it does not publish. The label,
    /// the body with its links and the icon go, so none of them reaches the scene. The card keeps its
    /// place, its group and the shape of its blob, which turns white. `label_width` is the width
    /// of the card at scale 1 that the label gave it, as [`crate::measure`] measures it, so the
    /// card keeps its size.
    ///
    /// Used by the site repository `sosuisen_net` (its tool `fm2html`). Nothing in this
    /// repository calls it but the tests.
    pub fn hide_label(self, label_width: f64) -> Card {
        Card {
            label: String::new(),
            body: Body::default(),
            icon: None,
            width: if self.sized {
                self.width
            } else {
                label_width * self.scale
            },
            blob: hidden_blob_svg(&self.blob),
            masked: true,
            ..self
        }
    }

    fn new(
        id: &str,
        label: &str,
        body: Body,
        bounds: Bounds,
        groups: &[GroupRef],
        is_dir: bool,
        is_link: bool,
    ) -> Card {
        Card {
            id: id.to_string(),
            label: label.to_string(),
            body,
            is_dir,
            is_link,
            is_plain: false,
            tone: Tone::Page,
            x: bounds.x,
            y: bounds.y,
            width: bounds.width,
            height: bounds.height,
            scale: bounds.scale(),
            sized: bounds.scale.is_some(),
            group: groups.last().map(|g| g.id.clone()),
            groups: groups.iter().map(Group::of).collect(),
            icon: None,
            blob: String::new(),
            icon_size: ICON_SIZE,
            icon_draw_size: ICON_DRAW_SIZE,
            masked: false,
        }
    }
}

/// A callout as `atlas.js` reads it: a character at a point, with a speech bubble on one side.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Callout {
    /// The id of the item of the callout
    pub key: String,
    /// The center of the character, counted from the group the callout is right under
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    /// The side of the character the bubble is on
    pub side: String,
    pub text: String,
    pub character: String,
    pub draw_size: i32,
    /// The groups the callout is in, the outermost first
    pub groups: Vec<Group>,
}

impl Callout {
    pub fn new(key: &str, x: f64, y: f64, scale: f64, side: &str, text: &str) -> Callout {
        Callout {
            key: key.to_string(),
            x,
            y,
            scale,
            side: side.to_string(),
            text: text.to_string(),
            character: callout_face_svg(text, CALLOUT_DRAW_SIZE),
            draw_size: CALLOUT_DRAW_SIZE,
            groups: Vec::new(),
        }
    }

    /// The callout under the groups, the outermost first.
    pub fn under(self, groups: &[GroupRef]) -> Callout {
        Callout {
            groups: groups.iter().map(Group::of).collect(),
            ..self
        }
    }
}

/// The cards as the JSON that `setCards` of `atlas.js` takes.
pub fn cards_json(cards: &[Card]) -> String {
    serde_json::to_string(cards).expect("a card has only strings, numbers and booleans")
}

/// The callouts as the JSON that `setCallouts` of `atlas.js` takes.
pub fn callouts_json(callouts: &[Callout]) -> String {
    serde_json::to_string(callouts).expect("a callout has only strings, numbers and booleans")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marks::plain_blob_svg;

    fn bounds(x: f64, y: f64, width: f64, height: f64) -> Bounds {
        Bounds {
            x,
            y,
            width,
            height,
            scale: None,
        }
    }

    fn page<'a>(id: &'a str, label: &'a str, tags: &'a [String], published: bool) -> Page<'a> {
        Page {
            id,
            label,
            is_dir: false,
            icon_tags: tags,
            published,
        }
    }

    fn group() -> GroupRef {
        GroupRef {
            id: "G1".to_string(),
            title: Some(("Tools".to_string(), "left".to_string())),
            look: GroupLook::Text,
            opens: None,
            links: Vec::new(),
            x: 0.0,
            y: 0.0,
        }
    }

    fn page_link(text: &str, path: &str) -> CardLink {
        CardLink {
            text: text.to_string(),
            opens: Opens::Path(path.to_string()),
        }
    }

    fn web_link(text: &str, url: &str) -> CardLink {
        CardLink {
            text: text.to_string(),
            opens: Opens::Link(RunLink {
                kind: "Web".to_string(),
                url: url.to_string(),
            }),
        }
    }

    fn body_of(links: Vec<CardLink>, link_only: bool) -> Body {
        Body {
            html: "<p>shown</p>\n".to_string(),
            links,
            link_only,
        }
    }

    // ページのカードは、場所・倍率・グループ・アイコンをatlas.jsの名前で持つ
    #[test]
    fn a_page_card_has_its_place_group_and_icon() {
        let tags = vec!["JavaFX".to_string()];
        let card = Card::page(
            body_of(vec![page_link("One", "d/One")], true),
            &page("P1", "One", &tags, false),
            bounds(10.0, -20.0, 0.0, 60.0),
            &[group()],
        );
        let json: serde_json::Value = serde_json::from_str(&cards_json(&[card])).unwrap();
        let card = &json[0];
        assert_eq!(card["id"], "P1");
        assert_eq!(card["html"], "<p>shown</p>\n");
        assert_eq!(card["links"][0]["text"], "One");
        assert_eq!(card["links"][0]["path"], "d/One");
        assert_eq!(card["linkOnly"], true);
        assert_eq!(card["isLink"], false);
        assert_eq!(card["x"], 10.0);
        assert_eq!(card["scale"], 1.5);
        assert_eq!(card["group"], "G1");
        assert_eq!(card["icon"], tag_icon_svg(&tags, ICON_DRAW_SIZE));
        assert_eq!(card["blob"], tag_blob_svg("JavaFX", ICON_DRAW_SIZE, false));
        assert_eq!(card["iconSize"], ICON_SIZE);
        assert_eq!(card["masked"], false);
    }

    // 大きさを変えたカード（5つの数のbounds）は、sizedが真で、保存した幅と高さと倍率を持つ。4つの数のカードのsizedは偽である。
    #[test]
    fn a_resized_card_is_sized_with_its_stored_size_and_scale() {
        let card =
            |bounds| Card::page(Body::default(), &page("P1", "One", &[], false), bounds, &[]);
        let resized = card(Bounds {
            scale: Some(1.5),
            ..bounds(1.0, 2.0, 200.0, 80.0)
        });
        let kept = card(bounds(1.0, 2.0, 0.0, 60.0));

        let json: serde_json::Value = serde_json::from_str(&cards_json(&[resized, kept])).unwrap();
        let shown = |card: &serde_json::Value| {
            (
                card["sized"].clone(),
                card["width"].clone(),
                card["height"].clone(),
                card["scale"].clone(),
            )
        };
        assert_eq!(
            [shown(&json[0]), shown(&json[1])],
            [
                (true.into(), 200.0.into(), 80.0.into(), 1.5.into()),
                (false.into(), 0.0.into(), 60.0.into(), 1.5.into())
            ]
        );
    }

    // カードは、その上のグループをすべて、外から順に、色とタイトルとともに持つ。いちばん内のグループが、カードのグループである。
    #[test]
    fn a_card_carries_every_group_it_is_under_from_the_outermost() {
        let inner = GroupRef {
            id: "G2".to_string(),
            title: None,
            look: GroupLook::Text,
            opens: None,
            links: Vec::new(),
            x: 0.0,
            y: 0.0,
        };
        let card = Card::page(
            Body::default(),
            &page("P1", "One", &[], false),
            bounds(0.0, 0.0, 0.0, 40.0),
            &[group(), inner],
        );

        let json: serde_json::Value = serde_json::from_str(&cards_json(&[card])).unwrap();
        let groups = &json[0]["groups"];
        assert_eq!(json[0]["group"], "G2");
        assert_eq!(
            (
                &groups[0]["id"],
                &groups[0]["title"],
                &groups[0]["titleSide"]
            ),
            (
                &serde_json::Value::from("G1"),
                &serde_json::Value::from("Tools"),
                &serde_json::Value::from("left")
            )
        );
        assert_eq!(groups[0]["color"], group_color("G1"));
        assert_eq!(
            (&groups[1]["id"], &groups[1]["title"]),
            (&serde_json::Value::from("G2"), &serde_json::Value::Null)
        );
    }

    // ページカードのグループは、タイトルで開くリンクと、本文のリンクと、アイコンを持つ。コールアウトのグループは、タイトルの文字から描いたキャラクターを持つ。
    #[test]
    fn a_group_of_a_page_has_its_links_and_icon_and_one_of_a_callout_its_character() {
        let tags = vec!["sun".to_string()];
        let links = vec![
            page_link("One", "d/One"),
            web_link("site", "https://example.com/"),
        ];
        let of_page = GroupRef {
            id: "G1".to_string(),
            title: Some(("One".to_string(), "top".to_string())),
            look: GroupLook::Page {
                icon_tags: tags.clone(),
            },
            opens: Some(Opens::Path("d/One".to_string())),
            links: links.clone(),
            x: 0.0,
            y: 0.0,
        };
        let of_callout = GroupRef {
            id: "G2".to_string(),
            title: Some(("Hi".to_string(), "right".to_string())),
            look: GroupLook::Callout,
            opens: None,
            links: Vec::new(),
            x: 0.0,
            y: 0.0,
        };
        let card = Card::page(
            Body::default(),
            &page("P1", "Two", &[], false),
            bounds(0.0, 0.0, 0.0, 40.0),
            &[of_page, of_callout],
        );

        let [page_group, callout_group] = &card.groups[..] else {
            panic!("two groups: {:?}", card.groups);
        };
        assert_eq!(
            (
                &page_group.opens,
                &page_group.links,
                &page_group.icon,
                &page_group.character
            ),
            (
                &Some(Opens::Path("d/One".to_string())),
                &links,
                &Some(tag_icon_svg(&tags, ICON_DRAW_SIZE)),
                &None
            )
        );
        let json: serde_json::Value =
            serde_json::from_str(&cards_json(std::slice::from_ref(&card))).unwrap();
        assert_eq!(json[0]["groups"][0]["opens"]["path"], "d/One");
        assert_eq!(
            json[0]["groups"][0]["links"][1]["link"]["url"],
            "https://example.com/"
        );
        assert_eq!(
            (
                &callout_group.opens,
                &callout_group.icon,
                &callout_group.character
            ),
            (
                &None,
                &None,
                &Some(callout_face_svg("Hi", CALLOUT_DRAW_SIZE))
            )
        );
    }

    // ノーマルカードは、ラベルから描いたblobを持ち、本文のHTMLとリンクを持つ。
    #[test]
    fn a_plain_card_has_its_own_blob_and_the_html_and_links_of_its_body() {
        let body = body_of(vec![web_link("site", "https://example.com/")], false);
        let card = Card::plain(
            "I1",
            "see site",
            body.clone(),
            bounds(0.0, 0.0, 0.0, 40.0),
            &[],
        );

        assert_eq!(
            (card.is_plain, card.is_link, card.tone, &card.body),
            (true, true, Tone::Plain, &body)
        );
        assert_eq!(card.blob, plain_blob_svg("see site", ICON_DRAW_SIZE));
    }

    // 色を選んだノーマルカードは、その色のblobを持ち、ほかは色を選ばないノーマルカードと同じである。
    #[test]
    fn a_plain_card_in_a_color_has_the_blob_of_that_color_and_is_else_as_one_without() {
        let body = body_of(vec![web_link("site", "https://example.com/")], false);
        let place = bounds(0.0, 0.0, 0.0, 40.0);
        let green = CardColor::named("#EDFFC4").unwrap();

        let card = Card::plain_in("I1", "see site", body.clone(), place, &[], green);

        assert_eq!(
            card,
            Card {
                blob: colored_blob_svg("see site", ICON_DRAW_SIZE, green),
                ..Card::plain("I1", "see site", body, place, &[])
            }
        );
    }

    // リンクのカードは、リンク先の色のblobを持つ。同じフォルダのページは青、ほかのフォルダはオレンジ、ないページは灰色で何も開かない。
    #[test]
    fn a_link_card_takes_the_color_of_what_it_links_to() {
        let card = |tone| {
            Card::link(
                "I1",
                "d/a",
                tone,
                Body::default(),
                bounds(0.0, 0.0, 0.0, 40.0),
                &[],
            )
        };

        let [page, link, missing] = [Tone::Page, Tone::Link, Tone::Missing].map(card);

        assert_eq!(
            [&page.blob, &link.blob, &missing.blob],
            [
                &tag_blob_svg("d/a", ICON_DRAW_SIZE, false),
                &link_blob_svg("d/a", ICON_DRAW_SIZE),
                &missing_blob_svg("d/a", ICON_DRAW_SIZE),
            ]
        );
        assert_eq!(missing.tone, Tone::Missing);
    }

    // タグのないページのカードは、アイコンがなく、blobをラベルから描く
    #[test]
    fn a_page_without_tags_has_no_icon_and_a_blob_of_its_label() {
        let card = Card::page(
            Body::default(),
            &page("P1", "One", &[], true),
            bounds(0.0, 0.0, 0.0, 40.0),
            &[],
        );
        assert_eq!(card.icon, None);
        assert_eq!(card.blob, tag_blob_svg("One", ICON_DRAW_SIZE, true));
        assert!(card.groups.is_empty());
    }

    // リンクカードは、リンク先のパスの最後をラベルにし、オレンジのblobを持つ
    #[test]
    fn a_link_card_is_named_by_its_target() {
        let card = Card::link(
            "I1",
            "a/b/index",
            Tone::Link,
            Body::default(),
            bounds(0.0, 0.0, 0.0, 40.0),
            &[group()],
        );
        assert_eq!(card.label, "b/");
        assert!(card.is_link);
        assert_eq!(card.blob, link_blob_svg("a/b/index", ICON_DRAW_SIZE));
        assert_eq!(card.group.as_deref(), Some("G1"));
    }

    // ラベルを伏せたカードは、ラベル・本文・リンク・アイコンを持たず、元の幅と形のblobを白で保つ。
    #[test]
    fn a_card_with_a_hidden_label_keeps_its_size_and_a_white_blob_only() {
        let tags = vec!["JavaFX".to_string()];
        let shown = Card::page(
            body_of(vec![page_link("Draft", "d/Draft")], true),
            &page("P1", "Draft", &tags, false),
            bounds(5.0, 6.0, 0.0, 60.0),
            &[group()],
        );
        let hidden = shown.clone().hide_label(100.0);
        assert_eq!(hidden.label, "");
        assert_eq!(hidden.body, Body::default());
        assert_eq!(hidden.icon, None);
        assert!(hidden.masked);
        // The width of the label at scale 1, scaled as the card is
        assert_eq!(hidden.width, 150.0);
        // The same shape, filled white in place of the tag color
        assert_eq!(hidden.blob, shown.blob.replace("#CFE3FF", "#FFFFFF"));
        assert_eq!(
            (hidden.x, hidden.y, hidden.group),
            (shown.x, shown.y, shown.group)
        );
    }

    // 大きさを変えたカードは、ラベルを伏せても、保存した幅を保つ。
    #[test]
    fn a_resized_card_with_a_hidden_label_keeps_its_stored_width() {
        let resized = Card::page(
            Body::default(),
            &page("P1", "Draft", &[], false),
            Bounds {
                scale: Some(1.5),
                ..bounds(0.0, 0.0, 200.0, 80.0)
            },
            &[],
        );

        let hidden = resized.hide_label(100.0);
        assert_eq!((hidden.width, hidden.height), (200.0, 80.0));
    }

    // グループは、自分の項目の位置を、1つ上のグループからの相対の座標で持つ。カードとコールアウトの座標は、すぐ上のグループからの相対である。
    #[test]
    fn a_group_carries_the_place_of_its_item_counted_from_the_group_above_it() {
        let outer = GroupRef {
            x: 100.0,
            y: 200.0,
            ..group()
        };
        let inner = GroupRef {
            id: "G2".to_string(),
            title: None,
            look: GroupLook::Text,
            opens: None,
            links: Vec::new(),
            x: 10.0,
            y: 20.0,
        };
        let groups = [outer, inner];
        let card = Card::page(
            Body::default(),
            &page("P1", "One", &[], false),
            bounds(1.0, 2.0, 0.0, 40.0),
            &groups,
        );
        let callout = Callout::new("C1", 3.0, 4.0, 1.0, "top", "Hi").under(&groups);

        let places = |groups: &[Group]| groups.iter().map(|g| (g.x, g.y)).collect::<Vec<_>>();
        assert_eq!(places(&card.groups), [(100.0, 200.0), (10.0, 20.0)]);
        assert_eq!((card.x, card.y), (1.0, 2.0));
        assert_eq!(places(&callout.groups), [(100.0, 200.0), (10.0, 20.0)]);
        let json: serde_json::Value = serde_json::from_str(&callouts_json(&[callout])).unwrap();
        assert_eq!(json[0]["groups"][1]["id"], "G2");
        assert_eq!(json[0]["groups"][1]["x"], 10.0);
    }

    // コールアウトは、テキストの顔をキャラクターとして持つ
    #[test]
    fn a_callout_has_the_face_of_its_text() {
        let callout = Callout::new("C1", 1.0, 2.0, 1.5, "top", "Hi");
        let json: serde_json::Value = serde_json::from_str(&callouts_json(&[callout])).unwrap();
        assert_eq!(json[0]["key"], "C1");
        assert_eq!(
            json[0]["character"],
            callout_face_svg("Hi", CALLOUT_DRAW_SIZE)
        );
        assert_eq!(json[0]["drawSize"], CALLOUT_DRAW_SIZE);
    }
}
