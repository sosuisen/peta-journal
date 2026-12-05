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
use std::time::Duration;

pub trait Clock: Debug + Send + Sync {
    /// The time now, in milliseconds since 1970 (UTC).
    fn now_millis(&self) -> i64;
}

/// A time to wait, measured by a clock given: the clock of the device in an app, and a clock
/// that a test moves on in a test. A clock of the system that was set ahead makes a wait
/// shorter. One that was set back starts the wait again from the time it went back to: the
/// wait does not also last for the time the clock went back, an hour or more.
#[derive(Debug, Clone)]
pub struct Wait {
    clock: Arc<dyn Clock>,
    time: Duration,
}

impl Wait {
    pub fn new(clock: Arc<dyn Clock>, time: Duration) -> Wait {
        Wait { clock, time }
    }

    /// The time now by the clock of the wait, to keep as the start of a wait.
    pub fn now(&self) -> i64 {
        self.clock.now_millis()
    }

    /// Whether the time to wait has passed since the start given, a time `now` gave. When the
    /// clock went back before the start, the start moves back to now.
    pub fn is_over(&self, since: &mut i64) -> bool {
        let now = self.now();
        if now < *since {
            *since = now;
            return false;
        }
        u128::try_from(now - *since).is_ok_and(|passed| passed >= self.time.as_millis())
    }
}

/// The clock of the system.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    #[allow(
        clippy::disallowed_methods,
        reason = "the real clock: the one place that reads the time of the system"
    )]
    fn now_millis(&self) -> i64 {
        chrono::Utc::now().timestamp_millis()
    }
}

/// A clock that dates each change after the one before: it gives the time of the clock
/// under it, or one millisecond after the last time it gave or the latest date it was shown
/// (`sees`), whichever is later. Two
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

/// How far past the clock under it a rising clock follows a date it is shown, in
/// milliseconds (ADR 105).
pub const RISE_LIMIT_MILLIS: i64 = 10 * 60 * 1000;

impl RisingClock {
    /// The latest date the clock follows when it is shown one.
    pub fn latest_followed(&self) -> i64 {
        self.under.now_millis().saturating_add(RISE_LIMIT_MILLIS)
    }

    /// The time of the clock under it: the time of the device as its user reads it, which
    /// the dates the clock gives may be ahead of.
    pub fn under_millis(&self) -> i64 {
        self.under.now_millis()
    }

    /// The latest date the clock gave or followed. A later date in the data of this device
    /// is no date of its own: a clock too far ahead to follow gave it.
    pub fn latest_given(&self) -> i64 {
        self.last.load(Ordering::SeqCst)
    }

    /// Shows the clock a date read from the data of another device: the dates it gives from
    /// now on are after that date. What this device changes after it took in the change of
    /// another device is then the newer of the two, also when its own clock is behind. A
    /// date later than `latest_followed` is ignored, so that one clock far ahead does not move
    /// the dates of every device that reads its data.
    pub fn sees(&self, date: i64) {
        if date <= self.latest_followed() {
            self.last.fetch_max(date, Ordering::SeqCst);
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

    // 待ちは、待つ時間がちょうど過ぎたときに終わる。
    #[test]
    fn a_wait_is_over_once_its_time_has_passed_by_its_clock() {
        let clock = Arc::new(SteppedClock::stopped_at(1_000));
        let wait = Wait::new(clock.clone(), Duration::from_millis(300));
        let mut since = wait.now();
        assert_eq!(since, 1_000);

        clock.advance(299);
        assert!(!wait.is_over(&mut since));
        clock.advance(1);
        assert!(wait.is_over(&mut since));
        clock.advance(1);
        assert!(wait.is_over(&mut since));
    }

    // 時計が戻ったときは、待ちは終わらない。待つ時間が0でも同じである。
    #[test]
    fn a_wait_is_not_over_when_the_clock_went_back() {
        let clock = Arc::new(SteppedClock::stopped_at(1_000));
        clock.advance(-1);

        assert!(!Wait::new(clock.clone(), Duration::from_millis(1)).is_over(&mut 1_000));
        assert!(!Wait::new(clock, Duration::ZERO).is_over(&mut 1_000));
    }

    // 待つ間に時計が大きく戻ると、待ちは戻った時刻から数え直す。戻った分まで待たない。
    #[test]
    fn a_wait_starts_again_from_the_time_the_clock_went_back_to() {
        let clock = Arc::new(SteppedClock::stopped_at(10_000_000));
        let wait = Wait::new(clock.clone(), Duration::from_millis(300));
        let mut since = wait.now();

        clock.advance(-3_600_000);
        assert!(!wait.is_over(&mut since));
        clock.advance(300);

        assert!(wait.is_over(&mut since));
    }

    // 待つ時間が0のときは、すぐ終わる。
    #[test]
    fn a_wait_of_no_time_is_over_at_once() {
        let wait = Wait::new(Arc::new(SteppedClock::stopped_at(1_000)), Duration::ZERO);

        assert!(wait.is_over(&mut wait.now()));
    }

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

    // 読んだ日付を見せた時計は、下の時計が遅れていても、その日付より後の日付を返す。
    #[test]
    fn a_rising_clock_gives_dates_after_a_date_it_saw() {
        let under = Arc::new(SteppedClock::stopped_at(1_000));
        let clock = RisingClock::new(under);

        clock.sees(300_000);

        assert_eq!(clock.now_millis(), 300_001);
        assert_eq!(clock.now_millis(), 300_002);
    }

    // 前に返した日付より前の日付を見せても、時計は戻らない。
    #[test]
    fn a_rising_clock_does_not_go_back_to_an_earlier_date_it_saw() {
        let under = Arc::new(SteppedClock::stopped_at(1_000));
        let clock = RisingClock::new(under);
        clock.sees(300_000);

        clock.sees(200_000);
        clock.sees(500);

        assert_eq!(clock.now_millis(), 300_001);
    }

    // 下の時計が見せた日付を過ぎれば、下の時計の時刻をそのまま返す。
    #[test]
    fn a_rising_clock_follows_the_clock_under_it_again_once_it_passed_the_date_it_saw() {
        let under = Arc::new(SteppedClock::stopped_at(1_000));
        let clock = RisingClock::new(under.clone());
        clock.sees(300_000);

        under.advance(400_000);

        assert_eq!(clock.now_millis(), 401_000);
    }

    // 下の時計の今から10分ちょうどまでの日付は、見せると覚える。
    #[test]
    fn a_rising_clock_follows_a_date_up_to_ten_minutes_after_the_clock_under_it() {
        let under = Arc::new(SteppedClock::stopped_at(1_000));
        let clock = RisingClock::new(under);

        clock.sees(1_000 + RISE_LIMIT_MILLIS);

        assert_eq!(RISE_LIMIT_MILLIS, 600_000);
        assert_eq!(clock.now_millis(), 601_001);
    }

    // 下の時計の今から10分より後の日付は、見せても無視する。10分までは上がらない。
    #[test]
    fn a_rising_clock_ignores_a_date_more_than_ten_minutes_after_the_clock_under_it() {
        let under = Arc::new(SteppedClock::stopped_at(1_000));
        let clock = RisingClock::new(under);

        clock.sees(1_000 + RISE_LIMIT_MILLIS + 1);
        clock.sees(i64::MAX);

        assert_eq!(clock.now_millis(), 1_000);
    }

    // 無視した日付も、下の時計が進んで10分以内になれば、見せると覚える。
    #[test]
    fn a_rising_clock_follows_a_date_it_ignored_once_the_clock_under_it_came_near() {
        let under = Arc::new(SteppedClock::stopped_at(1_000));
        let clock = RisingClock::new(under.clone());
        clock.sees(700_000);
        assert_eq!(clock.now_millis(), 1_000);

        under.advance(99_000);
        clock.sees(700_000);

        assert_eq!(clock.now_millis(), 700_001);
    }

    // 上限は下の時計の今から数える。覚えている日付からは数えない。
    #[test]
    fn the_limit_counts_from_the_clock_under_it_and_not_from_the_date_it_saw() {
        let under = Arc::new(SteppedClock::stopped_at(1_000));
        let clock = RisingClock::new(under);
        clock.sees(600_000);

        clock.sees(700_000);

        assert_eq!(clock.now_millis(), 600_001);
    }

    // 上限までの、いちばん後の日付は、下の時計の今の10分後である。
    #[test]
    fn the_latest_date_a_rising_clock_follows_is_ten_minutes_after_the_clock_under_it() {
        let under = Arc::new(SteppedClock::stopped_at(1_000));
        let clock = RisingClock::new(under.clone());

        assert_eq!(clock.latest_followed(), 601_000);
        under.advance(5);
        assert_eq!(clock.latest_followed(), 601_005);
    }

    // 上がる時計は、返した日付と従った日付のうち、いちばん後のものを覚えている。無視した日付は覚えない。
    #[test]
    fn a_rising_clock_remembers_the_latest_date_it_gave_or_followed() {
        let under = Arc::new(SteppedClock::stopped_at(1_000));
        let clock = RisingClock::new(under.clone());

        assert_eq!(clock.now_millis(), 1_000);
        assert_eq!(clock.latest_given(), 1_000);
        clock.sees(5_000);
        assert_eq!(clock.latest_given(), 5_000);
        clock.sees(1_000 + RISE_LIMIT_MILLIS + 1);
        assert_eq!(clock.latest_given(), 5_000);
    }

    // 上がる時計は、下の時計の時刻も答える。先の日付に従ったあとも、それは下の時計のままである。
    #[test]
    fn a_rising_clock_tells_the_time_of_the_clock_under_it() {
        let under = Arc::new(SteppedClock::stopped_at(1_000));
        let clock = RisingClock::new(under.clone());
        clock.sees(5_000);

        assert_eq!(clock.under_millis(), 1_000);
        under.advance(5);
        assert_eq!(clock.under_millis(), 1_005);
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
