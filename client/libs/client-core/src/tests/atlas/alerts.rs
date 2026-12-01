//! The judgement of a callout against the parser of Markdown (ADR 097): `peta_atlas::callout`
//! reads the lines of a body and parses no Markdown, so these tests hold it to what
//! flatmarkdown makes of the same body.

use flatmarkdown_ast::{AlertType, Node};
use peta_atlas::callout;

/// The lines a body is built from: each way a line can open, close, go on or leave an alert
const LINES: [&str; 21] = [
    "a",
    "",
    " \t",
    "> a",
    "  >c",
    "    > d",
    ">>>",
    ">>>>",
    "   >>> ",
    "    >>>",
    ">>> x",
    "# h",
    "- x",
    "```",
    ">>> [!NOTE]",
    ">>>> [!note] Title",
    "> [!NOTE]",
    ">>> [!TIP]",
    ">> [!NOTE]",
    DEFINITION,
    "> [^1]: n",
];

/// The footnote definition the bodies have
const DEFINITION: &str = "[^1]: n";

/// The same line as [`DEFINITION`], written as text that defines no footnote
const DEFINITION_AS_TEXT: &str = "n1: n";

/// The first lines of [`LINES`], which are enough to say what a longer body is: what is
/// written inside an alert, what closes it, and what follows it
const MAIN_LINES: usize = 12;

/// The lines a body opens with: those of an alert that is a callout, and those of none
const OPENINGS: [&str; 8] = [
    ">>> [!NOTE]",
    ">>>> [!note] Title",
    "> [!NOTE]",
    "  > [!Note] Title",
    ">>> [!TIP]",
    ">> [!NOTE]",
    "",
    "a",
];

/// Every run of `count` of the lines, each line ending with `end`
fn runs_of(lines: &[&str], count: usize, end: &str) -> Vec<String> {
    (0..count).fold(vec![String::new()], |runs, _| {
        runs.iter()
            .flat_map(|run| lines.iter().map(move |line| format!("{run}{line}{end}")))
            .collect()
    })
}

/// The runs of lines the tests write: every run of up to two of the lines, and every run of
/// three of the main ones
fn runs(end: &str) -> Vec<String> {
    let short = (0..=2).flat_map(|count| runs_of(&LINES, count, end));
    short.chain(runs_of(&LINES[..MAIN_LINES], 3, end)).collect()
}

/// The bodies of the tests: each opening, followed by each run of lines
fn bodies() -> impl Iterator<Item = String> {
    let runs = runs("\n");
    OPENINGS.into_iter().flat_map(move |opening| {
        runs.clone()
            .into_iter()
            .map(move |run| format!("{opening}\n{run}"))
    })
}

/// The title of the alert, when flatmarkdown reads the body as one NOTE alert and nothing else
fn note_alert(body: &str) -> Option<Option<String>> {
    let Node::Document { children } = crate::asts::parse(body) else {
        return None;
    };
    match &children[..] {
        [Node::Alert {
            alert_type: AlertType::Note,
            title,
            ..
        }] => Some(title.clone()),
        _ => None,
    }
}

/// Whether flatmarkdown lifts a footnote definition of the body out of the blocks it is
/// written in: the definition is then a block of the document
fn lifts_a_footnote(body: &str) -> bool {
    let Node::Document { children } = crate::asts::parse(body) else {
        return false;
    };
    children
        .iter()
        .any(|child| matches!(child, Node::FootnoteDefinition { .. }))
}

/// The body with each footnote definition written as text that defines none
fn with_definitions_as_text(body: &str) -> String {
    body.replace(DEFINITION, DEFINITION_AS_TEXT)
}

/// The title of the alert, when the body is a callout as Markdown reads it (ADR 097): one NOTE
/// alert and nothing else. The one known difference from flatmarkdown is a footnote definition
/// inside the alert. Flatmarkdown lifts it out, but the alert is a callout all the same, with
/// the definition in its text as written. So for a body of which flatmarkdown lifts a
/// definition, the answer is that for the body with the definition written as text: one NOTE
/// alert when the definition is inside the alert, none when it is after it.
fn callout_of_markdown(body: &str) -> Option<Option<String>> {
    if lifts_a_footnote(body) {
        note_alert(&with_definitions_as_text(body))
    } else {
        note_alert(body)
    }
}

/// Whether the body is a quote (`> [!NOTE]`) with a line that has no `>` before its last
/// written line. Markdown takes some of these lines into the last paragraph of the quote, and
/// the core takes none of these bodies for a callout.
fn is_a_quote_with_a_bare_line(body: &str) -> bool {
    let mut lines = body.lines().skip_while(|line| line.trim().is_empty());
    let is_quote = lines
        .next()
        .is_some_and(|first| first.trim_start().starts_with("> "));
    let rest: Vec<&str> = lines.collect();
    let written = rest
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(0, |last| last + 1);
    is_quote
        && rest[..written]
            .iter()
            .any(|line| !line.trim_start_matches(' ').starts_with('>') || line.starts_with("    "))
}

// coreが吹き出しと判定する本文は、どれも、flatmarkdownがNOTEのアラート1つとして解析する本文である。題の付いたアラートなら、吹き出しの文は`[題]`で始まる。ただし、flatmarkdownがアラートの外に出す脚注の定義は、アラートの中の文として書いたとおりに数える。逆に、flatmarkdownがNOTEのアラート1つとして解析する本文は、coreも吹き出しと判定する。逆の例外は、`>`のない行を持つ、1行ずつ`>`を付ける形の本文で、吹き出しとしない。
#[test]
fn the_core_takes_a_body_for_a_callout_as_markdown_reads_it_as_one_note_alert() {
    for body in bodies() {
        let text = callout::text(&body);
        match (&text, callout_of_markdown(&body)) {
            (Some(text), Some(Some(title))) => {
                assert!(
                    text.starts_with(&format!("[{title}]")),
                    "{body:?}: {text:?}"
                )
            }
            (Some(_), Some(None)) | (None, None) => {}
            (Some(text), None) => panic!("{body:?} is no alert, but the callout {text:?}"),
            (None, Some(_)) => assert!(
                is_a_quote_with_a_bare_line(&body),
                "{body:?} is an alert, but no callout"
            ),
        }
        if text.is_some() && lifts_a_footnote(&body) {
            let as_text = callout::text(&with_definitions_as_text(&body));
            let as_written = as_text.map(|text| text.replace(DEFINITION_AS_TEXT, DEFINITION));
            assert_eq!(text, as_written, "{body:?}");
        }
    }
}

// coreが包んだ本文は、flatmarkdownがNOTEのアラート1つとして解析し、coreが同じ文を取り出す。flatmarkdownがアラートの外に出す脚注の定義は、アラートの中の文として数える。例外は、フェンスを閉じる行（`>>>`）を持つ文である（#1433）。
#[test]
fn a_text_the_core_wraps_is_one_note_alert_of_markdown_with_the_same_text() {
    for text in runs("\n") {
        let text = text.trim();
        let closes = text
            .lines()
            .any(|line| matches!(line.trim(), ">>>" | ">>>>"));
        if closes {
            continue;
        }
        let body = callout::body(text);
        assert_eq!(callout_of_markdown(&body), Some(None), "{body:?}");
        assert_eq!(callout::text(&body).as_deref(), Some(text), "{body:?}");
    }
}

// 改行がCRLFの本文も、LFの本文と同じに判定される。
#[test]
fn a_body_with_crlf_line_ends_is_judged_as_one_with_lf() {
    for run in (0..=2).flat_map(|count| runs_of(&LINES[..MAIN_LINES], count, "\r\n")) {
        for opening in OPENINGS {
            let body = format!("{opening}\r\n{run}");
            let lf = body.replace("\r\n", "\n");
            assert_eq!(callout::text(&body), callout::text(&lf), "{body:?}");
            assert_eq!(note_alert(&body), note_alert(&lf), "{body:?}");
        }
    }
}
