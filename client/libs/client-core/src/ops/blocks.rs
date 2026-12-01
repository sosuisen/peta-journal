//! A body of two top-level blocks or more is more items (ADR 098). The core never sends such
//! a body: when the edit of an item ends, its first block stays in the item, and each later
//! block becomes a new item, in one batch. The server gives the new items their ids.

use crate::app::{Cmd, Event, Model};
use crate::effects::{Api, ApiResult};
use crate::file_body::split_into_blocks;
use crate::model::{BatchOpInput, Item, ItemPosition};
use crate::ops::edit::{save_target_id, show_saved_body};
use crate::outline::tree::place_of_split_off_items;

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
    ops: Vec<BatchOpInput>,
}

/// The split of `body`, the text left in the shown item `shown`. None for a body of one block
/// or none.
pub fn plan(model: &Model, shown: &Item, body: &str) -> Option<BlockSplit> {
    let blocks = split_into_blocks(body);
    let (first, rest) = blocks.split_first().filter(|(_, rest)| !rest.is_empty())?;
    let target_id = save_target_id(shown);
    let target = model.cloned_item(&target_id)?;
    let (after, level) = place_of_split_off_items(model.state.items(), &target_id)?;
    let mut ops = vec![BatchOpInput::Update {
        id: target_id.clone(),
        body: Some(first.clone()),
        level: None,
        collapsed: None,
        task: None,
        properties: Default::default(),
        dropped_properties: Vec::new(),
    }];
    let mut names = Vec::new();
    let mut above = after.clone();
    for (at, block) in rest.iter().enumerate() {
        let name = format!("$block{}", at + 2);
        ops.push(BatchOpInput::Insert {
            name: Some(name.clone()),
            page_id: target.page_id.clone(),
            position: ItemPosition::after(above),
            level,
            body: block.clone(),
            transclude_item_id: None,
            properties: Default::default(),
        });
        above = name.clone();
        names.push(name);
    }
    Some(BlockSplit {
        shown_id: shown.id.clone(),
        target_id: target_id.clone(),
        first: first.clone(),
        names,
        after: Some(after),
        ops,
    })
}

impl BlockSplit {
    /// Shows the first block in the item, and sends the batch. The answer goes on screen
    /// with [`Event::BlocksSplit`].
    pub async fn send(self, api: &Api<Event>) -> ApiResult<()> {
        api.send_event(Event::BodyShown {
            item_id: self.target_id.clone(),
            body: self.first.clone(),
        });
        let batched = api.apply_batch(self.ops).await?;
        let written = |id: &str| batched.items.iter().find(|item| item.id == id).cloned();
        let made = (self.names.iter())
            .filter_map(|name| batched.names.get(name))
            .filter_map(|id| written(id))
            .collect();
        let Some(item) = written(&self.target_id) else {
            return Ok(());
        };
        api.send_event(Event::BlocksSplit {
            item_id: self.shown_id,
            sent: self.first,
            item: Box::new(item),
            made,
            after: self.after,
        });
        Ok(())
    }
}

/// Shows what the server wrote for a split of a body: the item keeps the first block, and
/// the new items go below it. The split is one undo entry, which takes the new items back.
/// It holds no update of the item: an undo that put the whole body back would have to split
/// it again before it sends it.
pub fn show_split(
    model: &mut Model,
    _item_id: &str,
    sent: &str,
    item: Item,
    made: Vec<Item>,
    after: Option<String>,
) -> Cmd {
    let shown = show_saved_body(model, sent, &item);
    model.undo.begin("blocks", None);
    for new in &made {
        model.undo.push_create(new);
    }
    model.undo.commit(None, model.clock_ms);
    if let Some(mut above) = after {
        for new in made {
            let id = new.id.clone();
            model.state.add_item(new, &ItemPosition::after(above));
            above = id;
        }
    }
    shown
}
