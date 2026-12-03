//! The clock that dates what the journal writes: the items, the pages, the property
//! definitions and the IDs.
//!
//! Two devices that sync take the newer of two dates, so the dates decide what stays. The app
//! around the core gives the clock (`CoreHost`). An app gives [`SystemClock`]. A test gives
//! [`SteppedClock`] and moves it on between two changes, where it had to wait for the system
//! clock before.
//!
//! The times of the files are not from this clock: the file system dates them.

use std::fmt::Debug;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

pub trait Clock: Debug + Send + Sync {
    /// The time now, in milliseconds since 1970 (UTC).
    fn now_millis(&self) -> i64;
}

/// The clock of the system.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_millis(&self) -> i64 {
        chrono::Utc::now().timestamp_millis()
    }
}

/// A clock that dates each change after the one before: it gives the time of the clock
/// under it, or one millisecond after the last time it gave, whichever is later. Two
/// changes to one item within one millisecond then still get dates in the order they were
/// made, as the item-by-item merge of two devices takes the newer date and takes the same
/// date with another content as an edit by hand (ADR 006).
#[derive(Debug)]
pub struct RisingClock {
    under: Arc<dyn Clock>,
    last: AtomicI64,
}

impl RisingClock {
    pub fn new(under: Arc<dyn Clock>) -> RisingClock {
        RisingClock {
            under,
            last: AtomicI64::new(i64::MIN),
        }
    }
}

impl Clock for RisingClock {
    fn now_millis(&self) -> i64 {
        let now = self.under.now_millis();
        let rise = |last: i64| Some(now.max(last.saturating_add(1)));
        let last = self
            .last
            .try_update(Ordering::SeqCst, Ordering::SeqCst, rise)
            .unwrap_or_else(|last| last);
        rise(last).unwrap_or(now)
    }
}

/// The clock of the system, moved ahead by what a test adds. It never stands still, so a
/// date it gives is not before the date of a file written earlier. A stopped one stands at
/// one time and moves only by what a test adds, as when changes come within one millisecond.
#[derive(Debug, Default)]
pub struct SteppedClock {
    ahead: AtomicI64,
    stopped_at: Option<i64>,
}

impl SteppedClock {
    /// A clock that stands at the time of the system now until a test moves it on.
    pub fn stopped() -> SteppedClock {
        SteppedClock::stopped_at(SystemClock.now_millis())
    }

    /// A clock that stands at the time given, in milliseconds since 1970 (UTC), until a test
    /// moves it on.
    pub fn stopped_at(millis: i64) -> SteppedClock {
        SteppedClock {
            ahead: AtomicI64::new(0),
            stopped_at: Some(millis),
        }
    }

    /// Moves the clock ahead by the milliseconds given, as time that passed.
    pub fn advance(&self, millis: i64) {
        self.ahead.fetch_add(millis, Ordering::SeqCst);
    }
}

impl Clock for SteppedClock {
    fn now_millis(&self) -> i64 {
        let base = self.stopped_at.unwrap_or_else(|| SystemClock.now_millis());
        base + self.ahead.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 進めた時計は、進めた分だけシステムの時計より先の時刻を返す。
    #[test]
    fn a_stepped_clock_is_ahead_of_the_system_clock_by_what_was_added() {
        let clock = SteppedClock::default();
        let before = SystemClock.now_millis();
        assert!(clock.now_millis() >= before);

        clock.advance(60_000);
        clock.advance(40_000);

        let now = clock.now_millis();
        assert!(now >= before + 100_000, "{now} {before}");
        assert!(now <= SystemClock.now_millis() + 100_000);
    }

    // 下の時計が止まっていても、日付は呼ぶたびに1ミリ秒ずつ進む。
    #[test]
    fn a_rising_clock_gives_a_later_date_each_time_under_a_stopped_clock() {
        let under = Arc::new(SteppedClock::stopped());
        let clock = RisingClock::new(under.clone());
        let start = under.now_millis();

        let dates: Vec<i64> = (0..3).map(|_| clock.now_millis()).collect();

        assert_eq!(dates, [start, start + 1, start + 2]);
    }

    // 下の時計が先へ進めば、その時刻をそのまま返す。戻っても、前より後の日付を返す。
    #[test]
    fn a_rising_clock_follows_the_clock_under_it_and_never_goes_back() {
        let under = Arc::new(SteppedClock::stopped());
        let clock = RisingClock::new(under.clone());
        let start = clock.now_millis();

        under.advance(100);
        let ahead = clock.now_millis();
        under.advance(-1_000);
        let after_going_back = clock.now_millis();

        assert_eq!(ahead, start + 100);
        assert_eq!(after_going_back, start + 101);
    }

    // 時刻を決めて止めた時計は、その時刻を返す。
    #[test]
    fn a_clock_stopped_at_a_time_gives_that_time() {
        let clock = SteppedClock::stopped_at(1_000);

        clock.advance(5);

        assert_eq!(clock.now_millis(), 1_005);
    }

    // 止めた時計は、進めるまで同じ時刻を返し、進めた分だけ先へ行く。
    #[test]
    fn a_stopped_clock_stands_still_until_it_is_moved_on() {
        let clock = SteppedClock::stopped();
        let first = clock.now_millis();
        std::thread::sleep(std::time::Duration::from_millis(3));
        assert_eq!(clock.now_millis(), first);

        clock.advance(5);

        assert_eq!(clock.now_millis(), first + 5);
    }
}
