//! How the mtime that device A gave a file looks when it reaches device B (premise 7, the
//! "mtimeの判定" of ADR 114, decision 6). No clock offset is used: classes 1 and 1' compare
//! the value A set with the value B read, and class 2 compares B's mtime with B's own clock.

use std::fmt;

/// A unit that a file system or the cloud storage may round a mtime to. NTFS keeps 100
/// nanoseconds; ext4 and APFS keep nanoseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Ns100,
    Us,
    Ms,
    S,
}

impl Unit {
    const FINEST_FIRST: [Unit; 4] = [Unit::Ns100, Unit::Us, Unit::Ms, Unit::S];

    fn nanos(self) -> i64 {
        match self {
            Unit::Ns100 => 100,
            Unit::Us => 1_000,
            Unit::Ms => 1_000_000,
            Unit::S => 1_000_000_000,
        }
    }
}

/// How a rounded mtime was rounded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    Truncated,
    HalfUp,
    /// Both give the same value, so this one write cannot tell them apart.
    Either,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MtimeClass {
    /// 1. The time that A set, to the nanosecond.
    Same,
    /// 1'. The time that A set, rounded to a unit.
    Rounded(Unit, How),
    /// 2. The time the file reached B.
    Arrival,
    /// 3. None of them: perhaps a time that Dropbox chose.
    Other,
}

/// How far before and after the first sight on B a mtime counts as the arrival time: Dropbox
/// writes the file before the notification or the scan of the agent sees it.
const ARRIVAL_BEFORE_NS: i64 = 5_000_000_000;
const ARRIVAL_AFTER_NS: i64 = 1_000_000_000;

/// The class of the mtime `read` on B of a file whose mtime A `set`. `first_seen_ms` is when
/// the agent of B first saw that version, on the clock of B, if it saw it.
pub fn classify(set: i64, read: i64, first_seen_ms: Option<i64>) -> MtimeClass {
    if read == set {
        return MtimeClass::Same;
    }
    for unit in Unit::FINEST_FIRST {
        let n = unit.nanos();
        let truncated = set.div_euclid(n) * n;
        let half_up = (set + n / 2).div_euclid(n) * n;
        match (read == truncated, read == half_up) {
            (true, true) => return MtimeClass::Rounded(unit, How::Either),
            (true, false) => return MtimeClass::Rounded(unit, How::Truncated),
            (false, true) => return MtimeClass::Rounded(unit, How::HalfUp),
            (false, false) => {}
        }
    }
    if let Some(seen) = first_seen_ms.and_then(|ms| ms.checked_mul(1_000_000))
        && (seen.saturating_sub(ARRIVAL_BEFORE_NS)..=seen.saturating_add(ARRIVAL_AFTER_NS))
            .contains(&read)
    {
        return MtimeClass::Arrival;
    }
    MtimeClass::Other
}

impl fmt::Display for MtimeClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MtimeClass::Same => write!(f, "1 same"),
            MtimeClass::Rounded(unit, how) => {
                let unit = match unit {
                    Unit::Ns100 => "100ns",
                    Unit::Us => "us",
                    Unit::Ms => "ms",
                    Unit::S => "s",
                };
                let how = match how {
                    How::Truncated => "truncated",
                    How::HalfUp => "half-up",
                    How::Either => "truncated or half-up",
                };
                write!(f, "1' {unit} ({how})")
            }
            MtimeClass::Arrival => write!(f, "2 arrival"),
            MtimeClass::Other => write!(f, "3 other"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SET: i64 = 978_307_200_123_456_789;
    // The time B first saw the version, in milliseconds, far from SET
    const SEEN_MS: i64 = 1_796_000_000_000;

    // ナノ秒まで同じなら、「1. 同じ時刻」である。
    #[test]
    fn the_same_nanoseconds_are_the_same_time() {
        assert_eq!(classify(SET, SET, Some(SEEN_MS)), MtimeClass::Same);
    }

    // 100ナノ秒、マイクロ秒、ミリ秒、秒で切り捨てた値は、その単位で切り捨てた「1'」である。
    #[test]
    fn a_value_cut_to_a_unit_is_truncated_to_that_unit() {
        let set = 978_307_200_987_654_987;
        assert_eq!(
            classify(set, 978_307_200_987_654_900, Some(SEEN_MS)),
            MtimeClass::Rounded(Unit::Ns100, How::Truncated)
        );
        assert_eq!(
            classify(set, 978_307_200_987_654_000, Some(SEEN_MS)),
            MtimeClass::Rounded(Unit::Us, How::Truncated)
        );
        assert_eq!(
            classify(set, 978_307_200_987_000_000, Some(SEEN_MS)),
            MtimeClass::Rounded(Unit::Ms, How::Truncated)
        );
        assert_eq!(
            classify(set, 978_307_200_000_000_000, Some(SEEN_MS)),
            MtimeClass::Rounded(Unit::S, How::Truncated)
        );
    }

    // 四捨五入した値は、その単位で四捨五入した「1'」である。
    #[test]
    fn a_value_rounded_half_up_is_rounded_to_that_unit() {
        let set = 978_307_200_987_654_987;
        assert_eq!(
            classify(set, 978_307_200_987_655_000, Some(SEEN_MS)),
            MtimeClass::Rounded(Unit::Ns100, How::HalfUp)
        );
        assert_eq!(
            classify(set, 978_307_200_988_000_000, Some(SEEN_MS)),
            MtimeClass::Rounded(Unit::Ms, How::HalfUp)
        );
        assert_eq!(
            classify(set, 978_307_201_000_000_000, Some(SEEN_MS)),
            MtimeClass::Rounded(Unit::S, How::HalfUp)
        );
    }

    // 切り捨てと四捨五入が同じ値になるときは、どちらか分からないと記録する（S12とS13で見分ける）。
    #[test]
    fn a_value_that_both_ways_give_is_either() {
        assert_eq!(
            classify(SET, 978_307_200_123_000_000, Some(SEEN_MS)),
            MtimeClass::Rounded(Unit::Ms, How::Either)
        );
    }

    // 初めて見た時刻の5秒前から1秒後までなら、「2. 端末Bに届いた時刻」である。
    #[test]
    fn a_value_near_the_first_sight_is_the_arrival_time() {
        let seen_ns = SEEN_MS * 1_000_000;
        assert_eq!(
            classify(SET, seen_ns - 5_000_000_000, Some(SEEN_MS)),
            MtimeClass::Arrival
        );
        assert_eq!(
            classify(SET, seen_ns + 1_000_000_000, Some(SEEN_MS)),
            MtimeClass::Arrival
        );
        assert_eq!(
            classify(SET, seen_ns - 5_000_000_001, Some(SEEN_MS)),
            MtimeClass::Other
        );
        assert_eq!(
            classify(SET, seen_ns + 1_000_000_001, Some(SEEN_MS)),
            MtimeClass::Other
        );
    }

    // 1か1'に当てはまれば、2の幅に入っていても、1か1'とする。
    #[test]
    fn the_set_time_wins_over_the_arrival_time() {
        let seen_ms = SET / 1_000_000;
        assert_eq!(classify(SET, SET, Some(seen_ms)), MtimeClass::Same);
    }

    // どれでもなければ、「3. Dropboxが定めた時刻の疑い」である。
    #[test]
    fn anything_else_is_other() {
        assert_eq!(
            classify(SET, SET + 7_000_000_000, Some(SEEN_MS)),
            MtimeClass::Other
        );
    }

    // 届いた時刻を見ていなければ、2には当てはめない。
    #[test]
    fn without_an_arrival_time_it_is_not_arrival() {
        assert_eq!(classify(SET, SET + 7_000_000_000, None), MtimeClass::Other);
        assert_eq!(classify(SET, 0, None), MtimeClass::Other);
    }

    // 判定は、結果の表に載せる短い言葉になる。
    #[test]
    fn a_class_reads_as_a_short_label() {
        assert_eq!(MtimeClass::Same.to_string(), "1 same");
        assert_eq!(
            MtimeClass::Rounded(Unit::Ms, How::Either).to_string(),
            "1' ms (truncated or half-up)"
        );
        assert_eq!(
            MtimeClass::Rounded(Unit::Ns100, How::Truncated).to_string(),
            "1' 100ns (truncated)"
        );
        assert_eq!(MtimeClass::Arrival.to_string(), "2 arrival");
        assert_eq!(MtimeClass::Other.to_string(), "3 other");
    }
}
