//! The calls to the server that wait for their answers, counted where they leave the core.
//!
//! The shell that closes waits for `Effect::Close`, and the core gives it once no call waits:
//! a call sent before `Event::Closing` may still save something (#1418). Every call counts, not
//! only the saves: the shells that end with their process waited for all of them before the core
//! did, and a call that only reads may be followed by one that writes.

use crate::effects::{ApiOp, Effect};
use crate::hold::{Hold, Turn};
use crux_core::RequestHandle;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};

/// The calls to the server that wait for their answers.
#[derive(Debug, Default)]
pub struct Calls {
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    waiting: usize,
    /// How many calls were answered so far.
    answered: u64,
    /// Who waits in [`Calls::idle`].
    wakers: Vec<Waker>,
    /// The calls that wait before they leave the core (ADR 104). They count as waiting.
    hold: Hold,
}

impl Calls {
    /// Counts the effect when it is a call to the server, until the shell answers it.
    pub fn count(self: &Arc<Self>, effect: Effect) -> Effect {
        let Effect::Api(mut request) = effect else {
            return effect;
        };
        self.state.lock().unwrap().waiting += 1;
        let calls = self.clone();
        let mut handle = std::mem::replace(&mut request.handle, RequestHandle::Never);
        request.handle = RequestHandle::Once(Box::new(move |output| {
            // The answer first: what waits for the call goes on before what waits for all
            // of them
            let _ = handle.resolve(output);
            calls.answered();
        }));
        Effect::Api(request)
    }

    fn answered(&self) {
        let mut state = self.state.lock().unwrap();
        Self::answer(&mut state);
    }

    fn answer(state: &mut State) {
        state.waiting -= 1;
        state.answered += 1;
        // Who waits looks again, also while other calls wait: it is simpler than telling
        // the last answer apart
        std::mem::take(&mut state.wakers)
            .into_iter()
            .for_each(Waker::wake);
    }

    /// The item `lost_id` of the page `page_id`, which has the items `item_ids`, waits for its
    /// new id: the calls for the page wait from now on. See [`crate::hold`].
    pub fn hold_page(
        &self,
        page_id: &str,
        item_ids: impl IntoIterator<Item = String>,
        lost_id: &str,
    ) {
        let mut state = self.state.lock().unwrap();
        state.hold.start(page_id, item_ids, lost_id);
    }

    /// The new id `made` of the item `lost_id` came, or None when the server refused to make
    /// it: the calls held for its page take the new id, or are dropped when they name the item.
    pub fn settle(&self, lost_id: &str, made: Option<&str>) {
        self.state.lock().unwrap().hold.settle(lost_id, made);
    }

    /// The call `op` as it leaves the core, once the calls held before it for its page left.
    /// None when it was dropped: it named an item that the server refused to make again.
    pub async fn admit(self: Arc<Self>, op: ApiOp) -> Option<ApiOp> {
        let ticket = {
            let mut state = self.state.lock().unwrap();
            match state.hold.take(op) {
                Ok(ticket) => {
                    state.waiting += 1;
                    ticket
                }
                Err(op) => return Some(op),
            }
        };
        std::future::poll_fn(move |cx| {
            let mut state = self.state.lock().unwrap();
            match state.hold.turn(ticket, cx.waker()) {
                Turn::Wait => Poll::Pending,
                Turn::Go(op) => {
                    // Who waits for idle is not woken: the call is counted again as it leaves
                    state.waiting -= 1;
                    Poll::Ready(Some(op))
                }
                Turn::Dropped => {
                    Self::answer(&mut state);
                    Poll::Ready(None)
                }
            }
        })
        .await
    }

    /// How many calls were answered so far. Who compares two of these knows whether an answer
    /// came in between.
    pub fn answered_so_far(&self) -> u64 {
        self.state.lock().unwrap().answered
    }

    /// Ends once no call waits for its answer.
    pub fn idle(self: &Arc<Self>) -> impl Future<Output = ()> + Send {
        let calls = self.clone();
        std::future::poll_fn(move |cx| {
            let mut state = calls.state.lock().unwrap();
            if state.waiting == 0 {
                return Poll::Ready(());
            }
            state.wakers.push(cx.waker().clone());
            Poll::Pending
        })
    }
}
