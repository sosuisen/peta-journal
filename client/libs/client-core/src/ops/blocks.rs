//! A body of two top-level blocks or more is more items (ADR 098). The core never sends such
//! a body: when the edit of an item ends, its first block stays in the item, and each later
//! block becomes a new item, in one batch. The server gives the new items their ids.

use crate::app::{Cmd, Event, Model};
use crate::effects::{Api, ApiResult};
use crate::file_body::split_into_blocks;
use crate::model::{BatchOpInput, Item, ItemPosition};
use crate::ops::edit::{save_target_id, show_saved_body, take_unsaved};
use crate::ops::file_reload::{read_again, read_again_if_out_of_place, reload_shown_page};
use crate::ops::split::host_page_of_transclusion;
use crate::outline::tree::place_of_split_off_items;
use crux_core::Command;

/// The batch that splits the body of an item into items, with what the answer needs.
pub struct BlockSplit {
    /// The item shown, whose edit ends.
    shown_id: String,
    /// The item written: the source of a transclusion root, else the shown item.
    target_id: String,
    /// The first block, which the item written keeps.
    first: String,
    /// The names of the new items in the batch, in their order.
    names: Vec<String>,
    /// The item the first new item goes after here.
    after: Option<String>,
    /// True when the new items go first among the open children of the shown item: they are
    /// below it, as its descendants.
    among_children: bool,
    ops: Vec<BatchOpInput>,
}

/// The split of `body`, the text left in the shown item `shown`. None for a body of one block
/// or none.
pub fn plan(model: &Model, shown: &Item, body: &str) -> Option<BlockSplit> {
    let (first, later) = first_and_later_blocks(body)?;
    let target_id = save_target_id(shown);
    let place = held_place_of(model, &target_id)?;
    let in_transclusion = !model.state.is_own_item(&target_id);
    let among_children = place.among_children && target_id == shown.id;
    let split_off = split_off(place, &later, &mut Names::default());
    let mut ops = vec![BatchOpInput::Update {
        id: target_id.clone(),
        body: Some(first.clone()),
        level: None,
        collapsed: None,
        task: None,
        properties: Default::default(),
        dropped_properties: Vec::new(),
    }];
    ops.extend(split_off.inserts);
    Some(BlockSplit {
        shown_id: shown.id.clone(),
        target_id: target_id.clone(),
        first,
        names: split_off.names,
        after: (!in_transclusion).then_some(split_off.after),
        among_children,
        ops,
    })
}

/// The first top-level block of a body, and the later ones. None for a body of one block or
/// none.
fn first_and_later_blocks(body: &str) -> Option<(String, Vec<String>)> {
    let mut blocks = split_into_blocks(body).into_iter();
    let first = blocks.next()?;
    let later: Vec<String> = blocks.collect();
    (!later.is_empty()).then_some((first, later))
}

/// The names of the new items of one batch: `$block2`, `$block3` and so on, so that the
/// first new item of a body is named after its second block.
pub(crate) struct Names {
    prefix: String,
    next: usize,
}

impl Default for Names {
    fn default() -> Self {
        Names::with_prefix("$block")
    }
}

impl Names {
    pub(crate) fn with_prefix(prefix: &str) -> Self {
        Names {
            prefix: prefix.into(),
            next: 2,
        }
    }

    /// The names of the batch of the sync `sync` of an undo or a redo: `$sync1-block2` and
    /// so on. The undo history holds them as the ids of the new items until the server
    /// answers, so they differ from sync to sync.
    fn of_sync(sync: u64) -> Self {
        Names::with_prefix(&format!("$sync{sync}-block"))
    }

    pub(crate) fn next(&mut self) -> String {
        let name = format!("{}{}", self.prefix, self.next);
        self.next += 1;
        name
    }
}

/// Where the items split off an item go: after the item `after`, at `level`, on its page.
pub(crate) struct Place {
    pub(crate) after: String,
    pub(crate) level: i32,
    pub(crate) page_id: String,
    /// True when they go first among the open children of the item.
    pub(crate) among_children: bool,
}

impl Place {
    /// Right below the item `after`, at `level`: the place when the order of its page is not
    /// held here.
    pub(crate) fn right_below(after: &str, level: i32, page_id: &str) -> Self {
        Place {
            after: after.into(),
            level,
            page_id: page_id.into(),
            among_children: false,
        }
    }
}

/// Where the items split off an item go (ADR 098), as the order held here of the items of its
/// page says: the own items, or the tree of the transclusion that shows it, which holds every
/// item below its source item. None for an item held in neither.
pub(crate) fn held_place_of(model: &Model, item_id: &str) -> Option<Place> {
    let own = (model.state.is_own_item(item_id)).then(|| model.state.items());
    let trees = model.state.transcluded_trees().values().map(Vec::as_slice);
    own.into_iter().chain(trees).find_map(|on_page| {
        let (after, level) = place_of_split_off_items(on_page, item_id)?;
        let item = on_page.iter().find(|i| i.id == item_id)?;
        Some(Place {
            after,
            level,
            page_id: item.page_id.clone(),
            among_children: level > item.level,
        })
    })
}

/// The new items that the later blocks of a body become.
struct SplitOff {
    /// The item the first of them goes after.
    after: String,
    inserts: Vec<BatchOpInput>,
    /// The names of the inserts, in their order.
    names: Vec<String>,
}

/// The inserts of the `later` blocks of a body, in their order, at `place`.
fn split_off(place: Place, later: &[String], names: &mut Names) -> SplitOff {
    let mut split_off = SplitOff {
        after: place.after.clone(),
        inserts: Vec::new(),
        names: Vec::new(),
    };
    let mut above = place.after;
    for block in later {
        let name = names.next();
        split_off.inserts.push(BatchOpInput::Insert {
            name: Some(name.clone()),
            page_id: place.page_id.clone(),
            position: ItemPosition::after(above),
            level: place.level,
            body: block.clone(),
            transclude_item_id: None,
            properties: Default::default(),
        });
        above = name.clone();
        split_off.names.push(name);
    }
    split_off
}

/// A body of two blocks or more that the batch of an undo or a redo split.
pub struct ReplaySplit {
    /// The item that keeps the first block.
    pub id: String,
    pub first: String,
    /// The new items of the later blocks, with their names in the batch as their ids, until
    /// the server answers.
    pub made: Vec<Item>,
    /// Whether the new items are shown here at once: those of a page that only a
    /// transclusion shows are not, as this page does not hold its order.
    pub shown: bool,
}

/// Splits the bodies of two blocks or more that the batch of the sync `sync` of an undo or a
/// redo writes: each item keeps its first block, here and in the batch, and the later blocks
/// become new items, inserted at the end of the batch, after everything the replay puts in
/// place. The new items of an own item are shown at once, below it.
///
/// An item that the replay makes again on a page that only a transclusion shows is not held
/// here, nor is the order of its page: its new items go right below it, at its level.
pub fn split_replayed_bodies(
    model: &mut Model,
    ops: &mut Vec<BatchOpInput>,
    sync: u64,
) -> Vec<ReplaySplit> {
    let mut names = Names::of_sync(sync);
    let mut inserts = Vec::new();
    let mut splits = Vec::new();
    for op in ops.iter_mut() {
        let (id, body, made_again) = match op {
            BatchOpInput::Update {
                id,
                body: Some(body),
                ..
            } => (id.clone(), body, None),
            BatchOpInput::Restore {
                id,
                body,
                level,
                page_id,
                ..
            } => {
                let place = Place::right_below(id, *level, page_id);
                (id.clone(), body, Some(place))
            }
            _ => continue,
        };
        let Some((first, later)) = first_and_later_blocks(body) else {
            continue;
        };
        let Some(place) = held_place_of(model, &id).or(made_again) else {
            continue;
        };
        let shown = model.state.is_own_item(&id);
        let mut above = place.after.clone();
        let split_off = split_off(place, &later, &mut names);
        let made: Vec<Item> = split_off.inserts.iter().filter_map(made_item).collect();
        for item in made.iter().filter(|_| shown) {
            model
                .state
                .add_item(item.clone(), &ItemPosition::after(above));
            above = item.id.clone();
        }
        inserts.extend(split_off.inserts);
        model.state.set_body(&id, &first);
        *body = first.clone();
        splits.push(ReplaySplit {
            id,
            first,
            made,
            shown,
        });
    }
    ops.extend(inserts);
    splits
}

/// The new item of an insert, with its name as its id.
fn made_item(insert: &BatchOpInput) -> Option<Item> {
    let BatchOpInput::Insert {
        name: Some(name),
        page_id,
        level,
        body,
        ..
    } = insert
    else {
        return None;
    };
    Some(Item {
        id: name.clone(),
        page_id: page_id.clone(),
        level: *level,
        body: body.clone(),
        ..Default::default()
    })
}

impl BlockSplit {
    /// Shows the first block in the item, and sends the batch. The answer goes on screen
    /// with [`Event::BlocksSplit`].
    pub async fn send(self, api: &Api<Event>) -> ApiResult<()> {
        self.send_made(api).await.map(|_| ())
    }

    /// [`BlockSplit::send`], which gives the ids of the new items.
    async fn send_made(self, api: &Api<Event>) -> ApiResult<Vec<String>> {
        show_body_of(api, &self.showing_ids(), &self.first);
        let batched = api.apply_batch(self.ops).await?;
        let made_ids: Vec<String> = (self.names.iter())
            .filter_map(|name| batched.names.get(name).cloned())
            .collect();
        let made = (made_ids.iter())
            .filter_map(|id| batched.items.iter().find(|item| &item.id == id))
            .cloned()
            .collect();
        let written = (batched.items.iter())
            .filter(|item| !made_ids.contains(&item.id))
            .cloned()
            .collect();
        api.send_event(Event::BlocksSplit {
            item_id: self.shown_id,
            sent: self.first,
            written,
            made,
            after: self.after,
        });
        Ok(made_ids)
    }

    /// The items that show the body: the item written, and the transclusion root shown, which
    /// shows the body of its source and holds a copy of it.
    fn showing_ids(&self) -> Vec<String> {
        let mut shown = vec![self.target_id.clone()];
        if self.shown_id != self.target_id {
            shown.push(self.shown_id.clone());
        }
        shown
    }
}

/// Shows `body` in the items `item_ids` at once.
fn show_body_of(api: &Api<Event>, item_ids: &[String], body: &str) {
    for item_id in item_ids {
        api.send_event(Event::BodyShown {
            item_id: item_id.clone(),
            body: body.to_string(),
        });
    }
}

/// The text typed into an item and not saved yet, which a move or a stash carries to the
/// server with what it does (ADR 011). A body of two top-level blocks or more is split first,
/// in a request of its own, as the end of the edit splits it (ADR 098).
pub struct Carried {
    body: Option<String>,
    split: Option<BlockSplit>,
}

/// Takes the typed text of `item` for a move or a stash, with the command that drops its
/// auto-save.
pub fn take_carried(model: &mut Model, item: &Item) -> (Carried, Cmd) {
    let (body, discard) = take_unsaved(model, item);
    let split = body.as_deref().and_then(|body| plan(model, item, body));
    (Carried { body, split }, discard)
}

/// What a move or a stash carries once the body is split.
pub struct Split {
    /// The body the request carries: none after a split, which saved it.
    pub body: Option<String>,
    /// The new items that went first among the open children of the item: its descendants
    /// now, which go with it. New items that are its siblings stay where they are.
    pub among_children: Vec<String>,
}

impl Carried {
    /// Sends the split of a body of two blocks or more, before the move or the stash. When
    /// the server refuses the split, the item shows the typed body again, as it was.
    pub async fn split_first(self, api: &Api<Event>) -> ApiResult<Split> {
        let Some(split) = self.split else {
            return Ok(Split {
                body: self.body,
                among_children: Vec::new(),
            });
        };
        let among_children = split.among_children;
        let showing = split.showing_ids();
        match split.send_made(api).await {
            Ok(made) => Ok(Split {
                body: None,
                among_children: if among_children { made } else { Vec::new() },
            }),
            Err(e) => {
                show_body_of(api, &showing, self.body.as_deref().unwrap_or_default());
                Err(e)
            }
        }
    }
}

/// The ids of a group of items to move, with the new items `made` right after the item
/// `item_id`, as the first of its children.
pub fn with_new_children(group_ids: Vec<String>, item_id: &str, made: Vec<String>) -> Vec<String> {
    let mut ids = group_ids;
    if let Some(at) = ids.iter().position(|id| id == item_id) {
        ids.splice(at + 1..at + 1, made);
    }
    ids
}

/// Shows what the server wrote for a split of a body: the item keeps the first block, and
/// the new items go below it. The split and the typing of the item are one undo entry: one
/// undo takes the new items back and gives the item the body it had before the typing.
///
/// New items that a transclusion shows are on the page of its source, whose order this page
/// does not hold: the page that shows them is read again.
pub fn show_split(
    model: &mut Model,
    item_id: &str,
    sent: &str,
    written: Vec<Item>,
    made: Vec<Item>,
    after: Option<String>,
) -> Cmd {
    let shown: Vec<Cmd> = (written.iter())
        .map(|item| show_saved_body(model, sent, item))
        .collect();
    let shown = Command::all(shown);
    // The typing of the item is recorded with the body as it was typed. It keeps the first
    // block, as the item does now: the later blocks are the new items, which the entry of the
    // split makes. A replay would split them off again, as items of their own
    model.undo.for_each_item(|held| {
        if held.id == item_id || written.iter().any(|item| item.id == held.id) {
            if let Some((first, _)) = first_and_later_blocks(&held.body) {
                held.body = first;
            }
        }
    });
    // One undo takes back the split with the typing of the item: the item gets back the body
    // it had before
    let is_typed = |id: &str| id == item_id || written.iter().any(|item| item.id == id);
    let typing = model.undo.take_typing(is_typed);
    model.undo.begin("blocks", None);
    if let Some((before, after)) = &typing {
        model.undo.push_update(before, after);
    }
    for new in &made {
        model.undo.push_create(new);
    }
    model.undo.commit(None, model.clock_ms);
    let Some(mut above) = after else {
        let read = match host_page_of_transclusion(model, item_id) {
            Some(page_id) => read_again(model, &page_id),
            None => reload_shown_page(model),
        };
        return Command::all([shown, read]);
    };
    let ids: Vec<String> = made.iter().map(|new| new.id.clone()).collect();
    for new in made {
        let id = new.id.clone();
        model.state.add_item(new, &ItemPosition::after(above));
        above = id;
    }
    let reread = read_again_if_out_of_place(model, &ids);
    Command::all([shown, reread])
}
