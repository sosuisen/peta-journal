//! The calls to the server that wait for their answers, counted where they leave the core.
//!
//! The shell that closes waits for `Effect::Close`, and the core gives it once no call waits:
//! a call sent before `Event::Closing` may still save something (#1418). Every call counts, not
//! only the saves: the shells that end with their process waited for all of them before the core
//! did, and a call that only reads may be followed by one that writes.

use crate::effects::Effect;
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
        state.waiting -= 1;
        state.answered += 1;
        // Who waits looks again, also while other calls wait: it is simpler than telling
        // the last answer apart
        let wakers = std::mem::take(&mut state.wakers);
        drop(state);
        wakers.into_iter().for_each(Waker::wake);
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
