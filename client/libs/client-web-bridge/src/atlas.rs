//! What the canvas of an atlas in the web shell draws: the cards and the callouts as the JSON
//! that `atlas.js` reads, made by the scene of peta-atlas as the Leptos shell made them.

use client_core::rich_text::{RichLink, RichRun};
use client_core::screens::atlas::{self as core_atlas, AtlasGroup, Callout, CardTone, LinkCard};
use client_core::view::AtlasCard;
use peta_atlas::scene::{self, GroupLook, GroupRef};

/// The groups a card or a callout is in, as the scene takes them, each with the place of its
/// item counted from the group above it.
fn group_refs(groups: &[AtlasGroup]) -> Vec<GroupRef> {
    groups
        .iter()
        .map(|group| GroupRef {
            id: group.id.clone(),
            title: group
                .title
                .as_ref()
                .map(|t| (t.text.clone(), t.side.clone())),
            look: match &group.look {
                core_atlas::GroupLook::Text => GroupLook::Text,
                core_atlas::GroupLook::Page {
                    path, icon_tags, ..
                } => GroupLook::Page {
                    path: path.clone(),
                    icon_tags: icon_tags.clone(),
                },
                core_atlas::GroupLook::Callout => GroupLook::Callout,
            },
            x: group.x,
            y: group.y,
        })
        .collect()
}

/// The placed cards, the link cards among them, as `setCards` of `atlas.js` takes them. The
/// cards and the links are given as the JSON of the border.
pub fn placed_json(cards: &str, links: &str) -> Result<String, String> {
    let cards: Vec<AtlasCard> = crate::border::read(cards)?;
    let links: Vec<LinkCard> = crate::border::read(links)?;
    let mut placed: Vec<scene::Card> = cards
        .iter()
        .filter_map(|c| {
            let page = scene::Page {
                id: &c.page_id,
                label: &c.label,
                path: &c.path,
                is_dir: c.is_dir,
                icon_tags: &c.icon_tags,
                published: c.published,
            };
            let groups = group_refs(&c.groups);
            c.bounds.map(|b| scene::Card::page(&page, b, &groups))
        })
        .collect();
    placed.extend(links.iter().map(|l| {
        let groups = group_refs(&l.groups);
        match &l.target {
            Some(target) => scene::Card {
                label: l.label.clone(),
                ..scene::Card::link(&l.item_id, target, tone(l.tone), l.bounds, &groups)
            },
            None => {
                let runs = l.runs.iter().map(run).collect();
                scene::Card::plain(&l.item_id, &l.label, runs, l.bounds, &groups)
            }
        }
    }));
    Ok(scene::cards_json(&placed))
}

/// What a card links to, as the scene takes it.
fn tone(tone: CardTone) -> scene::Tone {
    match tone {
        CardTone::Page => scene::Tone::Page,
        CardTone::Link => scene::Tone::Link,
        CardTone::Missing => scene::Tone::Missing,
        CardTone::Plain => scene::Tone::Plain,
    }
}

/// A part of the first line of a card as the scene takes it.
fn run(run: &RichRun) -> scene::Run {
    scene::Run {
        text: run.text.clone(),
        link: run.link.as_ref().map(|link| match link {
            RichLink::Page { url } => scene::RunLink {
                kind: "Page".to_string(),
                url: url.clone(),
            },
            RichLink::Web { url } => scene::RunLink {
                kind: "Web".to_string(),
                url: url.clone(),
            },
            RichLink::File { path } => scene::RunLink {
                kind: "File".to_string(),
                url: path.clone(),
            },
        }),
    }
}

/// The callouts, each with its character drawn from its text and the groups it is in, as
/// `setCallouts` of `atlas.js` takes them. The callouts are given as the JSON of the border.
pub fn callouts_json(callouts: &str) -> Result<String, String> {
    let callouts: Vec<Callout> = crate::border::read(callouts)?;
    let all: Vec<scene::Callout> = callouts
        .iter()
        .map(|c| {
            scene::Callout::new(&c.key, c.x, c.y, c.scale, &c.side, &c.text)
                .under(&group_refs(&c.groups))
        })
        .collect();
    Ok(scene::callouts_json(&all))
}

/// The folder above the folder `dir_path`, as the up button of an atlas names it.
pub fn parent_dir_label(dir_path: &str) -> String {
    client_core::screens::atlas::parent_dir_label(dir_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn ids_of(json: &str) -> Vec<(String, bool)> {
        let cards: Vec<Value> = serde_json::from_str(json).unwrap();
        cards
            .iter()
            .map(|c| {
                (
                    c["id"].as_str().unwrap().to_string(),
                    c["isLink"].as_bool().unwrap(),
                )
            })
            .collect()
    }

    // 置いたカードだけを、リンクのカードとともに、グループとその題名と位置をつけて渡す。置いていないカードは渡さない。
    #[test]
    fn the_placed_cards_go_with_the_link_cards_and_their_groups() {
        let cards = r#"[
            {"page_id":"a","label":"A","path":"m/a","is_dir":false,
             "bounds":{"x":10.0,"y":20.0,"width":0.0,"height":0.0},
             "icon_tags":["sun"],
             "groups":[{"id":"g","title":{"side":"top","text":"Plan"},"body":"Plan","look":"Text","x":100.0,"y":200.0}],"published":false,"text":""},
            {"page_id":"b","label":"B","path":"m/b","is_dir":true,"bounds":null,
             "icon_tags":[],"groups":[],"published":false,"text":""}
        ]"#;
        let links = r#"[
            {"item_id":"l","target":"x/Foo","label":"Shown","tone":"Link","runs":[],"text":"[[x/Foo|Shown]]",
             "bounds":{"x":1.0,"y":2.0,"width":0.0,"height":0.0},
             "groups":[]}
        ]"#;

        let json = placed_json(cards, links, "tags/").unwrap();
        let placed: Vec<Value> = serde_json::from_str(&json).unwrap();

        assert_eq!(
            ids_of(&json),
            [("a".to_string(), false), ("l".to_string(), true)]
        );
        assert_eq!(
            (
                &placed[0]["group"],
                &placed[0]["groups"][0]["title"],
                &placed[0]["groups"][0]["titleSide"]
            ),
            (&Value::from("g"), &Value::from("Plan"), &Value::from("top"))
        );
        // The card is counted from its group, which carries its own place
        assert_eq!(
            (&placed[0]["x"], &placed[0]["groups"][0]["x"]),
            (&Value::from(10.0), &Value::from(100.0))
        );
        assert!(placed[0]["icon"].is_string());
        assert_eq!(placed[1]["label"], "Shown");
    }

    fn web(text: &str, url: &str) -> scene::CardLink {
        scene::CardLink {
            text: text.to_string(),
            opens: scene::Opens::Link(scene::RunLink {
                kind: "Web".to_string(),
                url: url.to_string(),
            }),
        }
    }

    fn path(text: &str, path: &str) -> scene::CardLink {
        scene::CardLink {
            text: text.to_string(),
            opens: scene::Opens::Path(path.to_string()),
        }
    }

    fn plain_body(text: &str) -> scene::Body {
        card_body(text, "tags/", None)
    }

    // カードは、本文の全体を、ページの本文と同じHTMLにして持つ。
    #[test]
    fn a_card_holds_its_whole_body_as_the_html_a_page_draws() {
        let text = "**see** [site](https://example.com/)\nmore";

        let body = plain_body(text);

        assert_eq!(
            body.html,
            crate::body::HtmlBody::of(client_core::asts::parse(text), "tags/").0
        );
        assert!(body.html.contains("<strong>see</strong>"), "{}", body.html);
        assert!(body.html.contains("more"), "{}", body.html);
    }

    // 本文のリンクは、順に、見える文字と開く先を持つ。飾りの違う部分を持つリンクも、1つのリンクである。
    #[test]
    fn the_links_of_a_body_come_in_their_order_each_one_link_whatever_its_looks() {
        let body = plain_body("[**bold** plain](https://example.com/) and [[m/b]]\n\n- #topic");

        let [first, second, third] = &body.links[..] else {
            panic!("three links: {:?}", body.links);
        };
        assert_eq!(first, &web("bold plain", "https://example.com/"));
        assert_eq!(
            (second.text.as_str(), &second.opens),
            (
                "m/b",
                &scene::Opens::Link(scene::RunLink {
                    kind: "Page".to_string(),
                    url: "/pages/m/b".to_string(),
                })
            )
        );
        assert_eq!(third.text, "#topic");
    }

    // 本文が1つのリンクだけでできているときに限り、本文はリンクだけである。ほかの文字やブロックがあれば、そうではない。
    #[test]
    fn a_body_is_its_link_only_when_it_is_one_link_and_nothing_else() {
        let only = |text: &str| plain_body(text).link_only;

        assert!(only("[site](https://example.com/)"));
        assert!(only("**[site](https://example.com/)**"));
        assert!(!only("see [site](https://example.com/)"));
        assert!(!only("[site](https://example.com/)\n\nmore"));
        assert!(!only("[a](https://a.example/) [b](https://b.example/)"));
        assert!(!only("- [site](https://example.com/)"));
        assert!(!only("plain text"));
    }

    // 画像は、カードの上では、その代わりの文字だけを出す。Webの画像もリンクにならない。
    #[test]
    fn an_image_shows_only_its_alt_text() {
        let body = plain_body("![a cat](cat.png) and ![a dog](https://example.com/dog.png)");

        assert!(!body.html.contains("<img"), "{}", body.html);
        assert!(body.html.contains("a cat and a dog"), "{}", body.html);
        assert!(body.links.is_empty(), "{:?}", body.links);
    }

    // ページのカードの1行目のリンクは、カードのラベルを出し、カードが開くパスを開く。ほかのリンクは、ページと同じに開く。
    #[test]
    fn the_link_of_the_first_line_of_a_page_card_shows_the_label_and_opens_its_path() {
        let body = card_body(
            "[[m/a]]\nnote [site](https://example.com/)",
            "tags/",
            Some(("A", Some("m/a"))),
        );

        assert!(body.html.contains(">A</a>"), "{}", body.html);
        assert_eq!(
            body.links,
            [path("A", "m/a"), web("site", "https://example.com/")]
        );
        assert!(!body.link_only);
        assert!(card_body("[[m/a]]", "tags/", Some(("A", Some("m/a")))).link_only);
    }

    // ないページへのカードの1行目のリンクは、何も開かないので、リンクの一覧に入らない。
    #[test]
    fn the_link_of_a_card_to_a_page_that_is_not_there_opens_nothing() {
        let body = card_body("[[m/gone]]", "tags/", Some(("gone", None)));

        assert!(body.links.is_empty(), "{:?}", body.links);
        assert!(body.html.contains(">gone</a>"), "{}", body.html);
    }

    // 置いたカードは、本文のHTMLとリンクを持つ。リンクカードの1行目のリンクは、リンク先を開く。
    #[test]
    fn the_placed_cards_carry_the_html_and_the_links_of_their_bodies() {
        let cards = r#"[
            {"page_id":"a","label":"A","path":"m/a","is_dir":false,
             "bounds":{"x":0.0,"y":0.0,"width":0.0,"height":40.0},
             "icon_tags":[],"groups":[],"published":false,"text":"[[m/a]]"}
        ]"#;
        let links = r#"[
            {"item_id":"l","target":"x/Foo","label":"Foo","tone":"Link","runs":[],"text":"[[x/Foo]]",
             "bounds":{"x":1.0,"y":2.0,"width":0.0,"height":40.0},"groups":[]},
            {"item_id":"p","target":null,"label":"see","tone":"Plain","runs":[],"text":"see [site](https://example.com/)",
             "bounds":{"x":1.0,"y":2.0,"width":0.0,"height":40.0},"groups":[]}
        ]"#;

        let placed: Vec<Value> =
            serde_json::from_str(&placed_json(cards, links, "tags/").unwrap()).unwrap();

        assert_eq!(
            (&placed[0]["links"][0]["path"], &placed[0]["linkOnly"]),
            (&Value::from("m/a"), &Value::from(true))
        );
        assert_eq!(placed[1]["links"][0]["path"], "x/Foo");
        assert_eq!(
            (
                &placed[2]["links"][0]["link"]["url"],
                &placed[2]["linkOnly"]
            ),
            (&Value::from("https://example.com/"), &Value::from(false))
        );
        assert!(placed[2]["html"].as_str().unwrap().contains("see "));
    }

    fn group(body: &str, look: core_atlas::GroupLook) -> AtlasGroup {
        AtlasGroup {
            id: "g".to_string(),
            title: Some(core_atlas::GroupTitle {
                side: "left".to_string(),
                text: body.trim().to_string(),
            }),
            body: body.to_string(),
            look,
            x: 0.0,
            y: 0.0,
        }
    }

    fn title_of(group: &GroupRef) -> Option<&str> {
        group.title.as_ref().map(|(text, _)| text.as_str())
    }

    // blobのタイトルは、本文の最初のブロックの文字だけで、飾りのないプレーンテキストである。
    #[test]
    fn the_title_of_a_blob_is_the_plain_text_of_the_first_block_of_its_body() {
        let refs = group_refs(
            &[group(
                "**Plan** for [site](https://example.com/)\nnext\n\nmore",
                core_atlas::GroupLook::Text,
            )],
            "tags/",
        );

        assert_eq!(title_of(&refs[0]), Some("Plan for site next"));
        assert_eq!(
            refs[0].title.as_ref().map(|(_, side)| side.as_str()),
            Some("left")
        );
    }

    // 最初のブロックが1つのリンクだけのときに限り、blobのタイトルはそのリンクを開く。メニューは、本文の全体のリンクを開く。
    #[test]
    fn the_title_of_a_blob_opens_the_link_its_first_block_is_and_the_menu_every_link() {
        let refs = group_refs(
            &[
                group(
                    "[site](https://example.com/)\n\nsee [b](https://b.example/)",
                    core_atlas::GroupLook::Text,
                ),
                group(
                    "see [site](https://example.com/)",
                    core_atlas::GroupLook::Text,
                ),
            ],
            "tags/",
        );

        assert_eq!(
            refs[0].opens,
            Some(web("site", "https://example.com/").opens)
        );
        assert_eq!(
            refs[0].links,
            [
                web("site", "https://example.com/"),
                web("b", "https://b.example/")
            ]
        );
        assert_eq!(refs[1].opens, None);
        assert_eq!(refs[1].links, [web("site", "https://example.com/")]);
    }

    // ページカードのblobのタイトルは、カードのラベルで、カードが開くパスを開く。ないページなら何も開かない。
    #[test]
    fn the_title_of_the_blob_of_a_page_card_is_its_label_and_opens_its_path() {
        let look = |path: Option<&str>| core_atlas::GroupLook::Page {
            path: path.map(str::to_string),
            tone: core_atlas::CardTone::Page,
            icon_tags: vec!["sun".to_string()],
        };
        let refs = group_refs(
            &[
                group("[[m/a|Alpha]]", look(Some("m/a"))),
                group("[[m/gone]]", look(None)),
            ],
            "tags/",
        );

        assert_eq!(title_of(&refs[0]), Some("Alpha"));
        assert_eq!(refs[0].opens, Some(scene::Opens::Path("m/a".to_string())));
        assert_eq!(
            refs[0].look,
            GroupLook::Page {
                icon_tags: vec!["sun".to_string()]
            }
        );
        assert_eq!(title_of(&refs[1]), Some("gone"));
        assert_eq!((&refs[1].opens, refs[1].links.len()), (&None, 0));
    }

    // コールアウトのグループは、タイトルを今までどおり本文の全体から持つ。空の本文のグループは、タイトルを持たない。
    #[test]
    fn a_group_of_a_callout_keeps_its_whole_text_and_an_empty_group_has_no_title() {
        let empty = AtlasGroup {
            title: None,
            ..group("", core_atlas::GroupLook::Text)
        };
        let refs = group_refs(
            &[group("Hi\n\nthere", core_atlas::GroupLook::Callout), empty],
            "tags/",
        );

        assert_eq!(title_of(&refs[0]), Some("Hi\n\nthere"));
        assert_eq!(title_of(&refs[1]), None);
    }

    // 吹き出しは、文字から描いた顔と、属するグループとともに渡す。
    #[test]
    fn each_callout_goes_with_the_character_drawn_from_its_text() {
        let callouts = r#"[{"key":"k","x":1.0,"y":2.0,"scale":1.5,"side":"left","text":"hello",
            "groups":[{"id":"g","title":null,"body":"","look":"Text","x":100.0,"y":200.0}]}]"#;

        let json = callouts_json(callouts).unwrap();
        let shown: Vec<Value> = serde_json::from_str(&json).unwrap();

        assert_eq!(
            (&shown[0]["key"], &shown[0]["scale"], &shown[0]["text"]),
            (&Value::from("k"), &Value::from(1.5), &Value::from("hello"))
        );
        assert!(shown[0]["character"].as_str().unwrap().contains("<svg"));
        assert_eq!(
            (&shown[0]["groups"][0]["id"], &shown[0]["groups"][0]["y"]),
            (&Value::from("g"), &Value::from(200.0))
        );
    }

    // 読めないカードや吹き出しは、理由とともに断る。
    #[test]
    fn unreadable_cards_and_callouts_are_refused() {
        assert!(placed_json("[{", "[]", "tags/").is_err());
        assert!(placed_json("[]", "[{", "tags/").is_err());
        assert!(callouts_json("[{").is_err());
    }

    // 上のボタンは、ひとつ上のフォルダを名乗る。一番上なら(root)/である。
    #[test]
    fn the_up_button_names_the_folder_above() {
        assert_eq!(parent_dir_label("a/b/"), "a/");
        assert_eq!(parent_dir_label("a/"), "(root)/");
    }
}
