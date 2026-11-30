//! What the bridges may use of `client-core` (ADR 095). The bridges are `client-web-bridge`,
//! `client-native-bridge`, `client-shell-embedded`, `client-shell-http` and `client-stickies`,
//! and the shell `outliner-emacs` is held to the same (#1390). They depend on this crate, not on
//! `client-core`, and cargo-deny holds them to it (`client/deny.toml`).
//!
//! This file holds only `pub use`, modules that hold only `pub use` (or such modules), attributes
//! and comments: no function, type, `impl`, `trait`, `const`, `static` or macro. A test reads it
//! and fails on anything else (`tests/only_reexports.rs`). The comment above each `pub use` says
//! in one line why the bridges may use it.
//!
//! A module here has the path of the module of the core, so that a bridge writes
//! `client_core_api::drag::DragMove` for `client_core::drag::DragMove`. What a bridge uses that
//! should move into the core is under `candidate`; it goes from here when it moves.

// The events that a shell sends to the core (ADR 064)
pub use client_core::Event;
// What the core gives a shell to draw (ADR 064)
pub use client_core::view;
// The effects that a shell performs for the core (ADR 064)
pub use client_core::effects;
// client_core::effects::Effect, as the top of the core exports it again
pub use client_core::Effect;
// client_core::view::ViewModel, as the top of the core exports it again
pub use client_core::ViewModel;

// The app of the core that a bridge runs
pub use client_core::PetaApp;
// The body of the core that the bridge of the web writes as HTML
pub use client_core::BodyModel;
// The body of the core that the native shells draw, and whose links the cards of an atlas show
pub use client_core::RichText;
// The route that the core reads from an address, and that of a page that a shell opens
pub use client_core::Route;
// Where an edit happens, a type inside Event, which is already allowed
pub use client_core::EditPlace;
// The changes of the screen that a bridge hands on, and their examples (ADR 089)
pub use client_core::changes;
// Writes the type of the changes of a list at the border, from changes::ListChange, which is
// already allowed (ADR 089)
pub use client_core::list_change;
// The keys that a bridge hands to the core, and the key map of the core (ADR 052)
pub use client_core::keys;
// How a shell performs the effects, the same in every shell (ADR 052)
pub use client_core::policy;
// The requests of the API that the core makes and the browser sends (ADR 052), and the ID that a
// shell names itself with to the server or the journal (ADR 015)
pub use client_core::rest;

pub mod app {
    // The key of a selection, a type inside Event, which is already allowed
    pub use client_core::app::SelectionKey;
    // The move to the day before or after in a journal, a type inside Event, which is already
    // allowed
    pub use client_core::app::JournalNav;
    // The query of the completion of a wiki link, a type inside Event, which is already allowed
    pub use client_core::app::WikiLinkContext;
}

pub mod drag {
    // A move of the mouse in a drag, which a bridge sends
    pub use client_core::drag::DragMove;
    // The drag of items, which a bridge keeps for the core
    pub use client_core::drag::ItemDrag;
    // Called on every move of a drag, as an event would be too heavy (ADR 064)
    pub use client_core::drag::edge_step;
    // How long a step of that scroll takes (ADR 064)
    pub use client_core::drag::EDGE_STEP_MS;
    // Called on every move of a drag, as edge_step is (ADR 064)
    pub use client_core::drag::place_in_list;
}

pub mod model {
    // A key that waits for the text of the editor, sent after it
    pub use client_core::model::DeferredKey;
    // A key of the text that the bridge sends again after the text
    pub use client_core::model::TextKey;
    // The definitions of the properties that the settings show
    pub use client_core::model::PropertyDefinition;
    // The answer of an upload, which the bridge gives back
    pub use client_core::model::Uploaded;
    // A page, a type inside the answers of the API (ApiOutput), which are already allowed
    pub use client_core::model::Page;
    // A journal page, a type inside the answers of the API (ApiOutput), which are already allowed
    pub use client_core::model::JournalPage;
    // A result of a search, a type inside the answers of the API (ApiOutput), which are already
    // allowed
    pub use client_core::model::SearchResult;
    // A split of an item, a type inside the answers of the API (ApiOutput), which are already
    // allowed
    pub use client_core::model::Split;
    // The export of a tree, a type inside the answers of the API (ApiOutput), which are already
    // allowed
    pub use client_core::model::TreeExport;
}

pub mod rich_text {
    // A block of a body, which a card of an atlas shows
    pub use client_core::rich_text::RichBlock;
    // A link of a body, which a card of an atlas shows
    pub use client_core::rich_text::RichLink;
    // A paragraph of a body, which a card of an atlas shows
    pub use client_core::rich_text::RichParagraph;
    // How the letters of a body look, a type inside RichText, which is already allowed
    pub use client_core::rich_text::Looks;
    // An image of a body, a type inside RichText, which is already allowed
    pub use client_core::rich_text::RichImage;
    // The letters of a body that look the same, a type inside RichText, which is already allowed
    pub use client_core::rich_text::RichRun;
    // A row of a table of a body, a type inside RichText, which is already allowed
    pub use client_core::rich_text::RichTableRow;
}

pub mod screens {
    pub mod atlas {
        // A group of an atlas, which the bridge draws
        pub use client_core::screens::atlas::AtlasGroup;
        // A callout of an atlas, which the bridge draws
        pub use client_core::screens::atlas::Callout;
        // The tone of a card of an atlas, which the bridge draws
        pub use client_core::screens::atlas::CardTone;
        // How a group of an atlas looks, which the bridge draws
        pub use client_core::screens::atlas::GroupLook;
        // A card of a link of an atlas, which the bridge draws
        pub use client_core::screens::atlas::LinkCard;
        // The title of a group of an atlas, a type inside AtlasGroup, which is already allowed
        pub use client_core::screens::atlas::GroupTitle;
    }
}

/// What only the tests of the bridges use. Only their `[dev-dependencies]` turn on the feature
/// `testing`, so no code of an app can use it.
#[cfg(feature = "testing")]
pub mod testing {
    // Items for the fixtures of a test
    pub use client_core::testing::plain_item;
    // The answer of the API with a page, for the fixtures of a test
    pub use client_core::testing::page_answer;
    // The model of the core, which a test builds an app around
    pub use client_core::Model;
    // How long the day screen waits before it looks at the clock, which a test lets pass
    pub use client_core::screens::day::CHECK_MS;
    // How long a search waits for more typing, which a test lets pass
    pub use client_core::screens::search::SEARCH_DELAY_MS;
    // The path of the index page of a folder, which a test puts in the view of the sidebar
    pub use client_core::screens::sidebar::index_path;
}

pub mod typing {
    // What is typed in the editor, which a bridge sends
    pub use client_core::typing::Typing;
    // The event of what is typed, which the core makes
    pub use client_core::typing::event_of;
}

pub mod util {
    // A place in UTF-16 as the core counts it, one function for every shell (ADR 043)
    pub use client_core::util::utf16;
}

/// What a bridge uses today that is a judgement, which should move into the core. Each goes from
/// here when the core takes it over.
pub mod candidate {
    pub mod asts {
        // The bridge of the web parses a body itself, for its HTML and for a card of an atlas
        pub use client_core::asts::parse;
    }

    pub mod model {
        // The settings list the value types of a new key themselves
        pub use client_core::model::USER_VALUE_TYPES;
        // The settings work out the shown name of a key themselves
        pub use client_core::model::shown_name;
        // The properties of Emacs work out the shown name of a key themselves
        pub use client_core::model::bare_name;
        // The properties of Emacs work out the type of a key that the page lacks themselves
        pub use client_core::model::value_type_of;
        // The shell makes the path of the page on screen itself, which the view lacks
        pub use client_core::model::PageExt;
    }

    pub mod ops {
        pub mod outline_events {
            // The editor asks how an opening closes, outside the events
            pub use client_core::ops::outline_events::closed_typing;
        }

        pub mod wiki {
            // The completion of a wiki link reads its query, outside the events
            pub use client_core::ops::wiki::query_at;
            // The completion of a wiki link puts the picked name in, outside the events
            pub use client_core::ops::wiki::picked_at;
        }
    }

    pub mod rich_text {
        // The HTML of a body decides itself which links are files
        pub use client_core::rich_text::asset_path;
        // The HTML of a body works out the size of an image itself
        pub use client_core::rich_text::image_side;
    }

    pub mod screens {
        pub mod atlas {
            // The up button of an atlas asks for its label, outside the view
            pub use client_core::screens::atlas::parent_dir_label;
            // The up button of an atlas asks where it goes, outside the view
            pub use client_core::screens::atlas::parent_index_path;
        }

        pub mod calendar {
            // The shell makes the name of the journal of a month from a date itself, outside
            // CalendarNav
            pub use client_core::screens::calendar::month_page_name;
            // The shell makes the name of the journal of a year from a date itself, outside
            // CalendarNav
            pub use client_core::screens::calendar::year_page_name;
        }

        pub mod page {
            // The shell splits the path of a page itself, as the effects of the core do too
            pub use client_core::screens::page::split_doc_path;
        }
    }

    pub mod util {
        // The shell decides itself whether the cursor is on a link, as OpenLinkAt in the core
        // does too
        pub use client_core::util::link_at;

        pub mod date {
            // The shell reads the date that the calendar of Emacs picked, to name its journal
            // itself
            pub use client_core::util::date::Date;
        }

        pub mod filename {
            // The shell decides itself whether a name is a journal, as the effects of the core do
            // too
            pub use client_core::util::filename::is_journal_file_name;
        }

        pub mod week {
            // The shell makes the name of the journal of a week from a date itself, outside
            // CalendarNav
            pub use client_core::util::week::week_page_name;
        }
    }
}
