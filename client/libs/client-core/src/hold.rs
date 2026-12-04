//! The requests to the server that wait while an item of their page waits for a new id
//! (ADR 104, decision 4).
//!
//! The server makes again, under a new id, an item that a reading of its page lost while it was
//! typed into (ADR 098). Until the new id comes, the server has no item of the old id. Every
//! request for that page waits here, before it leaves the core, and not only the requests that
//! name the item: a reading of the page that went ahead of a held save would answer with the old
//! body. When the new id comes, the held requests take it in their fields and go in their order.
//! When the server refuses to make the item, the held requests that name it are dropped.

use crate::effects::ApiOp;
use crate::model::{BatchOpInput, ItemPosition};
use std::collections::{HashSet, VecDeque};
use std::task::Waker;

/// What happens to a held request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Wait,
    Send,
    Drop,
}

/// The pages whose requests wait, and the requests themselves in the order they came.
#[derive(Debug, Default)]
pub struct Hold {
    pages: Vec<HeldPage>,
    queue: VecDeque<Held>,
    next_ticket: u64,
}

#[derive(Debug)]
struct HeldPage {
    page_id: String,
    /// The ids of the items of the page. A request that names one of them is for the page.
    item_ids: HashSet<String>,
    /// The items of the page that wait for their new ids.
    lost_ids: HashSet<String>,
}

#[derive(Debug)]
struct Held {
    ticket: u64,
    page_id: String,
    op: ApiOp,
    verdict: Verdict,
    waker: Option<Waker>,
}

/// What a held request may do now.
pub enum Turn {
    /// It waits; it has not reached the head of its page, or its page still waits.
    Wait,
    /// It goes to the server as this.
    Go(ApiOp),
    /// It is dropped.
    Dropped,
}

impl Hold {
    /// The item `lost_id` of the page `page_id`, which has the items `item_ids`, waits for its
    /// new id: the requests for the page wait from now on.
    pub fn start(
        &mut self,
        page_id: &str,
        item_ids: impl IntoIterator<Item = String>,
        lost_id: &str,
    ) {
        let at = match self.pages.iter().position(|p| p.page_id == page_id) {
            Some(at) => at,
            None => {
                self.pages.push(HeldPage {
                    page_id: page_id.to_string(),
                    item_ids: HashSet::new(),
                    lost_ids: HashSet::new(),
                });
                self.pages.len() - 1
            }
        };
        let page = &mut self.pages[at];
        page.item_ids.extend(item_ids);
        page.lost_ids.insert(lost_id.to_string());
    }

    /// The request `op` is to leave the core: the ticket it waits with, or the request back
    /// when it goes at once.
    pub fn take(&mut self, mut op: ApiOp) -> Result<u64, ApiOp> {
        let Some(page_id) = self.page_of(&mut op) else {
            return Err(op);
        };
        let waits = self
            .pages
            .iter()
            .any(|p| p.page_id == page_id && !p.lost_ids.is_empty());
        let ahead = self.queue.iter().any(|h| h.page_id == page_id);
        if !waits && !ahead {
            return Err(op);
        }
        self.next_ticket += 1;
        let ticket = self.next_ticket;
        self.queue.push_back(Held {
            ticket,
            page_id,
            op,
            verdict: if waits { Verdict::Wait } else { Verdict::Send },
            waker: None,
        });
        Ok(ticket)
    }

    /// The turn of the held request `ticket`. A request goes, or is dropped, only after the
    /// requests of its page that came before it: they leave in the order they came. Who waits
    /// is woken by `waker` when its turn may have come.
    pub fn turn(&mut self, ticket: u64, waker: &Waker) -> Turn {
        let Some(at) = self.queue.iter().position(|h| h.ticket == ticket) else {
            return Turn::Dropped;
        };
        let page_id = &self.queue[at].page_id;
        let first = !self.queue.iter().take(at).any(|h| &h.page_id == page_id);
        if !first || self.queue[at].verdict == Verdict::Wait {
            self.queue[at].waker = Some(waker.clone());
            return Turn::Wait;
        }
        let held = self.queue.remove(at).expect("the position was found above");
        self.wake_head_of(&held.page_id);
        self.forget_settled_pages();
        match held.verdict {
            Verdict::Drop => Turn::Dropped,
            _ => Turn::Go(held.op),
        }
    }

    /// The server answered the making of the item `lost_id` again with the id `made`, or
    /// refused it with None. The held requests take the new id, or are dropped when they name
    /// the item; when no item of the page waits any more, they go in their order.
    pub fn settle(&mut self, lost_id: &str, made: Option<&str>) {
        let Some(page) = self.pages.iter_mut().find(|p| p.lost_ids.contains(lost_id)) else {
            return;
        };
        page.lost_ids.remove(lost_id);
        if let Some(made) = made {
            page.item_ids.insert(made.to_string());
        }
        let page_id = page.page_id.clone();
        let released = page.lost_ids.is_empty();
        for held in self.queue.iter_mut().filter(|h| h.page_id == page_id) {
            let named = ids_of(&mut held.op).into_iter().any(|id| id == lost_id);
            match made {
                Some(made) => rename(&mut held.op, lost_id, made),
                None if named => held.verdict = Verdict::Drop,
                None => {}
            }
            if released && held.verdict == Verdict::Wait {
                held.verdict = Verdict::Send;
            }
        }
        self.wake_head_of(&page_id);
        self.forget_settled_pages();
    }

    /// Forgets the pages whose items have their ids and whose calls all left: a call that
    /// comes while the held calls leave goes behind them.
    fn forget_settled_pages(&mut self) {
        let queue = &self.queue;
        self.pages
            .retain(|p| !p.lost_ids.is_empty() || queue.iter().any(|h| h.page_id == p.page_id));
    }

    fn wake_head_of(&mut self, page_id: &str) {
        if let Some(head) = self.queue.iter_mut().find(|h| h.page_id == page_id) {
            if let Some(waker) = head.waker.take() {
                waker.wake();
            }
        }
    }

    /// The held page that the request `op` is for: the page it names, or the page of an item
    /// it names.
    fn page_of(&self, op: &mut ApiOp) -> Option<String> {
        let ids = ids_of(op);
        self.pages
            .iter()
            .find(|p| {
                ids.iter()
                    .any(|id| **id == p.page_id || p.item_ids.contains(id.as_str()))
            })
            .map(|p| p.page_id.clone())
    }
}

/// Puts `made` in place of `lost_id` in the fields of `op` that hold an id. The bodies are left
/// as they are: a link in a body is the person's text (ADR 104).
fn rename(op: &mut ApiOp, lost_id: &str, made: &str) {
    for id in ids_of(op) {
        if id == lost_id {
            *id = made.to_string();
        }
    }
}

/// The fields of `op` that hold the id of an item or of a page.
fn ids_of(op: &mut ApiOp) -> Vec<&mut String> {
    let mut ids = Vec::new();
    match op {
        ApiOp::GetPageById { page_id }
        | ApiOp::DeletePage { page_id }
        | ApiOp::UpdatePage { page_id, .. }
        | ApiOp::DemotePage { page_id, .. }
        | ApiOp::UpsertPageProperty { page_id, .. }
        | ApiOp::DeletePageProperty { page_id, .. }
        | ApiOp::GetBacklinks { page_id }
        | ApiOp::OpenExportFolder { page_id }
        | ApiOp::GetChildPages { parent_id: page_id } => ids.push(page_id),
        ApiOp::UpdateItem { item_id, .. }
        | ApiOp::PasteText { item_id, .. }
        | ApiOp::StashItem { item_id, .. }
        | ApiOp::CycleTask { item_id }
        | ApiOp::UpsertItemProperty { item_id, .. }
        | ApiOp::DeleteItemProperty { item_id, .. }
        | ApiOp::RemoveTransclusion { item_id } => ids.push(item_id),
        ApiOp::ShiftItemLevels { item_ids, .. }
        | ApiOp::DeleteItems { item_ids }
        | ApiOp::ExportTreeMarkdown { item_ids }
        | ApiOp::TranscludedItems { item_ids } => ids.extend(item_ids.iter_mut()),
        ApiOp::MoveItemsToJournal {
            item_ids, position, ..
        } => {
            ids.extend(item_ids.iter_mut());
            ids.extend(position_id(position));
        }
        ApiOp::CreateItem {
            page_id,
            position,
            id,
            ..
        } => {
            ids.push(page_id);
            ids.extend(position_id(position));
            ids.extend(id.as_mut());
        }
        ApiOp::MoveItems {
            item_ids,
            target_page_id,
            position,
            ..
        } => {
            ids.extend(item_ids.iter_mut());
            ids.push(target_page_id);
            ids.extend(position_id(position));
        }
        ApiOp::MergeItems {
            item_id, into_id, ..
        } => {
            ids.push(item_id);
            ids.push(into_id);
        }
        ApiOp::SplitItem {
            item_id, root_id, ..
        } => {
            ids.push(item_id);
            ids.extend(root_id.as_mut());
        }
        ApiOp::SetTransclusion {
            item_id,
            source_item_id,
        } => {
            ids.push(item_id);
            ids.push(source_item_id);
        }
        ApiOp::ApplyBatch { ops } => {
            for op in ops {
                batch_ids(op, &mut ids);
            }
        }
        ApiOp::GetMostRecentJournalBefore { .. }
        | ApiOp::GetMostRecentWeeklyJournalBefore { .. }
        | ApiOp::GetOrCreateJournal { .. }
        | ApiOp::GetOrCreateDoc { .. }
        | ApiOp::FindPage { .. }
        | ApiOp::SearchCombined { .. }
        | ApiOp::SearchPageNames { .. }
        | ApiOp::GetRecentPages { .. }
        | ApiOp::GetConfig
        | ApiOp::GetPropertyDefinitions
        | ApiOp::AddPropertyDefinition { .. }
        | ApiOp::DeletePropertyDefinition { .. }
        | ApiOp::UpdateConfig { .. }
        | ApiOp::BrowseFolder
        | ApiOp::AnswerConfirm { .. }
        | ApiOp::UploadAsset { .. } => {}
    }
    ids
}

fn batch_ids<'a>(op: &'a mut BatchOpInput, ids: &mut Vec<&'a mut String>) {
    match op {
        BatchOpInput::Create {
            id,
            page_id,
            position,
            transclude_item_id,
            ..
        }
        | BatchOpInput::Restore {
            id,
            page_id,
            position,
            transclude_item_id,
            ..
        } => {
            ids.push(id);
            ids.push(page_id);
            ids.extend(position_id(position));
            ids.extend(transclude_item_id.as_mut());
        }
        BatchOpInput::Insert {
            page_id,
            position,
            transclude_item_id,
            ..
        } => {
            ids.push(page_id);
            ids.extend(position_id(position));
            ids.extend(transclude_item_id.as_mut());
        }
        BatchOpInput::Update { id, .. } | BatchOpInput::Delete { id } => ids.push(id),
        BatchOpInput::Move {
            ids: moved,
            page_id,
            position,
        } => {
            ids.extend(moved.iter_mut());
            ids.push(page_id);
            ids.extend(position_id(position));
        }
    }
}

fn position_id(position: &mut ItemPosition) -> Option<&mut String> {
    match position {
        ItemPosition::After(id) => Some(id),
        ItemPosition::First | ItemPosition::Last => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page "p" with the items "a" and "b", of which "b" waits for its new id.
    fn held() -> Hold {
        let mut hold = Hold::default();
        hold.start("p", ["a".to_string(), "b".to_string()], "b");
        hold
    }

    fn update(id: &str) -> ApiOp {
        ApiOp::UpdateItem {
            item_id: id.into(),
            body: Some("x".into()),
            level: None,
            collapsed: None,
        }
    }

    fn delete_in_batch(id: &str) -> ApiOp {
        ApiOp::ApplyBatch {
            ops: vec![BatchOpInput::Delete { id: id.into() }],
        }
    }

    fn create_after(page: &str, id: &str) -> ApiOp {
        ApiOp::CreateItem {
            page_id: page.into(),
            position: ItemPosition::after(id),
            level: 1,
            body: String::new(),
            id: None,
        }
    }

    /// The turn of the call `ticket`.
    fn turn(hold: &mut Hold, ticket: u64) -> Turn {
        hold.turn(ticket, Waker::noop())
    }

    fn gone(turn: Turn) -> Option<ApiOp> {
        match turn {
            Turn::Go(op) => Some(op),
            Turn::Wait | Turn::Dropped => None,
        }
    }

    // ほかのページの項目への要求は、待たずに出る。
    #[test]
    fn a_call_for_another_page_goes_at_once() {
        let mut hold = held();

        assert!(hold.take(update("z")).is_err());
    }

    // ページの項目をまとめて変える要求も、項目のあとに作る要求も、ページへの要求として待つ。
    #[test]
    fn a_batch_and_a_making_after_an_item_of_the_page_wait() {
        let mut hold = held();

        assert!(hold.take(delete_in_batch("a")).is_ok());
        assert!(hold.take(create_after("other", "a")).is_ok());
    }

    // 新しいidが届くと、待たせた要求の、まとめた操作の中と位置の中のidも、新しいidになる。
    #[test]
    fn the_new_id_takes_the_place_of_the_old_one_in_a_batch_and_in_a_position() {
        let mut hold = held();
        let batch = hold.take(delete_in_batch("b")).unwrap();
        let create = hold.take(create_after("p", "b")).unwrap();

        hold.settle("b", Some("b2"));

        assert_eq!(gone(turn(&mut hold, batch)), Some(delete_in_batch("b2")));
        assert_eq!(gone(turn(&mut hold, create)), Some(create_after("p", "b2")));
    }

    // 待たせた要求は、同じページの先の要求が出るまで出ない。
    #[test]
    fn a_held_call_waits_for_the_calls_of_its_page_before_it() {
        let mut hold = held();
        let first = hold.take(update("a")).unwrap();
        let second = hold.take(update("b")).unwrap();
        hold.settle("b", Some("b2"));

        assert!(matches!(turn(&mut hold, second), Turn::Wait));
        assert_eq!(gone(turn(&mut hold, first)), Some(update("a")));
        assert_eq!(gone(turn(&mut hold, second)), Some(update("b2")));
    }

    // 同じページで2つの項目が新しいidを待つときは、両方が届くまで待つ。
    #[test]
    fn calls_wait_until_every_item_of_the_page_has_its_new_id() {
        let mut hold = held();
        hold.start("p", [], "a");
        let call = hold.take(update("a")).unwrap();

        hold.settle("b", Some("b2"));
        assert!(matches!(turn(&mut hold, call), Turn::Wait));

        hold.settle("a", Some("a2"));
        assert_eq!(gone(turn(&mut hold, call)), Some(update("a2")));
    }

    // 待たせた要求がすべて出たら、ページはもう待たない。
    #[test]
    fn the_page_waits_no_more_once_its_calls_left() {
        let mut hold = held();
        let call = hold.take(update("a")).unwrap();
        hold.settle("b", Some("b2"));
        turn(&mut hold, call);

        assert!(hold.take(update("a")).is_err());
    }

    // 待たせた要求が出きる前に来た要求は、そのあとに並ぶ。
    #[test]
    fn a_call_that_comes_while_the_held_calls_leave_goes_behind_them() {
        let mut hold = held();
        let first = hold.take(update("a")).unwrap();
        hold.settle("b", Some("b2"));

        let late = hold.take(update("a")).unwrap();

        assert!(matches!(turn(&mut hold, late), Turn::Wait));
        assert!(gone(turn(&mut hold, first)).is_some());
        assert!(gone(turn(&mut hold, late)).is_some());
    }

    // 新しいidを待つほかのページがあっても、待ち終えたページの要求は、それを待たない。
    #[test]
    fn the_calls_of_a_settled_page_do_not_wait_for_another_page() {
        let mut hold = held();
        hold.start("q", ["c".to_string()], "c");
        let first = hold.take(update("a")).unwrap();
        hold.settle("b", Some("b2"));
        let late = hold.take(update("a")).unwrap();

        turn(&mut hold, first);

        assert!(gone(turn(&mut hold, late)).is_some());
    }

    // ほかのページの要求が出ても、新しいidを待つページは待ち続ける。
    #[test]
    fn a_page_that_waits_keeps_waiting_when_the_calls_of_another_page_leave() {
        let mut hold = held();
        hold.start("q", ["c".to_string()], "c");
        let call = hold.take(update("a")).unwrap();
        hold.settle("b", Some("b2"));

        turn(&mut hold, call);

        assert!(hold.take(update("c")).is_ok());
    }

    // 作成が断られたら、その項目のidを含む要求は捨てられ、ほかの要求は出る。
    #[test]
    fn a_refusal_drops_the_calls_that_name_the_item() {
        let mut hold = held();
        let named = hold.take(update("b")).unwrap();
        let other = hold.take(update("a")).unwrap();

        hold.settle("b", None);

        assert!(matches!(turn(&mut hold, named), Turn::Dropped));
        assert_eq!(gone(turn(&mut hold, other)), Some(update("a")));
    }
}
