//! The atlas of PetaJournal, kept as the outline of an atlas page: a page whose `atlas`
//! property is true (ADR 093). The frontend and other programs, such as a static site, read
//! that outline and draw it with `atlas.js`.
//!
//! - The crate root has what the readers share: the keys of the atlas properties, the bounds
//!   of an item, the side of a title or a bubble, and the link of a card.
//! - [`callout`] reads and writes the body of a callout: one NOTE alert of Markdown (ADR 097).
//! - [`plain`] reads the outline of an atlas that is a plain page, as the clients draw it.
//! - [`marks`] draws the icons, blobs and faces as SVG (feature `marks`).
//! - [`scene`] writes the cards and callouts as `atlas.js` reads them (feature `marks`).
//! - [`measure`] measures the width of a card from its label in a font (feature `measure`).
//!
//! The site repository `sosuisen_net` (its tool `fm2html`, the binary `atlas`) depends on this
//! crate with the features `marks` and `measure`, and is not visible from this repository. It
//! uses `AtlasItem`, `Bounds`, `MIN_CARD_SCALE`, `bounds_of`, `card_label`, `color_of`,
//! `link_body`, `side_of`, [`callout`], [`plain`] (`entries`, `card_link`, `CardLink`, `Kind`),
//! [`scene`] (`Body`, `Callout`, `Card`, `CardLink`, `GroupLook`, `GroupRef`, `Opens`, `Page`,
//! `Tone`, `Card::hide_label`) and [`measure`] (`LabelFont`). Nothing here calls the feature
//! `measure`, `Card::hide_label` or `marks::hidden_blob_svg` outside the tests: they are not
//! dead code (checked on 2026-12-08).

pub mod callout;
#[cfg(feature = "marks")]
pub mod marks;
#[cfg(feature = "measure")]
pub mod measure;
pub mod plain;
#[cfg(feature = "marks")]
pub mod scene;

/// Where an item lies: `x,y,width,height`, or `x,y,width,height,scale` for a card whose size
/// was set apart from its scale, where `x` and `y` are counted from the place of the item it is
/// right under, or from the center of the canvas at the top (ADR 053).
pub const BOUNDS_KEY: &str = "atlas_bounds";
/// The side of a group its title lies along, or the side of a callout its bubble is on.
pub const SIDE_KEY: &str = "atlas_side";
/// The color of a plain card: one of [`CARD_COLORS`] as `#RRGGBB`.
pub const COLOR_KEY: &str = "atlas_color";

/// A color a plain card can take, by the name its legend shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardColor {
    pub name: &'static str,
    pub rgb: [u8; 3],
}

/// The colors a plain card can take, in the order they are offered. They are the colors of
/// the paper of a sticky (`COLORS` of `client-stickies`, whose tests hold the two lists
/// together).
pub const CARD_COLORS: [CardColor; 9] = [
    CardColor::new("Yellow", [0xFF, 0xF8, 0xD0]),
    CardColor::new("Red", [0xFF, 0xCA, 0xC4]),
    CardColor::new("Green", [0xED, 0xFF, 0xC4]),
    CardColor::new("Blue", [0xD1, 0xE1, 0xFF]),
    CardColor::new("Orange", [0xFF, 0xDD, 0x9E]),
    CardColor::new("Purple", [0xF8, 0xD0, 0xFF]),
    CardColor::WHITE,
    CardColor::new("Gray", [0xE0, 0xE0, 0xE0]),
    CardColor::new("Light Gray", [0xF8, 0xF8, 0xF8]),
];

impl CardColor {
    /// The color of a plain card that stores none, or a value that names none (2026-12-01).
    pub const WHITE: CardColor = CardColor::new("White", [0xFF, 0xFF, 0xFF]);

    const fn new(name: &'static str, rgb: [u8; 3]) -> CardColor {
        CardColor { name, rgb }
    }

    /// The color as it is stored: `#RRGGBB`.
    pub fn hex(&self) -> String {
        let [r, g, b] = self.rgb;
        format!("#{r:02X}{g:02X}{b:02X}")
    }

    /// The color a value names: one of [`CARD_COLORS`] as `#RRGGBB`, in either case.
    pub fn named(value: &str) -> Option<CardColor> {
        CARD_COLORS
            .into_iter()
            .find(|color| color.hex().eq_ignore_ascii_case(value))
    }

    /// The color of a plain card that stores `value`: white without a color of
    /// [`CARD_COLORS`].
    pub fn stored(value: Option<&str>) -> CardColor {
        value.and_then(CardColor::named).unwrap_or(CardColor::WHITE)
    }
}

/// The sides a title or a bubble can take, the first by default.
pub const SIDES: [&str; 4] = ["top", "bottom", "left", "right"];

/// The height of a card at scale 1, which it takes when it is first placed.
pub const CARD_HEIGHT: f64 = 40.0;
/// The stored width that lets the label set the width of a card. Any other width is the
/// width of the card. A card first placed takes this one.
pub const AUTO_WIDTH: f64 = 0.0;

/// The smallest a card can be scaled to. A larger card has no limit.
pub const MIN_CARD_SCALE: f64 = 0.5;

/// The narrowest and the lowest a card can be resized to at scale 1. A card of another scale
/// takes these times its scale (#1328).
pub const MIN_CARD_WIDTH: f64 = 40.0;
pub const MIN_CARD_HEIGHT: f64 = 20.0;

/// The place and size of a card or a callout. `x` and `y` are its center; `y` grows
/// downward, as on the screen. With four numbers, the height gives the scale, and a card is
/// drawn taller when its text needs it. With five, `width` and `height` are the size of the
/// card on the canvas, and the fifth number is its scale (#1328).
#[cfg_attr(feature = "marks", derive(serde::Serialize))]
#[cfg_attr(feature = "facet", derive(facet::Facet))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// The scale of a card whose size was set apart from it, the fifth number. None for four
    /// numbers, whose height gives the scale.
    pub scale: Option<f64>,
}

/// The text is not four finite numbers, or five with a positive scale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotBounds(String);

impl std::fmt::Display for NotBounds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Bounds must be four numbers x,y,width,height, or five with a positive scale: {}",
            self.0
        )
    }
}

impl std::error::Error for NotBounds {}

/// Reads `x,y,width,height` or `x,y,width,height,scale`, with or without spaces around the
/// numbers. The journal and its
/// clients both read the value of the `bounds` property here.
impl std::str::FromStr for Bounds {
    type Err = NotBounds;

    fn from_str(text: &str) -> Result<Bounds, NotBounds> {
        let numbers = text
            .split(',')
            .map(|n| n.trim().parse::<f64>().ok().filter(|n| n.is_finite()))
            .collect::<Option<Vec<f64>>>();
        match numbers.as_deref() {
            Some(&[x, y, width, height]) => Ok(Bounds {
                x,
                y,
                width,
                height,
                scale: None,
            }),
            Some(&[x, y, width, height, scale]) if scale > 0.0 => Ok(Bounds {
                x,
                y,
                width,
                height,
                scale: Some(scale),
            }),
            _ => Err(NotBounds(text.to_string())),
        }
    }
}

/// Writes the value without spaces, each number as a number property of the journal shows
/// it, so the front matter and the metadata line of an item hold it as one plain value.
impl std::fmt::Display for Bounds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [x, y, width, height] = [self.x, self.y, self.width, self.height].map(number);
        write!(f, "{x},{y},{width},{height}")?;
        match self.scale {
            Some(scale) => write!(f, ",{}", number(scale)),
            None => Ok(()),
        }
    }
}

/// A number as a number property of the journal shows it (`format_number` of `journal-core`,
/// which this crate cannot use): an integer without a fraction, and a number too large to be
/// written so with `.0` behind it.
fn number(n: f64) -> String {
    if n == n.floor() && n.abs() < 1e15 {
        return format!("{}", n as i64);
    }
    let text = format!("{n}");
    if text.contains('.') {
        text
    } else {
        format!("{text}.0")
    }
}

impl Bounds {
    /// Reads a bounds value. A value that is not bounds counts as no value, so the card can be
    /// placed again.
    pub fn parse(value: &str) -> Option<Bounds> {
        value.parse().ok()
    }

    /// The bounds moved by a distance, with the same size.
    pub fn moved_by(self, dx: f64, dy: f64) -> Bounds {
        Bounds {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
    }

    /// How much the card is scaled: the fifth number, or else read from the height, as the
    /// width may be left to the label.
    pub fn scale(&self) -> f64 {
        self.scale.unwrap_or(self.height / CARD_HEIGHT)
    }
}

/// An item of an atlas page as the reader sees it.
pub trait AtlasItem {
    /// The level of the item in the outline; the top level is 1.
    fn level(&self) -> i32;
    fn body(&self) -> &str;
    /// A scalar property of the item.
    fn prop(&self, key: &str) -> Option<&str>;
}

#[cfg(feature = "api-types")]
impl AtlasItem for journal_api_types::Item {
    fn level(&self) -> i32 {
        self.level
    }

    fn body(&self) -> &str {
        &self.body
    }

    fn prop(&self, key: &str) -> Option<&str> {
        self.properties
            .get(key)
            .and_then(journal_api_types::PropertyValue::as_text)
    }
}

/// The `atlas_bounds` of an item as they are stored: counted from the item it is right under
/// ([`plain::Entry::place`] gives the place on the canvas). None without bounds that can be
/// read.
pub fn bounds_of<T: AtlasItem>(item: &T) -> Option<Bounds> {
    item.prop(BOUNDS_KEY).and_then(Bounds::parse)
}

/// A side as stored: one of [`SIDES`], or the first.
pub fn side_or_default(side: &str) -> &'static str {
    SIDES
        .iter()
        .find(|s| **s == side)
        .copied()
        .unwrap_or(SIDES[0])
}

/// The side of an item: of the title of a group, or of the bubble of a callout.
pub fn side_of<T: AtlasItem>(item: &T) -> &'static str {
    side_or_default(item.prop(SIDE_KEY).unwrap_or(""))
}

/// The color of a plain card as its item stores it ([`CardColor::stored`]).
pub fn color_of<T: AtlasItem>(item: &T) -> CardColor {
    CardColor::stored(item.prop(COLOR_KEY))
}

/// The page a body links to when the body is a single wiki link and nothing else.
pub fn link_target(body: &str) -> Option<&str> {
    let inner = body.trim().strip_prefix("[[")?.strip_suffix("]]")?;
    let inner = inner.trim();
    (!inner.is_empty() && !inner.contains("[[") && !inner.contains("]]")).then_some(inner)
}

/// The body of a card that links to the page at `path`.
pub fn link_body(path: &str) -> String {
    format!("[[{path}]]")
}

/// The name a card shows for the page at `path`: the last part of the path. An index page is
/// named by its folder with a slash, and the index of the root `(root)/`.
pub fn card_label(path: &str) -> String {
    let path = path.strip_suffix(".md").unwrap_or(path);
    let (dir, name) = match path.rfind('/') {
        Some(slash) => (&path[..=slash], &path[slash + 1..]),
        None => ("", path),
    };
    if name != "index" {
        return name.to_string();
    }
    match dir.trim_end_matches('/').rsplit('/').next() {
        Some(last) if !last.is_empty() => format!("{last}/"),
        _ => "(root)/".to_string(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::BTreeMap;

    pub(crate) struct Item {
        level: i32,
        body: String,
        props: BTreeMap<String, String>,
    }

    impl AtlasItem for Item {
        fn level(&self) -> i32 {
            self.level
        }
        fn body(&self) -> &str {
            &self.body
        }
        fn prop(&self, key: &str) -> Option<&str> {
            self.props.get(key).map(String::as_str)
        }
    }

    pub(crate) fn item(level: i32, body: &str, props: &[(&str, &str)]) -> Item {
        Item {
            level,
            body: body.to_string(),
            props: props
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        }
    }

    // サーバーの答えの項目は、文字列のプロパティだけをアトラスの値として読む。
    #[cfg(feature = "api-types")]
    #[test]
    fn an_item_of_the_answer_gives_its_text_properties_to_the_atlas() {
        let answer = journal_api_types::Item {
            level: 2,
            body: "card".into(),
            properties: BTreeMap::from([
                ("side".into(), "left".into()),
                ("tags".into(), ["x"].into()),
            ]),
            ..Default::default()
        };

        assert_eq!(
            (
                answer.level(),
                answer.body(),
                answer.prop("side"),
                answer.prop("tags")
            ),
            (2, "card", Some("left"), None)
        );
    }

    // 保存された色が9色のどれかなら、大文字でも小文字でも、カードはその色である。
    #[test]
    fn a_card_takes_its_stored_color_when_it_is_one_of_the_nine_in_either_case() {
        let colored = |value| color_of(&item(1, "note", &[("atlas_color", value)]));

        assert_eq!(
            [colored("#FFCAC4"), colored("#ffcac4"), colored("#F8F8F8")].map(|c| (c.name, c.hex())),
            [
                ("Red", "#FFCAC4".to_string()),
                ("Red", "#FFCAC4".to_string()),
                ("Light Gray", "#F8F8F8".to_string())
            ]
        );
    }

    // 色のないカードは白である。9色にない値や、形の崩れた値のカードも白である。
    #[test]
    fn a_card_without_a_color_of_the_nine_is_white() {
        let white = ("White", "#FFFFFF".to_string());

        for props in [
            vec![],
            vec![("atlas_color", "#FFD8A8")],
            vec![("atlas_color", "FFCAC4")],
            vec![("atlas_color", "#FFCAC4 ")],
            vec![("atlas_color", "Red")],
            vec![("atlas_color", "")],
        ] {
            let color = color_of(&item(1, "note", &props));

            assert_eq!((color.name, color.hex()), white, "{props:?}");
        }
    }

    // 有限な4つの数の値はboundsであり、3つの数の値や、数でないものか無限大を含む値はboundsでない。
    #[test]
    fn four_finite_numbers_are_bounds_and_three_are_not() {
        assert_eq!(
            Bounds::parse("1, -2.5,0,40"),
            Some(Bounds {
                x: 1.0,
                y: -2.5,
                width: 0.0,
                height: 40.0,
                scale: None
            })
        );
        assert_eq!(Bounds::parse("1,2,3"), None);
        assert_eq!(Bounds::parse("1,2,x,4"), None);
        assert_eq!(Bounds::parse("1,2,inf,4"), None);
    }

    // 5つの数の値は、カードの幅と高さと、倍率を持つboundsである。倍率は5つ目の数で、高さからは読まない。
    #[test]
    fn five_numbers_are_bounds_with_a_size_and_a_scale() {
        let bounds = Bounds::parse("1, -2.5,200,80,1.5").unwrap();

        assert_eq!(
            bounds,
            Bounds {
                x: 1.0,
                y: -2.5,
                width: 200.0,
                height: 80.0,
                scale: Some(1.5)
            }
        );
        assert_eq!(bounds.scale(), 1.5);
    }

    // 値は、空白なしで、数のプロパティと同じ書き方で書かれる。大きすぎる整数には「.0」が付く
    #[test]
    fn bounds_are_written_without_spaces_as_number_properties_are() {
        let written = |text: &str| text.parse::<Bounds>().unwrap().to_string();
        assert_eq!(written(" 10, 20.5,160 ,-56 "), "10,20.5,160,-56");
        assert_eq!(written("999999999999999,0,0,0"), "999999999999999,0,0,0");
        assert_eq!(
            written("1e15,-1e15,0,0"),
            "1000000000000000.0,-1000000000000000.0,0,0"
        );
    }

    // 4つでも5つでもない数の値と、倍率が正でない5つの数の値は、boundsでない。
    #[test]
    fn neither_four_numbers_nor_five_with_a_positive_scale_are_bounds() {
        for text in ["1,2,3,4,5,6", "1,2,3,4,0", "1,2,3,4,-1", "1,2,3,4,inf"] {
            assert_eq!(Bounds::parse(text), None, "{text}");
        }
    }

    // 倍率を持つboundsは5つの数で、持たないboundsは今までどおり4つの数で書かれる。
    #[test]
    fn bounds_with_a_scale_are_written_as_five_numbers_and_others_as_four() {
        let written = |text: &str| text.parse::<Bounds>().unwrap().to_string();
        assert_eq!(written("10,20,200,80,1.25"), "10,20,200,80,1.25");
        assert_eq!(written("10,20,0,60"), "10,20,0,60");
    }

    // boundsでない値は、その値を添えた理由で断られる
    #[test]
    fn a_value_that_is_not_bounds_is_refused_with_the_value() {
        assert_eq!(
            "1,2,3".parse::<Bounds>().unwrap_err().to_string(),
            "Bounds must be four numbers x,y,width,height, or five with a positive scale: 1,2,3"
        );
    }

    // 4つの数のboundsの倍率は、高さから読む。
    #[test]
    fn the_scale_of_four_numbers_is_read_from_the_height() {
        assert_eq!(Bounds::parse("0,0,0,60").unwrap().scale(), 1.5);
    }

    // 辺は4つのどれかで、ほかは上になる
    #[test]
    fn a_side_is_one_of_four_or_top() {
        assert_eq!(side_or_default("left"), "left");
        assert_eq!(side_or_default("middle"), "top");
        assert_eq!(side_or_default(""), "top");
    }

    // 1つのwiki linkだけの本文は、そのリンク先を指す
    #[test]
    fn a_single_wiki_link_names_its_target() {
        assert_eq!(link_target(" [[ d/p ]] "), Some("d/p"));
        assert_eq!(link_target("[[a]] and [[b]]"), None);
        assert_eq!(link_target("[[]]"), None);
        assert_eq!(link_target("d/p"), None);
    }

    // カードのラベルはパスの最後で、indexはフォルダ名にスラッシュを付ける
    #[test]
    fn a_card_label_is_the_last_part_of_the_path() {
        assert_eq!(card_label("d/e/page"), "page");
        assert_eq!(card_label("d/e/page.md"), "page");
        assert_eq!(card_label("d/e/index"), "e/");
        assert_eq!(card_label("index"), "(root)/");
    }
}
