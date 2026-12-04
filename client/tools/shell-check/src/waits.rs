//! The check that the screen tests of a shell wait on time only where its rules allow it
//! (issue 1602). A test that waits a fixed time is slow on a fast machine and fails on a slow
//! one; it should wait until the screen is in the state it expects.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use serde::Deserialize;

use crate::s2::Language;

/// A group of the waits that a shell allows, with the reason they share.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Allowed {
    /// Why the tests wait on time here, in one line.
    pub reason: String,
    /// How many waits each file holds for this reason, by its path from the root of the
    /// repository.
    pub waits: BTreeMap<PathBuf, usize>,
}

/// What the check found in one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// The file waits on time more often than the rules allow.
    More {
        file: PathBuf,
        found: usize,
        allowed: usize,
    },
    /// The file waits on time less often than the rules allow: lower the count, so that the
    /// waits taken out do not come back.
    Fewer {
        file: PathBuf,
        found: usize,
        allowed: usize,
    },
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Problem::More {
                file,
                found,
                allowed,
            } => write!(
                f,
                "new time wait: {}: {found} waits, {allowed} allowed",
                file.display()
            ),
            Problem::Fewer {
                file,
                found,
                allowed,
            } => write!(
                f,
                "fewer time waits: {}: {found} waits, {allowed} allowed; lower the count",
                file.display()
            ),
        }
    }
}

/// The calls that wait on time in `language`. A pattern that begins with a name must not
/// follow a name or a `.`, so that `usleep(` is no `sleep(` and `test.setTimeout(` is no
/// `setTimeout(`. A pattern that begins with `.` is a member of anything.
fn patterns(language: Language) -> &'static [&'static str] {
    match language {
        Language::CSharp => &["Task.Delay(", "Thread.Sleep("],
        Language::Swift => &[
            "Task.sleep(",
            "Thread.sleep(",
            "usleep(",
            "sleep(",
            ".asyncAfter(",
            ".run(until:",
        ],
        Language::Kotlin => &[
            "Thread.sleep(",
            "SystemClock.sleep(",
            "delay(",
            ".postDelayed(",
        ],
        Language::TypeScript => &[".waitForTimeout(", "setTimeout("],
        Language::Rust => &["thread::sleep(", "time::sleep("],
    }
}

/// How many times `code`, without its comments, waits on time.
pub fn count(code: &str, language: Language) -> usize {
    let code = language.without_comments(code);
    patterns(language)
        .iter()
        .map(|pattern| {
            code.match_indices(pattern)
                .filter(|(at, _)| {
                    pattern.starts_with('.')
                        || !code[..*at]
                            .chars()
                            .next_back()
                            .is_some_and(|c| c == '.' || c == '_' || c.is_alphanumeric())
                })
                .count()
        })
        .sum()
}

/// Checks the waits `found` in each file against the groups `allowed`. A file with no wait
/// and none allowed finds nothing.
pub fn check(found: &BTreeMap<PathBuf, usize>, allowed: &[Allowed]) -> Vec<Problem> {
    let mut limits: BTreeMap<&PathBuf, usize> = found.keys().map(|file| (file, 0)).collect();
    for (file, n) in allowed.iter().flat_map(|group| &group.waits) {
        *limits.entry(file).or_default() += n;
    }
    limits
        .into_iter()
        .filter_map(|(file, allowed)| {
            let found = found.get(file).copied().unwrap_or(0);
            let file = file.clone();
            match found.cmp(&allowed) {
                std::cmp::Ordering::Greater => Some(Problem::More {
                    file,
                    found,
                    allowed,
                }),
                std::cmp::Ordering::Less => Some(Problem::Fewer {
                    file,
                    found,
                    allowed,
                }),
                std::cmp::Ordering::Equal => None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed(reason: &str, waits: &[(&str, usize)]) -> Allowed {
        Allowed {
            reason: reason.to_string(),
            waits: waits.iter().map(|(f, n)| (PathBuf::from(f), *n)).collect(),
        }
    }

    fn found(waits: &[(&str, usize)]) -> BTreeMap<PathBuf, usize> {
        waits.iter().map(|(f, n)| (PathBuf::from(f), *n)).collect()
    }

    // C#ではTask.DelayとThread.Sleepを時間の待ちとして数える。
    #[test]
    fn csharp_counts_task_delay_and_thread_sleep() {
        let code = "await Task.Delay(100);\nThread.Sleep(10);\nawait Until(x);\n";
        assert_eq!(count(code, Language::CSharp), 2);
    }

    // Swiftでは、Task.sleep、Thread.sleep、usleep、sleep、asyncAfter、RunLoopのrun(until:)を数え、usleepを2度は数えない。
    #[test]
    fn swift_counts_each_wait_once() {
        let code = "try await Task.sleep(nanoseconds: 1)\nThread.sleep(forTimeInterval: 0.1)\n\
                    usleep(100)\nsleep(1)\nq.asyncAfter(deadline: .now()) {}\n\
                    RunLoop.main.run(until: d)\n";
        assert_eq!(count(code, Language::Swift), 6);
    }

    // Kotlinでは、Thread.sleep、SystemClock.sleep、delay、postDelayedを数え、長い名前は数えない。
    #[test]
    fn kotlin_counts_the_waits_but_not_a_longer_name() {
        let code = "Thread.sleep(20)\nSystemClock.sleep(5)\ndelay(10)\nh.postDelayed(r, 5)\n\
                    noDelay(1)\nx.delay(1)\n";
        assert_eq!(count(code, Language::Kotlin), 4);
    }

    // TypeScriptでは、waitForTimeoutとsetTimeoutを数え、test.setTimeoutは数えない。
    #[test]
    fn typescript_counts_wait_for_timeout_but_not_test_set_timeout() {
        let code = "await page.waitForTimeout(600);\nawait new Promise(r => setTimeout(r, 5));\n\
                    test.setTimeout(120_000);\n";
        assert_eq!(count(code, Language::TypeScript), 2);
    }

    // Rustでは、thread::sleepとtokioのtime::sleepを数える。
    #[test]
    fn rust_counts_thread_sleep_and_time_sleep() {
        let code = "std::thread::sleep(d);\ntokio::time::sleep(d).await;\nsleepy(d);\n";
        assert_eq!(count(code, Language::Rust), 2);
    }

    // コメントの中の待ちは数えない。
    #[test]
    fn a_wait_in_a_comment_does_not_count() {
        let code = "// await Task.Delay(100);\n/* Thread.Sleep(1); */\n";
        assert_eq!(count(code, Language::CSharp), 0);
    }

    // 許された数どおりの待ちは、何も見つけない。グループをまたぐ同じファイルの数は足される。
    #[test]
    fn waits_as_many_as_allowed_find_nothing() {
        let rules = [
            allowed("pause", &[("a.cs", 2), ("b.cs", 1)]),
            allowed("poll", &[("a.cs", 1)]),
        ];
        assert!(check(&found(&[("a.cs", 3), ("b.cs", 1)]), &rules).is_empty());
    }

    // 許されていない待ちは、増えたとして出る。
    #[test]
    fn a_wait_not_allowed_is_found_as_more() {
        let rules = [allowed("pause", &[("a.cs", 2)])];
        assert_eq!(
            check(&found(&[("a.cs", 3), ("c.cs", 1)]), &rules),
            [
                Problem::More {
                    file: "a.cs".into(),
                    found: 3,
                    allowed: 2
                },
                Problem::More {
                    file: "c.cs".into(),
                    found: 1,
                    allowed: 0
                },
            ]
        );
    }

    // 許された数より待ちが少ないと、減ったとして出る。ファイルがなくなったときも同じである。
    #[test]
    fn fewer_waits_than_allowed_are_found_as_fewer() {
        let rules = [allowed("pause", &[("a.cs", 2), ("gone.cs", 1)])];
        assert_eq!(
            check(&found(&[("a.cs", 1)]), &rules),
            [
                Problem::Fewer {
                    file: "a.cs".into(),
                    found: 1,
                    allowed: 2
                },
                Problem::Fewer {
                    file: "gone.cs".into(),
                    found: 0,
                    allowed: 1
                },
            ]
        );
    }

    // 見つけたことは、ファイル、数、許された数で書かれる。
    #[test]
    fn a_problem_is_written_with_the_file_and_the_counts() {
        let more = Problem::More {
            file: "a.cs".into(),
            found: 3,
            allowed: 2,
        };
        let fewer = Problem::Fewer {
            file: "a.cs".into(),
            found: 1,
            allowed: 2,
        };
        assert_eq!(more.to_string(), "new time wait: a.cs: 3 waits, 2 allowed");
        assert_eq!(
            fewer.to_string(),
            "fewer time waits: a.cs: 1 waits, 2 allowed; lower the count"
        );
    }
}
