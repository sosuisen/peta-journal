//! The Crux app: the model, the events the shell sends, and `update`.
//!
//! Operations that wait for the server are written as async commands. A command cannot
//! touch the model, so it sends an [`Event`] that carries the answer as data; `update`
//! hands it to the function that writes it to the model (ADR 011). `update` handles the
//! events a command sends before the next effect reaches the shell.

use crate::calls::Calls;
use crate::effects::{Api, ApiOp, Effect, SseEvent};
use crate::model::*;
use crate::ops;
use crate::outline::transition::Trigger;
use crate::outline::{KeyRelay, OutlineState, UndoStacks};
use crate::rest::ClientId;
use crate::screens;
use crate::util::filename::JournalType;
use crux_core::command::CommandContext;
use crux_core::{render, App, Command};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;
use std::future::Future;
use std::sync::Arc;

pub type Cmd = Command<Effect, Event>;
pub type Ctx = CommandContext<Effect, Event>;

/// What an editor reports for the page names of the `[[wiki link]]` being typed.
#[cfg_attr(feature = "facet_typegen", derive(facet::Facet), repr(C))]
#[derive(Debug, Clone, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum WikiLinkContext {
    /// The text of the editor and its cursor, in characters (ADR 043). The core finds the link
    /// the cursor is in, and closes the popup when it is in none: no shell looks for the `[[`.
    Editor { text: String, cursor: usize },
    /// Where the caret of the editor is on the screen, for the popup to go under. A shell
    /// tells it once the core has found a link (`WikiView::item_id` names the editor), and
    /// not at each key: measuring a caret is not cheap.
    Caret { x: f64, y: f64 },
    /// The text typed inside a link, from a shell whose own completion reads it and shows the
    /// names, as Emacs.
    Query(String),
}

/// Where the cursor goes in an item whose edit starts (ADR 057).
#[cfg_attr(feature = "facet_typegen", derive(facet::Facet), repr(C))]
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub enum EditPlace {
    /// The place in the Markdown itself, in characters: a shell that shows the Markdown, as
    /// Emacs and the editor of a sticky do.
    Markdown(usize),
    /// After this many letters of the shown text (the count of `RichParagraph::start` and the
    /// letters before the touch in the paragraph), as a shell that draws the `RichText` has
    /// them. The cursor goes to that place in the Markdown.
    ShownLetter(usize),
    /// After these letters of the shown text, as the web shell has them in its page. They are
    /// lined up with the Markdown, and letters that it lacks are left out (ADR 044).
    AfterShownText(String),
    /// No place in the text is known, as for an empty item, an item that shows an image alone
    /// or a tool that edits the selected item. The cursor goes to the end, where the writing
    /// goes on.
    Unplaced,
}

/// Keys the shell forwards while the outline is in selection mode.
#[cfg_attr(feature = "facet_typegen", derive(facet::Facet), repr(C))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub enum SelectionKey {
    Escape,
    /// Moves the selection, shrunk to one item, to the row above its cursor (#1838).
    Up,
    /// Moves the selection, shrunk to one item, to the row below its cursor (#1838).
    Down,
    /// Edits the item at the cursor of the selection, from the end of its body (#1838).
    Edit,
    Delete,
    MoveUp,
    MoveDown,
    Indent,
    Outdent,
    ExtendUp,
    ExtendDown,
    Copy,
    Cut,
    Undo,
    Redo,
}

#[cfg_attr(feature = "facet_typegen", derive(facet::Facet), repr(C))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub enum SearchKey {
    Down,
    Up,
    Enter,
    Escape,
}

#[cfg_attr(feature = "facet_typegen", derive(facet::Facet), repr(C))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub enum JournalNav {
    Prev,
    Next,
}

/// The URL the shell is showing.
#[cfg_attr(feature = "facet_typegen", derive(facet::Facet), repr(C))]
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub enum Route {
    /// `/pages/<name>` or `/today` (name `today`).
    Page {
        name: String,
        fragment: Option<String>,
    },
    Settings,
}

impl Route {
    /// The route of a URL, with the item to go to after a `#`. The URL is read as `page-urls`
    /// reads it: encoded, as the core makes it and as a browser keeps it. A shell passes it
    /// without decoding it. None when the URL names nothing.
    pub fn parse_url(url: &str) -> Option<Route> {
        match url {
            "/settings" => return Some(Route::Settings),
            "/today" => return Some(today()),
            _ => {}
        }
        let address = page_urls::read_url(url)?;
        if address.name.is_empty() {
            return Some(today());
        }
        Some(Route::Page {
            name: address.name,
            fragment: address.item,
        })
    }

    /// The operation that looks for the page of the route and makes none, for a shell that
    /// must know whether the page is there before it opens it. `today` is the local date as
    /// `YYYY-MM-DD`.
    pub fn lookup(&self, today: &str) -> Option<ApiOp> {
        let Route::Page { name, .. } = self else {
            return None;
        };
        let name = if name == "today" { today } else { name };
        Some(ApiOp::find_page(name))
    }
}

/// The page of today, which `/today` and `/pages/` open.
fn today() -> Route {
    Route::Page {
        name: "today".to_string(),
        fragment: None,
    }
}

#[cfg_attr(feature = "facet_typegen", derive(facet::Facet), repr(C))]
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub enum Event {
    /// The shell is up: connect, load the settings and the sidebar. `client_id` is the UUID
    /// that the shell made for itself and sends with every change request (ADR-015).
    Start {
        client_id: ClientId,
        /// False when the journal of today stays on its day after the date changes. A shell
        /// whose journal core runs no extension says false: the journal it made would have no
        /// template (#1307).
        opens_new_day: bool,
    },
    /// The URL changed; `today` is the local date as `YYYY-MM-DD`.
    Route {
        route: Route,
        today: String,
    },
    /// The shell opens the URL, such as `/pages/notes` or `/today`, and keeps it in the history
    /// of the core (ADR 035). It is for a shell without a history of its own: the web app
    /// sends `Route`, and the browser keeps the history.
    Open {
        url: String,
        today: String,
    },
    /// The user goes back to the page opened before, in the history of the core.
    Back {
        today: String,
    },
    /// The user goes forward again to the page left by going back.
    Forward {
        today: String,
    },

    // ---- the outline ----
    /// The user starts to edit an item, with the cursor at `place` (ADR 057). Another item
    /// being edited ends its edit, and a selection ends.
    EditRequested {
        item_id: String,
        place: EditPlace,
    },
    BodyChanged {
        item_id: String,
        body: String,
        now_ms: u64,
        /// The number the shell gave this body, counted up by one for each body of the item
        /// it tells. The row shows the last one as `told` (ADR 104). A shell that does not
        /// count gives 0.
        told: u64,
    },
    /// The user typed into the editor of an item: its Markdown is `body`, with the cursor
    /// `cursor` characters into it. An opening just typed gets its closing, unless the body
    /// got shorter (ADR 050, ADR 057). Otherwise as `BodyChanged`.
    Typed {
        item_id: String,
        body: String,
        cursor: usize,
        now_ms: u64,
        /// The number the shell gave this body, counted up by one for each body of the item
        /// it tells. The row shows the last one as `told` (ADR 104). A shell that does not
        /// count gives 0.
        told: u64,
    },
    EditFinished {
        item_id: String,
    },
    /// The editor of an item lost the focus, with the cursor `cursor` characters into its
    /// Markdown (ADR 043). The edit ends as on `EditFinished`. When the app lost the focus too,
    /// the edit comes back on `AppGotFocus` (#1829). `app_focused` is whether the app still had
    /// the focus when the editor lost it: a shell may tell the blur of the editor and the loss
    /// of the focus of the app in either order.
    EditorBlurred {
        item_id: String,
        cursor: usize,
        app_focused: bool,
    },
    /// The app lost the focus: the user went to another window, or the app went to the
    /// background.
    AppLostFocus,
    /// The app got the focus again. The edit that ended as the app lost the focus comes back,
    /// with its cursor (#1829).
    AppGotFocus,
    /// The shell is about to close. The core saves what was typed and not saved yet at once,
    /// without waiting for the auto-save, and answers with `Effect::Close` once the server has
    /// answered these saves and every call sent before (#1418). The core sends it to itself too,
    /// to look again after an answer.
    Closing,
    EnterPressed {
        item_id: String,
        cursor: usize,
        now_ms: u64,
    },
    BackspaceAtStart {
        item_id: String,
    },
    DeleteAtEnd {
        item_id: String,
    },
    NavigateUp {
        item_id: String,
        cursor: usize,
    },
    NavigateDown {
        item_id: String,
        cursor: usize,
    },
    Indent {
        item_id: String,
    },
    Outdent {
        item_id: String,
    },
    MoveUp {
        item_id: String,
    },
    MoveDown {
        item_id: String,
    },
    TaskCycle {
        item_id: String,
    },
    CollapseToggle {
        item_id: String,
    },
    /// A key that only hides the children, or only shows them: nothing happens when the
    /// item is already so.
    SetCollapsed {
        item_id: String,
        collapsed: bool,
    },
    /// Shift+Wheel: a tenth more or less zoom.
    ZoomStep {
        item_id: String,
        up: bool,
    },
    ResetZoom {
        item_id: String,
    },
    PasteText {
        item_id: String,
        text: String,
        html: String,
        cursor: usize,
        /// The text goes into the item as it is, e.g. on Ctrl+Shift+V.
        raw: bool,
    },
    /// The server wrote the batch of a paste: what it wrote goes on screen and into the undo
    /// history.
    Pasted {
        item_id: String,
        /// Where the cursor was when the text was pasted.
        cursor_before: usize,
        pasted: Pasted,
    },
    /// The page was read again after a paste inside a transclusion: the cursor can go to its
    /// place, or to `fallback` when the page does not show the item it was to go to.
    PastedPageReloaded {
        cursor: PasteCursor,
        fallback: PasteCursor,
        /// When the page was asked for
        asked_at: ops::file_reload::AskedAt,
    },
    /// The server wrote what an undo or a redo replayed: its answer goes on screen.
    UndoSynced {
        /// The number of the sync this answers; see [`ops::undo_replay::UndoSyncs`].
        sync: u64,
        items: Vec<Item>,
        /// The items whose body or task state the replay changed: they take the server's
        /// parse.
        reparsed: Vec<String>,
        /// The items the batch made again: they are shown as the server made them.
        recreated: Vec<String>,
        /// The empty items the server made on the pages the batch left without an item.
        created: Vec<Item>,
        /// The ids that the server gave the new items, by their names in the batch.
        names: std::collections::BTreeMap<String, String>,
        /// The names of the new items that the replay split off bodies of two blocks or
        /// more, which the undo history holds as their ids until this answer (ADR 098).
        split_off: Vec<String>,
    },
    /// The server wrote the batch of an Enter: what it wrote goes on screen and into the undo
    /// history, and the new item is edited.
    SplitDone {
        item_id: String,
        /// Where the cursor was when Enter was pressed.
        cursor_before: usize,
        /// The item that keeps the text before the cursor, as the server wrote it.
        written: Box<Item>,
        /// The new items, in their order.
        made: Vec<Item>,
        /// The new item the edit moves to.
        focus_id: String,
        /// Where each new item goes here, in their order. None inside a transclusion: the
        /// page that shows it is read again.
        places: Option<Vec<ItemPosition>>,
    },
    /// The page of a transclusion was read for an Enter in it, as the order of its source
    /// was not at hand: the split can be planned now.
    SplitSourceRead {
        item_id: String,
        /// The body to split, closed and in the form of the file, and where.
        body: String,
        cursor: usize,
        /// Where the cursor was when Enter was pressed.
        pressed_at: usize,
        /// The item had typed text that no request but the split carries.
        unsaved: bool,
        trees: TranscludedTrees,
    },
    /// The page was read again after a split inside a transclusion: the edit can move to the
    /// new item, or stay in the item that was split when the page does not show the new one.
    SplitPageReloaded {
        item_id: String,
        created_id: String,
        /// When the page was asked for
        asked_at: ops::file_reload::AskedAt,
    },
    /// The user said whether an item that other items transclude may be joined away, or
    /// nobody had to be asked: the join goes to the server, or the edit goes on.
    MergeAnswered {
        key: ops::merge::JoinKey,
        /// The item whose editor the key was pressed in.
        item_id: String,
        agreed: bool,
    },
    /// The server wrote the batch of a join: the joined item goes on screen and is edited,
    /// and the other one goes. Its descendants stay where they are, at new indexes.
    Merged {
        key: ops::merge::JoinKey,
        /// The item that went away.
        item_id: String,
        merged: Box<Item>,
        /// The descendants of the item that went, as the server moved them.
        moved: Vec<Item>,
        /// The items the later blocks of the joined body became, in their order.
        made: Vec<Item>,
        /// The item the first of `made` goes after here. None inside a transclusion.
        after: Option<String>,
        /// The block where the two texts meet: 0 for the joined item, else one of `made`.
        focus: usize,
        /// The place where the texts meet in that block.
        cursor: usize,
    },
    /// The server refused a join, or could not be reached: nothing was written.
    MergeFailed {
        /// The items with typed text that no request but the join carried.
        unsaved: Vec<String>,
    },
    /// The server moved items: they go to their new place on screen, and the move goes into
    /// the undo history.
    Moved {
        moved: Vec<Item>,
        /// Where they go among the items of the screen.
        position: ItemPosition,
        /// The item the move was started from, in whose editor the edit goes on. None for
        /// a move of the selection.
        edited: Option<String>,
        /// The label of the undo entry.
        label: ops::moves::MoveLabel,
    },
    /// The server deleted the selected items: the screen shows it now.
    SelectionDeleted {
        item_ids: Vec<String>,
        /// The empty items the server made on the pages the deletion left without an item.
        created: Vec<Item>,
    },
    /// The server moved an item to the journal of another day: the journal follows it or
    /// reads itself again.
    MovedToDay {
        moved: ops::moves::CrossDayMove,
    },
    /// The server moved an item that a transclusion shows: the page is read again.
    MovedInTransclusion {
        item_id: String,
        moved: Vec<Item>,
    },
    /// The page was read again after a move inside a transclusion: the edit goes on in the
    /// moved item.
    MovePageReloaded {
        item_id: String,
        /// When the page was asked for
        asked_at: ops::file_reload::AskedAt,
    },
    /// The server refused the move of an edited item, or could not be reached: nothing was
    /// written.
    MoveFailed {
        /// The item with typed text that no request but the move carried.
        unsaved: Option<String>,
    },
    /// A move is through, with all that follows it on screen: the next one can start.
    MoveDone {
        /// The move kept the blur of the editor from ending the edit until now.
        handover: bool,
    },
    /// The server refused a split, or could not be reached: nothing was written.
    SplitFailed {
        item_id: String,
        /// The item had typed text that no request but the split carried.
        unsaved: bool,
    },
    /// The server refused a paste, or could not be reached: nothing was written.
    PasteFailed {
        item_id: String,
        /// The item had typed text that no request but the paste carried.
        unsaved: bool,
    },
    PasteImage {
        item_id: String,
        file: u64,
        cursor: usize,
    },
    /// The pasted image is on the server: its link is pasted into the item.
    ImageUploaded {
        item_id: String,
        image: Uploaded,
        /// Where the cursor was when the image was pasted.
        cursor: usize,
    },
    /// The pasted image did not reach the server: no link is pasted.
    ImageUploadFailed {
        item_id: String,
        /// Where the cursor was when the image was pasted.
        cursor: usize,
    },
    DragBeyondBounds {
        item_id: String,
    },
    ItemMouseEnter {
        item_id: String,
    },
    /// The mouse button was released during a drag selection.
    SelectionMouseUp,
    /// What an editor reports for the page names of a `[[ ]]`. None closes the popup, as
    /// when the editor goes.
    WikiQuery {
        item_id: String,
        context: Option<WikiLinkContext>,
    },
    /// ArrowUp, ArrowDown, Enter or Escape while the popup is open.
    WikiKey {
        key: String,
    },
    /// The page names the search the timer `timer_id` started found for a wiki link.
    WikiLinksSuggested {
        timer_id: u64,
        titles: Vec<String>,
    },
    /// The server changed the task state of the item `item_id`, saved under `target_id`.
    TaskCycled {
        item_id: String,
        target_id: String,
        updated: Box<Item>,
    },
    /// The server refused a change of the task state, or could not be reached.
    TaskCycleFailed,
    /// The server saved the collapsing or expanding of the item `before`.
    CollapseSaved {
        before: Box<Item>,
    },
    /// The server refused the collapsing or expanding of the item `before`.
    CollapseRefused {
        before: Box<Item>,
    },
    /// The server made an item a transclusion, or a plain item again.
    TransclusionChanged {
        item: Box<Item>,
    },
    /// The pause after typing into the item saved under `target` ended.
    AutoSaveFired {
        target: String,
        timer_id: u64,
    },
    /// A body is on its way to the server, with an open code fence closed.
    BodyShown {
        item_id: String,
        body: String,
    },
    /// The server saved the body `sent` and answered with the item.
    BodySaved {
        sent: String,
        item: Box<Item>,
    },
    /// The server wrote the batch that split the body of two blocks or more of the shown item
    /// `item_id` into items, as its edit ended (ADR 098).
    BlocksSplit {
        item_id: String,
        /// The first block, which the item written keeps, as it was sent.
        sent: String,
        /// The item written with the first block, the source of a transclusion root, as the
        /// server answered it.
        written: Vec<Item>,
        /// The items the later blocks became, in their order.
        made: Vec<Item>,
        /// The item the first of them goes after here. None when a transclusion shows them:
        /// the page that shows it is read again.
        after: Option<String>,
    },
    /// The server saved the source of the transclusion root `root_id`.
    RootParsed {
        root_id: String,
        source: Box<Item>,
    },
    /// A handler that kept the blur of an editor from ending an edit is done. `redraws` when
    /// the handler drew the focused item again (`ops::edit::begin_handover`).
    HandoverEnded {
        redraws: bool,
    },
    /// The item left with an arrow key is saved: the edit moves on to the next item.
    EditorSwitched {
        from_id: String,
        to_id: String,
        cursor: usize,
    },
    /// The save that ends the edit of an item is over: the item goes to view mode, unless an
    /// edit of it began after the save did. `since` is the number of the last time the Input
    /// mode was entered when the save began (ADR 120, 1). PROVISIONAL(ADR 120, since): the
    /// number of the save (decision 6) takes its place in the fourth step of ADR 120.
    EditorClosed {
        item_id: String,
        since: u64,
    },
    /// The server answered the making of the typed item `lost_id` that a page read again had
    /// lost: `made` is the new item, None when the server refused it (ADR 098).
    LostTypingMade {
        lost_id: String,
        made: Option<Box<Item>>,
    },
    /// The server answered a page that is read again.
    PageReplaced {
        page_id: String,
        loaded: Box<PageWithItems>,
        /// When the page was asked for
        asked_at: ops::file_reload::AskedAt,
    },
    /// The server answered a page that is read again for the indices of its items.
    IndicesRead {
        page_id: String,
        loaded: Box<PageWithItems>,
        /// When the page was asked for
        asked_at: ops::file_reload::AskedAt,
    },
    /// The shown page is to be read from the server again, e.g. after an undo did not
    /// reach the server.
    ReloadShownPage,
    /// Items were copied to the system clipboard; the app keeps both forms of the text.
    MarkdownCopied {
        flat_markdown: String,
        tree_markdown: String,
    },
    /// The server refused an indent or outdent of items of these pages.
    LevelShiftRefused {
        page_ids: HashSet<String>,
    },
    WikiPick {
        title: String,
    },
    /// Opens the wiki link or the tag at the cursor of an item. With no link there, the core
    /// answers with `Effect::Notice`.
    OpenLinkAt {
        item_id: String,
        cursor: usize,
    },
    ShiftSelect {
        item_id: String,
    },
    /// Deletes one item with everything under it, without selecting it first.
    DeleteItem {
        item_id: String,
    },
    Undo,
    Redo,
    PasteAsTransclusion {
        item_id: String,
    },
    RemoveTransclusion {
        item_id: String,
    },
    SendToStash {
        item_id: String,
    },
    /// The server sent an item to the stash: the heading and the items go to their place.
    Stashed {
        stashed: Box<Stashed>,
    },
    /// The stash did not reach the server: the typed text it was to carry is saved again.
    StashFailed {
        unsaved: Option<String>,
    },
    /// A key pressed while the relay holds keys for the next editor.
    KeyHeld(DeferredKey),
    /// The core has taken the key press numbered `pressed`: the bridge sends it right after the
    /// event of the key (`press_numbered`). The view shows the number, by which the shell knows
    /// that the core has taken the key, and stops giving keys to the core (ADR 104, decision 3).
    Pressed {
        pressed: u64,
    },
    /// The field of an editor that the core ordered focused took the keyboard (ADR 087). The
    /// core sends it itself when the shell answers the order, with the number of that order
    /// (`FocusOrder.number`): the shell's answer carries no number.
    EditorFocused {
        item_id: Option<String>,
        order: u64,
    },
    SelectionKey(SelectionKey),
    /// A key on the page, with nothing selected or edited, selects the item with its children
    /// (#1838).
    SelectItem {
        item_id: String,
    },
    SelectionClickOutside,
    OutlineScrolled {
        scrolled_from_top: bool,
        top_visible_index: usize,
        rendered_start: usize,
        rendered_end: usize,
    },
    ScrollToItemRequested {
        item_id: String,
    },
    /// A key scrolls the page, as PageDown does (#1836). The edit stays as it is.
    ScrollPage(crate::keys::PageScroll),

    // ---- pages and layout ----
    PageTitleSave {
        dir_path: String,
        file_name: String,
    },
    DemoteIndex,
    /// The clock of the shell says that today is `today`, `YYYY-MM-DD` (#796).
    DateChecked {
        today: String,
    },
    /// The date may have changed while the core could not look at the clock: the machine
    /// woke, or the system said that the day changed. The core looks at once (#796).
    DateMayHaveChanged,
    /// The clock says that today is `today`, looked at for [`Event::DateMayHaveChanged`].
    DateSeen {
        today: String,
    },
    /// The server answered the journal of `date`; `title` is the title of the window for it.
    JournalLoaded {
        date: String,
        title: String,
        loaded: Box<JournalPage>,
    },
    /// The server answered the journal before one that is shown; the load goes on until
    /// the outline holds `target_item_count` items.
    OlderJournalLoaded {
        /// The date of the journal shown when the load started.
        journal: String,
        weekly: bool,
        target_item_count: usize,
        name: String,
        items: Vec<Item>,
        transcluded_trees: Option<TranscludedTrees>,
    },
    /// The load of the older journals that fill the outline ended.
    PreviousJournalsLoaded {
        /// The date of the journal shown when the load started.
        journal: String,
    },
    /// The wait for the day an item moved to ended: the item is edited there.
    MovedItemShown {
        item_id: String,
    },
    /// The server knows the opened page under another path, e.g. a folder as its index page.
    PageRedirected {
        path: String,
    },
    /// The server answered whether the page of a URL in the history is there, when going
    /// back or forward to it.
    HistoryPageFound {
        url: String,
        found: bool,
        /// True when going forward, false when going back
        forward: bool,
        today: String,
    },
    /// The server answered the doc page of the path the screen opened; `created` when it
    /// made the page.
    PageLoaded {
        page: Page,
        created: bool,
    },
    /// The server answered whether the index page `page_id` has no pages under it.
    CanDemoteLoaded {
        page_id: String,
        can_demote: bool,
    },
    /// The server answered the items of a doc page.
    PageItemsLoaded {
        page_id: String,
        loaded: Box<PageWithItems>,
    },
    /// The server could not answer the doc page of a path, or its items.
    PageFailed {
        page_name: String,
    },
    /// The server could not answer the journal of a date.
    JournalFailed {
        date: String,
    },
    /// The server answered the backlinks of a doc page.
    BacklinksLoaded {
        page_id: String,
        entries: Vec<BacklinkEntry>,
    },
    /// The server saved the new title or folder of the shown page.
    TitleSaved {
        page: Page,
    },
    /// The server saved a property change of a doc page and answered with the page.
    PagePropertySaved {
        page: Page,
    },
    /// The server refused a property change of a doc page; `before` is what the page had.
    PagePropertyRefused {
        page_id: String,
        before: std::collections::BTreeMap<String, crate::model::PropertyValue>,
    },
    /// The server demoted the shown index page: the page opens under its new path.
    Demoted {
        path: String,
    },
    /// The switch of an atlas page: shows the page as its atlas, or as its outline again
    /// (ADR 093).
    ToggleAtlas,
    /// "Make this page an atlas" of the page menu: the page gets `atlas: true` and is drawn
    /// as an atlas at once (ADR 093).
    MakeAtlas,
    /// "Turn this atlas back into a page" of the page menu: the page loses `atlas` and is
    /// shown as its outline at once (ADR 093).
    TurnAtlasIntoPage,
    /// A card, a parent or a callout dropped on the atlas canvas: it is placed with its center
    /// there, the center of the character of a callout. A page card is named by its page; a
    /// link card, a plain card, a parent and a callout by its item.
    PlaceAtlasCard {
        card_id: String,
        x: f64,
        y: f64,
    },
    /// A card of the lists beside the canvas let go on the canvas at `x`, `y`. `grab_x` and
    /// `grab_y` are where the card was grabbed, as a part of its width and its height. The
    /// grabbed spot stays under the pointer, so the card goes where the dragged image is.
    DropAtlasCard {
        card_id: String,
        x: f64,
        y: f64,
        grab_x: f64,
        grab_y: f64,
        /// The card under the pointer while Ctrl is held: what is dropped becomes its sibling
        target_id: Option<String>,
        /// The item what is dropped goes under: the group under the pointer while Ctrl is
        /// held, or the card under it while Shift and Ctrl are
        parent_id: Option<String>,
    },
    /// The selected cards and callouts scaled with Ctrl and the wheel: each takes the scale. A
    /// card is named as `PlaceAtlasCard` names it, a callout by its item.
    ScaleAtlasCard {
        card_id: String,
        scale: f64,
    },
    /// A card resized by a handle of its selection: its center goes to `x`, `y` of the canvas,
    /// as `PlaceAtlasCard` places it, and it takes the size `width` by `height` on the canvas.
    /// It keeps its scale. A card is named as `PlaceAtlasCard` names it.
    ResizeAtlasCard {
        card_id: String,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    /// The group menu's "Edit": the Markdown written is the body of the item of the group,
    /// and the title lies along a side of its outline. An empty title takes it away.
    SetAtlasGroupTitle {
        group_id: String,
        side: String,
        title: String,
    },
    /// The canvas menu's "Add Callout": a callout with its character centered at the point
    /// and its bubble on a side of it. An empty text adds nothing.
    AddAtlasCallout {
        x: f64,
        y: f64,
        side: String,
        text: String,
    },
    /// The card menu's "Edit": the Markdown written is the body of the card's item. A page
    /// card is named by its page, a link card or a plain card by its item. `color` is the color
    /// picked in the dialog of a plain card, as `#RRGGBB`, which is written in the same batch;
    /// none, as for a card that is no plain card, leaves the color as it is.
    SetAtlasCardText {
        card_id: String,
        text: String,
        color: Option<String>,
    },
    /// The canvas menu's "Add Card": an item of level 1 at the end of the page, with its center
    /// at the point and the Markdown written as its body. An empty text adds nothing. `color`
    /// is the color picked in the dialog, as `#RRGGBB`, which a plain card takes; none leaves
    /// the card white.
    AddAtlasCard {
        x: f64,
        y: f64,
        text: String,
        color: Option<String>,
    },
    /// The "Delete Card" of a link card or a plain card: its item is deleted
    DeleteAtlasCard {
        item_id: String,
    },
    /// The callout menu's "Edit". An empty text takes the callout away.
    SetAtlasCallout {
        key: String,
        side: String,
        text: String,
    },
    /// The card menu's "Remove from Atlas": the card's bounds are removed, and its item stays.
    /// A page's card goes back to the pages; a link card or a plain card, named by its item,
    /// waits among what is not on the atlas.
    RemoveAtlasCard {
        card_id: String,
    },
    /// Cards dropped on another card with Ctrl held: they join the group of that card.
    GroupAtlasCards {
        card_ids: Vec<String>,
        target_id: String,
        /// Where each was let go on the canvas; the batch saves the places too
        places: Vec<crate::screens::atlas::AtlasPlace>,
    },
    /// Cards dragged out of the outline of their group with Ctrl held: they leave it.
    UngroupAtlasCards {
        card_ids: Vec<String>,
        places: Vec<crate::screens::atlas::AtlasPlace>,
    },
    /// Cards let go on the blob of a parent with Ctrl held, or on a card with Shift and Ctrl
    /// held: they go under that item, each among the items under it by where it lies
    /// (ADR 053). A callout or a group goes as a card does.
    MoveAtlasCards {
        card_ids: Vec<String>,
        parent_id: String,
        places: Vec<crate::screens::atlas::AtlasPlace>,
    },
    /// The server refused the new bounds of a card or a callout; `before` is what it had.
    AtlasBoundsRefused {
        item_id: String,
        before: Option<crate::model::PropertyValue>,
    },
    /// The server changed the outline of an atlas page and answered with its items.
    AtlasChanged {
        atlas_id: String,
        items: Vec<Item>,
    },
    /// The page menu: show the property rows of the doc page even while it has none.
    EditPageProperties,
    SetPageProperty {
        key: String,
        value_type: String,
        value: String,
    },
    DeletePageProperty {
        key: String,
    },
    /// The `×` of one tag of the list property `key`. The last tag takes the property with it.
    RemovePageTag {
        key: String,
        tag: String,
    },
    /// A tag of the list property `key` dragged onto `target`, to go before it or after it.
    MovePageTag {
        key: String,
        tag: String,
        target: String,
        after: bool,
    },
    /// Tags typed into the list property `key`, comma separated. The page may not have the
    /// property yet.
    AddPageTags {
        key: String,
        typed: String,
    },
    /// The "+" button; the search box text is used as the title when present.
    CreateNewPage {
        search_query: String,
    },
    DeleteCurrentPage,
    /// The server deleted the shown page.
    PageDeleted,
    NavigateToToday,
    /// A page is to be opened by its path, e.g. one just named in the header or the search.
    OpenPage {
        path: String,
    },
    /// The server answered the search the debounce timer `timer_id` started.
    SearchAnswered {
        timer_id: u64,
        query: String,
        results: Vec<SearchResult>,
    },
    /// The search the debounce timer `timer_id` started failed.
    SearchFailed {
        timer_id: u64,
    },
    /// The server answered the ten most recent doc pages.
    RecentPagesLoaded {
        pages: Vec<Page>,
    },
    /// The server could not answer the most recent doc pages.
    RecentPagesFailed,
    /// The server answered the pages of the directory the index list shows.
    IndexPagesLoaded {
        header: String,
        is_root: bool,
        /// The index page of the directory itself. Not named `index`: the Kotlin types
        /// cannot have a field of that name.
        folder: Page,
        pages: Vec<Page>,
    },
    /// The server could not answer the pages of the directory the index list shows.
    IndexPagesFailed,
    /// The wait before the next try to connect the event stream ended.
    SseReconnect,
    /// The Home button: the page set in the settings, or today
    NavigateHome,
    NavigateToRoot,
    /// Opens the index page of the folder of the tag pages.
    NavigateToTags,
    /// Opens a page by its path, from the sidebar or a link.
    GoToPage {
        path: String,
        open_in: crate::keys::OpenIn,
    },
    /// Opens the journal of a date: the page of its day, its week, its month or its year. The
    /// core names the page, so that every shell opens the same one (ADR 096).
    GoToJournalPage {
        /// `YYYY-MM-DD`
        date: String,
        unit: screens::calendar::JournalUnit,
        open_in: crate::keys::OpenIn,
    },
    JournalNav(JournalNav),
    /// The month calendar shows another month.
    CalendarNav(screens::calendar::CalendarNav),

    // ---- search ----
    SearchQueryChanged(String),
    SearchKey(SearchKey),
    SearchResultClicked {
        position: usize,
    },
    SearchDropdown(bool),

    // ---- sidebar ----
    /// The shell restored the per-directory sorts it had stored.
    IndexSortsRestored(HashMap<String, IndexSort>),
    /// How each page was last seen, by its id, as the shell kept it (ADR 093).
    SavedViewsRestored(HashMap<String, SavedView>),
    /// The user chose a sort for the directory the index list shows.
    SetIndexSort {
        dir: String,
        sort: IndexSort,
    },

    // ---- settings ----
    SetWeekNumbering(WeekNumbering),
    SetLogicalOutdent(bool),
    SetTagsDir(String),
    SetHomeLink(String),
    BrowseFolder,
    /// The settings form: define a user key of the given type. The body is the name the
    /// user types; the core adds the suffix of the type (ADR 047).
    AddPropertyDefinition {
        body: String,
        value_type: String,
    },
    DeletePropertyDefinition {
        key: String,
    },
    /// The server answered with its settings.
    ConfigLoaded {
        config: ServerConfig,
    },
    /// The server answered with the property definitions: when they are loaded, and after a
    /// change of them.
    PropertyDefinitionsLoaded {
        definitions: Vec<PropertyDefinition>,
    },
    /// The server accepted a new key and answered with the whole list.
    PropertyDefinitionAdded {
        definitions: Vec<PropertyDefinition>,
    },
    /// The server refused a change of the property definitions.
    PropertyDefinitionRefused {
        reason: String,
    },
    /// The server saved the tag directory and answered with the form it keeps.
    TagsDirSaved {
        tags_dir: String,
    },
    /// The server saved the page of the Home button and answered with the form it keeps.
    HomeLinkSaved {
        home_link: String,
    },
    /// A folder was chosen for the markdown files.
    MarkdownDirChosen {
        path: String,
    },

    // ---- links ----
    /// The user clicked a link in the text of an item, with the keys `held`. The core decides
    /// how it opens (ADR 083).
    LinkClicked {
        link: crate::rich_text::RichLink,
        held: crate::keys::Held,
    },
    /// Shows the folder of the page's markdown file in the file manager of the OS.
    OpenExportFolder {
        page_id: String,
    },

    // ---- from the shell's streams ----
    Sse(SseEvent),
}

pub fn done() -> Cmd {
    Command::done()
}

thread_local! {
    /// The calls of the model that `update` runs for. Every command is made in `update`, so the
    /// calls of its [`Api`] can wait where they leave the core (ADR 104), without each of the
    /// many places that make a command handing the model down.
    static CALLS: std::cell::RefCell<Option<Arc<Calls>>> = const { std::cell::RefCell::new(None) };
}

/// Runs an async operation with an [`Api`] handle.
pub fn run<F, Fut>(f: F) -> Cmd
where
    F: FnOnce(Api<Event>) -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    let calls = CALLS.with(|c| c.borrow().clone());
    Command::new(move |ctx| f(Api::new(ctx, calls)))
}

/// Makes the commands of `event` with the calls of `model` at hand for [`run`].
fn dispatch_with_calls(event: Event, model: &mut Model) -> Cmd {
    let before = CALLS.with(|c| c.replace(Some(model.calls.clone())));
    let event = ops::renamed_ids::read_renamed(event, &model.edits.renamed);
    let cmd = dispatch(event, model);
    CALLS.with(|c| c.replace(before));
    cmd
}

/// Stops a debounce timer that is still running and forgets it.
pub fn cancel_timer(timer_id: &mut u64) -> Cmd {
    if *timer_id == 0 {
        return done();
    }
    let id = std::mem::take(timer_id);
    Command::notify_shell(crate::effects::TimerOp::Cancel { id }).into()
}

pub fn log_error(message: impl fmt::Display) {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = message;
    }
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("[client-core] {message}");
}

// ---- Model ----

#[cfg_attr(feature = "facet_typegen", derive(facet::Facet), repr(C))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
pub enum ConnectionState {
    Connecting,
    Connected,
    #[default]
    Disconnected,
    Error,
}

impl ConnectionState {
    pub fn as_str(&self) -> &'static str {
        match self {
            ConnectionState::Connecting => "connecting",
            ConnectionState::Connected => "connected",
            ConnectionState::Disconnected => "disconnected",
            ConnectionState::Error => "error",
        }
    }
}

/// Typed text waiting for the auto-save.
#[derive(Debug, Clone)]
pub struct PendingSave {
    pub body: String,
    pub timer_id: u64,
}

/// The life of an edit, see `ops::edit`.
#[derive(Debug, Default)]
pub struct EditState {
    /// Shown item IDs whose body was typed into and not yet saved.
    pub dirty_item_ids: HashSet<String>,
    /// Handlers that save the edited item and choose the next edited item themselves;
    /// while above zero the blur of the editor is ignored.
    pub edit_handovers: u32,
    /// The handovers among them that draw the focused item again, as a move does: its editor
    /// blurs meanwhile. The other handovers leave an item, and keep only the blur of an item
    /// that is not focused from ending an edit.
    pub redraw_handovers: u32,
    /// Saved item id → typed text waiting for its timer.
    pub pending_saves: HashMap<String, PendingSave>,
    /// The new ids of the typed items that a page read again had lost, by their old ids
    /// (ADR 098). A command made before the new id came names the old one when it ends.
    pub renamed: HashMap<String, String>,
    /// The last number the shell gave the body of each item (ADR 104).
    pub told: HashMap<String, u64>,
}

#[derive(Debug, Default)]
pub struct JournalState {
    pub page_name: String,
    pub current_date: String,
    pub journal_type: Option<JournalType>,
    /// Date of the top visible item; shown in the journal header only.
    pub top_visible_date: String,
    pub page: Option<Page>,
    /// Names of the journals already appended to the outline.
    pub loaded_dates: HashSet<String>,
    /// True while older journals are being fetched; a second request is dropped.
    pub loading: bool,
    /// The item the URL fragment names, scrolled to once the journal loads.
    pub focus_item_id: Option<String>,
}

#[derive(Debug, Default)]
pub struct PageState {
    pub page_name: String,
    pub focus_item_id: Option<String>,
    pub page: Option<Page>,
    pub can_demote_index: bool,
    /// True once the menu opened the property rows; a page with properties shows them anyway.
    pub properties_open: bool,
    pub backlinks: Vec<BacklinkEntry>,
}

#[derive(Debug, Default)]
pub enum Screen {
    #[default]
    None,
    Journal(JournalState),
    Page(PageState),
    Settings,
}

#[derive(Debug, Default)]
pub struct SearchState {
    pub query: String,
    pub page_results: Vec<SearchResult>,
    pub item_results: Vec<SearchResult>,
    pub show_dropdown: bool,
    pub show_create_button: bool,
    pub selected_index: Option<usize>,
    pub searching: bool,
    pub timer_id: u64,
    /// The arrow keys and Enter pressed while the results still belong to an older query.
    /// They take effect, in order, once the answer to the query arrives.
    pub held_keys: Vec<SearchKey>,
}

#[derive(Debug, Default)]
pub struct WikiState {
    pub item_id: Option<String>,
    pub query: String,
    /// Where the cursor of the editor was, in characters, when it last told its text.
    pub cursor: usize,
    pub x: f64,
    pub y: f64,
    pub suggestions: Vec<String>,
    pub index: usize,
    pub timer_id: u64,
}

#[derive(Debug, Default)]
pub struct ConfigState {
    pub markdown_dir: String,
    pub week_numbering: WeekNumbering,
    pub logical_outdent: bool,
    /// Directory of the tag pages relative to the pages root, `tags/` style; empty for the root.
    pub tags_dir: String,
    /// The page the Home button opens, as the target of a wiki link; empty for today.
    pub home_link: String,
    pub property_definitions: Vec<PropertyDefinition>,
    /// Why the last definition was refused, shown under the settings form until the next try.
    pub definition_error: Option<String>,
    /// How many keys the server accepted from the settings form. The form is cleared when it
    /// grows.
    pub definitions_added: u32,
}

#[derive(Debug, Default)]
pub struct SidebarState {
    pub index_header: String,
    pub index_pages: Vec<Page>,
    /// The index page of the directory the index list shows, which is not in the list. None
    /// until the list arrived.
    pub index_page: Option<Page>,
    /// The id of the page whose children the index list shows. None for a page that is not
    /// in a folder.
    pub index_folder: Option<String>,
    /// Whether the index list of `index_folder` arrived.
    pub index_state: crate::view::LoadState,
    /// The sort of each directory's index list, by its header (`dir/` or `(root)/`).
    pub index_sorts: HashMap<String, IndexSort>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveDirection {
    Up,
    Down,
}

pub struct Model {
    pub state: OutlineState,
    pub undo: UndoStacks,
    pub key_relay: KeyRelay,
    /// The number of the last key press that the core took (ADR 104, decision 3). 0 while the
    /// shell numbers none.
    pub pressed: u64,
    pub edits: EditState,
    /// The calls to the server that wait for their answers.
    pub calls: Arc<Calls>,
    /// The images on their way to the server, whose links are pasted when they are there.
    pub image_uploads: Vec<ops::paste::ImageUpload>,
    /// Moves run one after another; see `ops::moves`.
    pub move_in_progress: bool,
    pub move_queue: VecDeque<(String, MoveDirection)>,
    /// The undos and redos pressed while an answer was on its way, in their order; see
    /// `ops::undo_replay::perform`.
    pub held_replays: VecDeque<ops::undo_replay::Direction>,
    /// The task cycles whose answers are on their way.
    pub task_cycles_awaited: u32,
    pub screen: Screen,
    pub current_page: Option<Page>,
    /// The name the core last gave to what is open; see `screens::navigate::set_title`.
    pub title: String,
    pub recent_pages: Vec<Page>,
    /// Whether the recent pages arrived. A reload keeps the pages it replaces.
    pub recent_pages_state: crate::view::LoadState,
    /// Whether the items of the page on screen arrived, which the headings are made from.
    pub headings_state: crate::view::LoadState,
    pub sidebar: SidebarState,
    /// How each page was last seen, by its id (ADR 093). The shell keeps them.
    pub saved_views: HashMap<String, SavedView>,
    pub search: SearchState,
    pub wiki: WikiState,
    /// The text of an editor that is no item, as the dialog of a text of an atlas.
    pub draft: Option<ops::draft::Draft>,
    pub config: ConfigState,
    pub connection: ConnectionState,
    /// The ID this client names itself with. The server sends it back with the changes this
    /// client made, so they are told apart from those of the other clients. Until the shell
    /// starts the core, this is an ID that no client has sent.
    pub client_id: ClientId,
    pub sse_reconnect_attempts: u32,
    pub scrolled_from_top: bool,
    /// The flat and tree markdown of the last copy, so a paste back keeps the structure.
    pub clipboard: Option<(String, String)>,
    /// The local date the shell last reported, `YYYY-MM-DD`.
    pub today: String,
    /// Whether the journal of today opens the new day when the date changes (#1307).
    pub opens_new_day: bool,
    /// The year and the month the calendar was moved to; None while it shows the month of
    /// today.
    pub calendar_month: Option<(i32, u32)>,
    /// The last wall-clock time the shell reported, in milliseconds.
    pub clock_ms: u64,
    pub next_timer_id: u64,
    pub undo_syncs: ops::undo_replay::UndoSyncs,
    pub history: screens::history::History,
    /// The focus of the app, and the edit that ended as the app lost it (#1829).
    pub app_focus: ops::app_focus::AppFocus,
}

impl Default for Model {
    fn default() -> Self {
        Model {
            state: OutlineState::default(),
            image_uploads: Vec::new(),
            undo: UndoStacks::default(),
            key_relay: KeyRelay::default(),
            pressed: 0,
            edits: EditState::default(),
            calls: Arc::default(),
            move_in_progress: false,
            move_queue: VecDeque::new(),
            held_replays: VecDeque::new(),
            task_cycles_awaited: 0,
            screen: Screen::None,
            current_page: None,
            title: String::new(),
            recent_pages: Vec::new(),
            recent_pages_state: crate::view::LoadState::Loading,
            headings_state: crate::view::LoadState::Loading,
            sidebar: SidebarState::default(),
            saved_views: HashMap::new(),
            search: SearchState::default(),
            wiki: WikiState::default(),
            draft: None,
            config: ConfigState::default(),
            connection: ConnectionState::Disconnected,
            client_id: ClientId::new(),
            sse_reconnect_attempts: 0,
            scrolled_from_top: false,
            clipboard: None,
            today: String::new(),
            opens_new_day: true,
            calendar_month: None,
            clock_ms: 0,
            next_timer_id: 1,
            undo_syncs: Default::default(),
            history: Default::default(),
            app_focus: Default::default(),
        }
    }
}

impl Model {
    pub fn next_timer_id(&mut self) -> u64 {
        let id = self.next_timer_id;
        self.next_timer_id += 1;
        id
    }

    /// The page the outline shows: the journal's own page or the doc page.
    pub fn shown_page_id(&self) -> Option<String> {
        match &self.screen {
            Screen::Journal(j) => j.page.as_ref().map(|p| p.id.clone()),
            Screen::Page(p) => p.page.as_ref().map(|p| p.id.clone()),
            _ => None,
        }
    }

    /// The item as the state has it now, as shown. Handlers that read the body or level
    /// start from this, because what the shell rendered lags behind fast typing.
    pub fn current_item(&self, item_id: &str) -> Option<ItemRef> {
        self.state
            .get_visible_item(item_id)
            .or_else(|| self.state.get_item_by_id(item_id))
    }

    /// A copy of the item as the state shows it, for a command that goes on after the
    /// state has changed.
    pub fn cloned_item(&self, item_id: &str) -> Option<Item> {
        self.current_item(item_id).map(|item| (*item).clone())
    }
}

// ---- The app ----

/// The app, whose rows give their bodies to the shell as `B` (ADR 042): the AST for the web
/// shell, and `RichText` for a native shell.
pub struct PetaApp<B> {
    /// What the outline showed last of each body.
    bodies: crate::body_model::Bodies<B>,
}

impl<B> Default for PetaApp<B> {
    fn default() -> Self {
        PetaApp {
            bodies: Default::default(),
        }
    }
}

impl<B: crate::body_model::BodyModel> App for PetaApp<B> {
    type Event = Event;
    type Model = Model;
    type ViewModel = crate::view::ViewModel<B>;
    type Effect = Effect;

    fn update(&self, event: Event, model: &mut Model) -> Cmd {
        let cmd = dispatch_with_calls(event, model);
        ops::edit::forget_told_of_hidden(model);
        let calls = model.calls.clone();
        Command::all([cmd, render::render()]).map_effect(move |effect| calls.count(effect))
    }

    fn view(&self, model: &Model) -> Self::ViewModel {
        crate::view::build(model, &self.bodies)
    }
}

fn dispatch(event: Event, model: &mut Model) -> Cmd {
    use Event::*;
    match event {
        Start {
            client_id,
            opens_new_day,
        } => {
            model.client_id = client_id;
            model.opens_new_day = opens_new_day;
            screens::start::start(model)
        }
        Route { route, today } => screens::route::route(model, route, today),
        Open { url, today } => screens::history::open(model, &url, today),
        Back { today } => screens::history::back(model, today),
        Forward { today } => screens::history::forward(model, today),
        HistoryPageFound {
            url,
            found,
            forward,
            today,
        } => screens::history::found(model, &url, found, forward, today),

        EditRequested { item_id, place } => {
            ops::outline_events::edit_requested(model, &item_id, place)
        }
        BodyChanged {
            item_id,
            body,
            now_ms,
            told,
        } => {
            model.clock_ms = now_ms;
            model.edits.told.insert(item_id.clone(), told);
            ops::outline_events::body_changed(model, &item_id, body)
        }
        Typed {
            item_id,
            body,
            cursor,
            now_ms,
            told,
        } => {
            model.clock_ms = now_ms;
            model.edits.told.insert(item_id.clone(), told);
            ops::paste::follow_the_cursor(model, &item_id, cursor);
            ops::outline_events::typed(model, &item_id, body, cursor)
        }
        EditFinished { item_id } => ops::edit::finish_edit(model, &item_id),
        EditorBlurred {
            item_id,
            cursor,
            app_focused,
        } => ops::app_focus::editor_blurred(model, &item_id, cursor, app_focused),
        AppLostFocus => ops::app_focus::lost(model),
        AppGotFocus => ops::app_focus::got(model),
        Closing => ops::edit::closing(model),
        EnterPressed {
            item_id,
            cursor,
            now_ms,
        } => {
            model.clock_ms = now_ms;
            ops::split::handle_enter(model, &item_id, cursor)
        }
        SplitDone {
            item_id,
            cursor_before,
            written,
            made,
            focus_id,
            places,
        } => ops::split::show_split(
            model,
            &item_id,
            cursor_before,
            *written,
            made,
            &focus_id,
            places,
        ),
        SplitSourceRead {
            item_id,
            body,
            cursor,
            pressed_at,
            unsaved,
            trees,
        } => ops::split::split_with_source(
            model, &item_id, &body, cursor, pressed_at, unsaved, trees,
        ),
        SplitPageReloaded {
            item_id,
            created_id,
            asked_at,
        } => ops::split::focus_after_split(model, &item_id, &created_id, asked_at),
        SplitFailed { item_id, unsaved } => ops::split::split_failed(model, &item_id, unsaved),
        BackspaceAtStart { item_id } => ops::merge::merge_into_previous(model, &item_id),
        DeleteAtEnd { item_id } => ops::merge::merge_next_into(model, &item_id),
        MergeAnswered {
            key,
            item_id,
            agreed,
        } => ops::merge::merge_answered(model, key, &item_id, agreed),
        Merged {
            key,
            item_id,
            merged,
            moved,
            made,
            after,
            focus,
            cursor,
        } => ops::merge::show_merged(
            model,
            key,
            &item_id,
            ops::merge::Joined {
                merged: *merged,
                moved,
                made,
                after,
                focus,
                cursor,
            },
        ),
        MergeFailed { unsaved } => ops::merge::merge_failed(model, &unsaved),
        NavigateUp { item_id, cursor } => {
            ops::outline_events::navigate(model, &item_id, cursor, -1)
        }
        NavigateDown { item_id, cursor } => {
            ops::outline_events::navigate(model, &item_id, cursor, 1)
        }
        Indent { item_id } => ops::level::indent(model, &item_id),
        Outdent { item_id } => ops::level::outdent(model, &item_id),
        Moved {
            moved,
            position,
            edited,
            label,
        } => ops::moves::show_moved(model, moved, &position, edited, label),
        SelectionDeleted { item_ids, created } => {
            ops::action::show_deleted(model, &item_ids, created)
        }
        MovedToDay { moved } => ops::moves::show_moved_to_day(model, moved),
        MovedInTransclusion { item_id, moved } => {
            ops::moves::show_moved_in_transclusion(model, item_id, moved)
        }
        MovePageReloaded { item_id, asked_at } => {
            ops::moves::focus_moved_at(model, item_id, asked_at)
        }
        MoveFailed { unsaved } => ops::moves::move_failed(model, unsaved.as_deref()),
        MoveDone { handover } => ops::moves::move_done(model, handover),
        MoveUp { item_id } => ops::moves::enqueue_move(model, &item_id, MoveDirection::Up),
        MoveDown { item_id } => ops::moves::enqueue_move(model, &item_id, MoveDirection::Down),
        TaskCycle { item_id } => ops::action::cycle_task(model, &item_id),
        CollapseToggle { item_id } => ops::action::toggle_collapsed(model, &item_id),
        SetCollapsed { item_id, collapsed } => {
            ops::action::set_collapsed(model, &item_id, collapsed)
        }
        ZoomStep { item_id, up } => ops::action::zoom_step(model, &item_id, up),
        ResetZoom { item_id } => ops::action::set_zoom(model, &item_id, 1.0),
        PasteText {
            item_id,
            text,
            html,
            cursor,
            raw,
        } => ops::paste::paste_text(model, &item_id, text, html, cursor, raw),
        Pasted {
            item_id,
            cursor_before,
            pasted,
        } => ops::paste::show_pasted(model, &item_id, cursor_before, pasted),
        PastedPageReloaded {
            cursor,
            fallback,
            asked_at,
        } => ops::paste::place_cursor_at(model, cursor, fallback, asked_at),
        PasteFailed { item_id, unsaved } => ops::paste::paste_failed(model, &item_id, unsaved),
        UndoSynced {
            sync,
            items,
            reparsed,
            recreated,
            created,
            names,
            split_off,
        } => {
            ops::undo_replay::show_split_off(model, &items, names, split_off);
            ops::undo_replay::show_synced(model, sync, items, reparsed, recreated, created)
        }
        PasteImage {
            item_id,
            file,
            cursor,
        } => ops::paste::paste_image(model, &item_id, file, cursor),
        ImageUploaded {
            item_id,
            image,
            cursor,
        } => ops::paste::link_image(model, &item_id, &image, cursor),
        ImageUploadFailed { item_id, cursor } => {
            ops::paste::take_upload_cursor(model, &item_id, cursor);
            done()
        }
        DragBeyondBounds { item_id } => {
            // Typed text is saved first, as for Shift with an arrow
            let save = ops::edit::finish_edit(model, &item_id);
            ops::steps::take(model, Trigger::StartDrag { item: item_id });
            save
        }
        ItemMouseEnter { item_id } => {
            ops::steps::take(model, Trigger::DragTo { item: item_id });
            done()
        }
        SelectionMouseUp => {
            ops::steps::take(model, Trigger::DragEnd);
            done()
        }
        WikiQuery { item_id, context } => ops::wiki::query(model, &item_id, context),
        WikiKey { key } => ops::wiki::key_nav(model, &key),
        WikiLinksSuggested { timer_id, titles } => {
            ops::wiki::show_suggestions(model, timer_id, titles)
        }
        TaskCycled {
            item_id,
            target_id,
            updated,
        } => ops::action::show_task_cycled(model, &item_id, &target_id, *updated),
        TaskCycleFailed => ops::action::task_cycle_failed(model),
        CollapseSaved { before } => ops::action::record_collapse(model, *before),
        CollapseRefused { before } => ops::action::put_collapse_back(model, *before),
        TransclusionChanged { item } => ops::action::show_transclusion_change(model, &item),
        ReloadShownPage => ops::file_reload::reload_shown_page(model),
        MarkdownCopied {
            flat_markdown,
            tree_markdown,
        } => {
            model.clipboard = Some((flat_markdown, tree_markdown));
            done()
        }
        LevelShiftRefused { page_ids } => ops::level::reload_after_refused_shift(model, page_ids),
        AutoSaveFired { target, timer_id } => ops::edit::auto_save(model, target, timer_id),
        BodyShown { item_id, body } => ops::edit::show_body(model, &item_id, body),
        BodySaved { sent, item } => ops::edit::show_saved_body(model, &sent, &item),
        RootParsed { root_id, source } => ops::edit::show_root_parsed(model, &root_id, *source),
        BlocksSplit {
            item_id,
            sent,
            written,
            made,
            after,
        } => ops::blocks::show_split(model, &item_id, &sent, written, made, after),
        HandoverEnded { redraws } => {
            ops::edit::end_handover(model, redraws);
            done()
        }
        EditorSwitched {
            from_id,
            to_id,
            cursor,
        } => ops::outline_events::switch_editor(model, &from_id, &to_id, cursor),
        EditorClosed { item_id, since } => {
            // A click, an arrow or an undo may have begun a new edit of the item while the save
            // was on its way: that edit is not the one the save ends. A renamed id was read
            // before (`renamed_ids::read_renamed`)
            if !model.state.entered_after(&item_id, since) {
                ops::steps::take(model, Trigger::Saved { item: item_id });
            }
            done()
        }
        LostTypingMade { lost_id, made } => {
            ops::file_reload::take_made_item(model, &lost_id, made.map(|m| *m))
        }
        PageReplaced {
            page_id,
            loaded,
            asked_at,
        } => ops::file_reload::show_replaced_page(model, &page_id, *loaded, asked_at),
        IndicesRead {
            page_id,
            loaded,
            asked_at,
        } => ops::file_reload::take_indices(model, &page_id, *loaded, asked_at),
        WikiPick { title } => ops::wiki::pick(model, &title),
        OpenLinkAt { item_id, cursor } => ops::wiki::open_link_at(model, &item_id, cursor),
        ShiftSelect { item_id } => {
            // Typed text is saved first: a move of the selected item would bring back the
            // text the server has (ADR 052)
            let save = ops::edit::finish_edit(model, &item_id);
            ops::steps::take(model, Trigger::StartFromEditor { item: item_id });
            save
        }
        DeleteItem { item_id } => ops::outline_events::delete_item(model, &item_id),
        Undo => ops::undo_replay::perform(model, ops::undo_replay::Direction::Undo),
        Redo => ops::undo_replay::perform(model, ops::undo_replay::Direction::Redo),
        PasteAsTransclusion { item_id } => ops::action::paste_as_transclusion(model, &item_id),
        RemoveTransclusion { item_id } => ops::action::remove_transclusion(model, &item_id),
        SendToStash { item_id } => ops::action::send_to_stash(model, &item_id),
        Stashed { stashed } => ops::action::show_stashed(model, *stashed),
        StashFailed { unsaved } => ops::action::stash_failed(model, unsaved.as_deref()),
        KeyHeld(key) => ops::edit::key_held(model, key),
        Pressed { pressed } => {
            model.pressed = model.pressed.max(pressed);
            done()
        }
        EditorFocused { item_id, order } => ops::edit::editor_focused(model, item_id, order),
        SelectionKey(key) => ops::outline_events::selection_key(model, key),
        SelectItem { item_id } => ops::outline_events::select_item(model, &item_id),
        SelectionClickOutside => {
            ops::steps::take(model, Trigger::ClickOutside);
            done()
        }
        OutlineScrolled {
            scrolled_from_top,
            top_visible_index,
            rendered_start,
            rendered_end,
        } => screens::journal::outline_scrolled(
            model,
            scrolled_from_top,
            top_visible_index,
            rendered_start,
            rendered_end,
        ),
        ScrollToItemRequested { item_id } => {
            Command::notify_shell(crate::effects::UiOp::ScrollToItem {
                item_id,
                smooth: true,
            })
            .into()
        }
        ScrollPage(scroll) => {
            Command::notify_shell(crate::effects::UiOp::ScrollPage(scroll)).into()
        }

        PageTitleSave {
            dir_path,
            file_name,
        } => screens::page::save_title(model, dir_path, file_name),
        DemoteIndex => screens::page::demote_index(model),
        Demoted { path } => screens::page::show_demoted(&path),
        DateChecked { today } => screens::day::checked(model, today),
        DateMayHaveChanged => screens::day::look(),
        DateSeen { today } => screens::day::seen(model, today),
        JournalLoaded {
            date,
            title,
            loaded,
        } => screens::journal::journal_loaded(model, date, title, *loaded),
        OlderJournalLoaded {
            journal,
            weekly,
            target_item_count,
            name,
            items,
            transcluded_trees,
        } => screens::journal::show_older_journal(
            model,
            &journal,
            weekly,
            target_item_count,
            screens::journal::OlderJournal {
                name,
                items,
                transcluded_trees,
            },
        ),
        PreviousJournalsLoaded { journal } => {
            screens::journal::previous_journals_loaded(model, &journal)
        }
        MovedItemShown { item_id } => screens::journal::edit_moved_item(model, &item_id),
        PageRedirected { path } => screens::history::replace_page(model, &path),
        PageLoaded { page, created } => screens::page::show_page(model, page, created),
        CanDemoteLoaded {
            page_id,
            can_demote,
        } => screens::page::show_can_demote(model, &page_id, can_demote),
        PageItemsLoaded { page_id, loaded } => {
            screens::page::show_page_items(model, &page_id, *loaded)
        }
        PageFailed { page_name } => screens::page::page_failed(model, &page_name),
        JournalFailed { date } => screens::journal::journal_failed(model, &date),
        BacklinksLoaded { page_id, entries } => {
            screens::page::show_backlinks(model, &page_id, entries)
        }
        TitleSaved { page } => screens::page::show_title_saved(model, page),
        PagePropertySaved { page } => screens::page::show_property_saved(model, page),
        PagePropertyRefused { page_id, before } => {
            screens::page::put_properties_back(model, &page_id, before)
        }
        ToggleAtlas => screens::page::toggle_atlas(model),
        MakeAtlas => screens::page::make_atlas(model),
        TurnAtlasIntoPage => screens::page::turn_atlas_into_page(model),
        PlaceAtlasCard { card_id, x, y } => screens::atlas::place_card(model, card_id, x, y),
        DropAtlasCard {
            card_id,
            x,
            y,
            grab_x,
            grab_y,
            target_id,
            parent_id,
        } => screens::atlas::drop_card(model, card_id, x, y, grab_x, grab_y, target_id, parent_id),
        ScaleAtlasCard { card_id, scale } => screens::atlas::scale_card(model, card_id, scale),
        ResizeAtlasCard {
            card_id,
            x,
            y,
            width,
            height,
        } => screens::atlas::resize_card(model, card_id, x, y, width, height),
        SetAtlasGroupTitle {
            group_id,
            side,
            title,
        } => screens::atlas::set_group_title(model, group_id, side, title),
        AddAtlasCallout { x, y, side, text } => {
            screens::atlas::add_callout(model, x, y, side, text)
        }
        SetAtlasCardText {
            card_id,
            text,
            color,
        } => screens::atlas::set_card_text(model, card_id, text, color),
        AddAtlasCard { x, y, text, color } => {
            screens::atlas::add_text_card(model, x, y, text, color)
        }
        DeleteAtlasCard { item_id } => screens::atlas::delete_card(model, item_id),
        SetAtlasCallout { key, side, text } => screens::atlas::set_callout(model, key, side, text),
        RemoveAtlasCard { card_id } => screens::atlas::remove_card(model, card_id),
        GroupAtlasCards {
            card_ids,
            target_id,
            places,
        } => screens::atlas::group_cards(model, card_ids, target_id, places),
        UngroupAtlasCards { card_ids, places } => {
            screens::atlas::ungroup_cards(model, card_ids, places)
        }
        MoveAtlasCards {
            card_ids,
            parent_id,
            places,
        } => screens::atlas::move_cards(model, card_ids, parent_id, places),
        AtlasBoundsRefused { item_id, before } => {
            screens::atlas::put_bounds_back(model, &item_id, before)
        }
        AtlasChanged { atlas_id, items } => screens::atlas::show_changed(model, &atlas_id, items),
        EditPageProperties => screens::page::edit_properties(model),
        SetPageProperty {
            key,
            value_type,
            value,
        } => screens::page::set_property(model, key, value_type, value),
        DeletePageProperty { key } => screens::page::delete_property(model, key),
        RemovePageTag { key, tag } => screens::page::remove_tag(model, key, &tag),
        MovePageTag {
            key,
            tag,
            target,
            after,
        } => screens::page::move_tag(model, key, &tag, &target, after),
        AddPageTags { key, typed } => screens::page::add_tags(model, key, &typed),
        CreateNewPage { search_query } => screens::layout::create_new_page(model, search_query),
        DeleteCurrentPage => screens::layout::delete_current_page(model),
        PageDeleted => screens::layout::show_page_deleted(),
        NavigateToToday => screens::navigate::to_url("/today", false),
        OpenPage { path } => screens::navigate::open_page(&path),
        SearchAnswered {
            timer_id,
            query,
            results,
        } => screens::search::show_results(model, timer_id, &query, results),
        SearchFailed { timer_id } => screens::search::search_failed(model, timer_id),
        RecentPagesLoaded { pages } => screens::sidebar::show_recent_pages(model, pages),
        RecentPagesFailed => screens::sidebar::recent_pages_failed(model),
        IndexPagesLoaded {
            header,
            is_root,
            folder,
            pages,
        } => screens::sidebar::show_index_pages(model, header, is_root, folder, pages),
        IndexPagesFailed => screens::sidebar::index_pages_failed(model),
        SseReconnect => screens::sse::connect(model),
        NavigateHome => screens::settings::navigate_home(model),
        NavigateToRoot => screens::navigate::open_page("index"),
        NavigateToTags => screens::navigate::open_page(&format!("{}index", model.config.tags_dir)),
        GoToPage { path, open_in } => {
            screens::navigate::open_url_in(screens::navigate::page_url(&path, None), open_in)
        }
        GoToJournalPage {
            date,
            unit,
            open_in,
        } => screens::calendar::open_journal(model, &date, unit, open_in),
        JournalNav(nav) => screens::journal::nav(model, nav),
        CalendarNav(nav) => screens::calendar::nav(model, nav),

        SearchQueryChanged(q) => screens::search::query_changed(model, q),
        SearchKey(key) => screens::search::key(model, key),
        SearchResultClicked { position } => screens::search::result_clicked(model, position),
        SearchDropdown(show) => {
            model.search.show_dropdown = show;
            done()
        }

        IndexSortsRestored(sorts) => {
            model.sidebar.index_sorts = sorts;
            done()
        }
        SavedViewsRestored(views) => {
            model.saved_views = views;
            done()
        }
        SetIndexSort { dir, sort } => {
            model.sidebar.index_sorts.insert(dir, sort);
            done()
        }

        SetWeekNumbering(value) => screens::settings::set_week_numbering(model, value),
        SetLogicalOutdent(value) => screens::settings::set_logical_outdent(model, value),
        SetTagsDir(value) => screens::settings::set_tags_dir(model, value),
        SetHomeLink(value) => screens::settings::set_home_link(model, value),
        BrowseFolder => screens::settings::browse_folder(model),
        AddPropertyDefinition { body, value_type } => {
            screens::settings::add_property_definition(model, body, value_type)
        }
        DeletePropertyDefinition { key } => {
            screens::settings::delete_property_definition(model, key)
        }
        ConfigLoaded { config } => screens::settings::show_config(model, config),
        PropertyDefinitionsLoaded { definitions } => {
            model.config.property_definitions = definitions;
            done()
        }
        PropertyDefinitionAdded { definitions } => {
            model.config.property_definitions = definitions;
            model.config.definitions_added += 1;
            done()
        }
        PropertyDefinitionRefused { reason } => {
            model.config.definition_error = Some(reason);
            done()
        }
        TagsDirSaved { tags_dir } => {
            model.config.tags_dir = tags_dir;
            done()
        }
        HomeLinkSaved { home_link } => {
            model.config.home_link = home_link;
            done()
        }
        MarkdownDirChosen { path } => {
            model.config.markdown_dir = path;
            done()
        }

        LinkClicked { link, held } => screens::navigate::link_clicked(link, held),
        OpenExportFolder { page_id } => run(move |api| async move {
            if let Err(e) = api.open_export_folder(&page_id).await {
                log_error(format!(
                    "Failed to open the export folder of {page_id}: {e}"
                ));
            }
        }),

        Sse(event) => screens::sse::on_event(model, event),
    }
}
