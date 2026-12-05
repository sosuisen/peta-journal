//! The log of the server, written to the screen and to a file in the log folder.

use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use parking_lot::Mutex;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::EnvFilter;

/// The number of days of log files kept, today's file among them. The developer chose seven
/// days on 2026-11-29: at the present pace of the development, a fault shows within a week.
pub const DAYS_KEPT: usize = 7;

/// The start and the end of the name of a log file, around its date.
const PREFIX: &str = "journal-server";
const SUFFIX: &str = "log";

/// Opens the log file of today in the folder, `journal-server.YYYY-MM-DD.log`, and removes the
/// old ones. The date is that of UTC, as are the times of the lines.
///
/// The subscriber writes each event straight to the file, not through
/// `tracing_appender::non_blocking`: the lines already written then stay when the server
/// crashes or is killed, where a buffer would lose its last lines. The server logs too little
/// for the wait on the file to matter.
#[allow(
    clippy::disallowed_methods,
    reason = "the date in the name of the log file of the real server; `LogFile::open` takes the date as a function, and the tests give their own"
)]
pub fn appender(
    dir: &Path,
) -> anyhow::Result<LogFile<impl Fn() -> NaiveDate + Send + Sync + 'static>> {
    LogFile::open(dir, || chrono::Utc::now().date_naive())
}

/// The log file of the day. It removes the old files when it is opened, and again when the
/// day changes while the server runs.
pub struct LogFile<C> {
    appender: RollingFileAppender,
    dir: PathBuf,
    /// The day on which the old files were last removed
    day: Mutex<NaiveDate>,
    /// Gives the day of today
    today: C,
}

impl<C: Fn() -> NaiveDate> LogFile<C> {
    /// Opens the log file of today in the folder and removes the old ones, with the day of
    /// today from the clock `today`.
    pub fn open(dir: &Path, today: C) -> anyhow::Result<LogFile<C>> {
        let appender = RollingFileAppender::builder()
            .rotation(Rotation::DAILY)
            .filename_prefix(PREFIX)
            .filename_suffix(SUFFIX)
            .build(dir)?;
        remove_old_logs(dir);
        Ok(LogFile {
            appender,
            dir: dir.to_path_buf(),
            day: Mutex::new(today()),
            today,
        })
    }
}

impl<'a, C: Fn() -> NaiveDate + 'a> MakeWriter<'a> for LogFile<C> {
    type Writer = <RollingFileAppender as MakeWriter<'a>>::Writer;

    fn make_writer(&'a self) -> Self::Writer {
        // First: the appender opens the file of a new day, which then counts among the kept
        let writer = self.appender.make_writer();
        let today = (self.today)();
        let mut day = self.day.lock();
        if *day != today {
            *day = today;
            remove_old_logs(&self.dir);
        }
        writer
    }
}

/// Removes the log files of all but the newest `DAYS_KEPT` days, by the dates in their names.
///
/// Why not `max_log_files` of tracing-appender: it takes the oldest files by their creation
/// time, which a copy of the folder changes, and which the tests could not give the files the
/// same way on every system: Linux cannot set it (#1444).
fn remove_old_logs(dir: &Path) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            // The log is not set up yet; tracing-appender says it so too
            eprintln!("Cannot read the log folder {}: {error}", dir.display());
            return;
        }
    };
    let mut logs: Vec<(NaiveDate, PathBuf)> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let date = log_date(entry.file_name().to_str()?)?;
            Some((date, entry.path()))
        })
        .collect();
    logs.sort_by_key(|(date, _)| std::cmp::Reverse(*date));
    for (_, path) in logs.into_iter().skip(DAYS_KEPT) {
        if let Err(error) = std::fs::remove_file(&path) {
            eprintln!("Cannot remove the old log file {}: {error}", path.display());
        }
    }
}

/// The date in the name of a log file, `journal-server.YYYY-MM-DD.log`; none for another name.
fn log_date(name: &str) -> Option<NaiveDate> {
    let date = name
        .strip_prefix(PREFIX)?
        .strip_prefix('.')?
        .strip_suffix(SUFFIX)?
        .strip_suffix('.')?;
    NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()
}

/// The events the log keeps, from the value of `RUST_LOG`. Without it, or when it cannot be
/// read, the log keeps INFO and above.
pub fn filter(rust_log: Option<&str>) -> EnvFilter {
    rust_log
        .and_then(|directives| EnvFilter::try_new(directives).ok())
        // tantivy logs every segment file it deletes at INFO; that is noise for a journal server
        .unwrap_or_else(|| EnvFilter::new("info,tantivy=warn"))
}

/// The subscriber that writes each event the filter lets through to the screen and to the file.
pub fn subscriber<S, F>(
    filter: EnvFilter,
    screen: S,
    file: F,
) -> impl tracing::Subscriber + Send + Sync + 'static
where
    S: for<'w> MakeWriter<'w> + Send + Sync + 'static,
    F: for<'w> MakeWriter<'w> + Send + Sync + 'static,
{
    use tracing_subscriber::layer::SubscriberExt;
    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer().with_writer(screen))
        .with(
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(file),
        )
}

/// Writes each panic to the log as well, before the panic goes on as it would. Without it a
/// panic shows on the screen only.
pub fn log_panics() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("{info}");
        before(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    /// A screen that keeps what is written to it.
    #[derive(Clone, Default)]
    struct Screen(Arc<Mutex<Vec<u8>>>);

    impl Screen {
        fn text(&self) -> String {
            String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
        }
    }

    impl Write for Screen {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().write(buf)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// What the log files of the folder hold, one after the other.
    fn log_text(dir: &Path) -> String {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
            .collect()
    }

    /// Sends the events of `emit` through the subscriber of the log, with the filter of
    /// `rust_log`, and gives what the screen got.
    fn log_into(dir: &Path, rust_log: Option<&str>, emit: impl FnOnce()) -> String {
        let screen = Screen::default();
        let written = screen.clone();
        let subscriber = subscriber(
            filter(rust_log),
            move || written.clone(),
            appender(dir).unwrap(),
        );
        tracing::subscriber::with_default(subscriber, emit);
        screen.text()
    }

    // 画面に出る出来事が、ログのファイルにも書かれる。
    #[test]
    fn an_event_on_the_screen_is_written_to_the_log_file_too() {
        let dir = tempfile::tempdir().unwrap();

        let screen = log_into(dir.path(), None, || tracing::info!("sample event"));

        assert!(screen.contains("sample event"), "{screen}");
        assert!(log_text(dir.path()).contains("sample event"));
    }

    // ログのファイルには、色の制御文字が入らない。
    #[test]
    fn the_log_file_has_no_colour_codes() {
        let dir = tempfile::tempdir().unwrap();

        log_into(dir.path(), None, || tracing::warn!("sample warning"));

        let text = log_text(dir.path());
        assert!(text.contains("sample warning"), "{text}");
        assert!(!text.contains('\x1b'), "{text:?}");
    }

    // `RUST_LOG`を渡すと、その水準の出来事が書かれる。
    #[test]
    fn with_rust_log_the_events_of_its_level_are_written() {
        let dir = tempfile::tempdir().unwrap();

        log_into(dir.path(), Some("debug"), || {
            tracing::debug!("sample detail")
        });

        assert!(log_text(dir.path()).contains("sample detail"));
    }

    // `RUST_LOG`がなければ、debugの出来事とtantivyのinfoは書かれない。
    #[test]
    fn without_rust_log_neither_debug_events_nor_the_info_of_tantivy_are_written() {
        let dir = tempfile::tempdir().unwrap();

        log_into(dir.path(), None, || {
            tracing::debug!("sample detail");
            tracing::info!(target: "tantivy", "sample segment");
            tracing::info!("sample event");
        });

        let text = log_text(dir.path());
        assert!(text.contains("sample event"), "{text}");
        assert!(!text.contains("sample detail"), "{text}");
        assert!(!text.contains("sample segment"), "{text}");
    }

    /// The names of the files in the folder.
    fn file_names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    // ログのファイルの名前は、日付の入った`journal-server.YYYY-MM-DD.log`である。
    #[test]
    fn the_log_file_is_named_after_the_server_and_the_date() {
        let dir = tempfile::tempdir().unwrap();

        log_into(dir.path(), None, || tracing::info!("sample event"));

        let names = file_names(dir.path());
        let dated = regex::Regex::new(r"^journal-server\.\d{4}-\d{2}-\d{2}\.log$").unwrap();
        assert_eq!(names.len(), 1, "{names:?}");
        assert!(dated.is_match(&names[0]), "{names:?}");
    }

    /// Writes the log files of nine days of November 2025 into the folder, the newest first:
    /// the order in which the files were made must not decide which are old.
    fn write_old_logs(dir: &Path) {
        for day in (1..=9).rev() {
            let path = dir.join(format!("journal-server.2025-11-0{day}.log"));
            std::fs::write(path, "old\n").unwrap();
        }
    }

    // ファイルを開くとき、ファイル名の日付で古いログのファイルが消され、7日分だけが残る。ファイルを作った順には頼らない。
    #[test]
    fn opening_the_log_removes_the_old_files_and_keeps_seven_days() {
        let dir = tempfile::tempdir().unwrap();
        write_old_logs(dir.path());

        appender(dir.path()).unwrap();

        assert_keeps_seven_days(dir.path());
    }

    /// Asserts that the folder keeps the log files of seven days: those of the newest six days
    /// of `write_old_logs`, and the file of today, which sorts after them.
    fn assert_keeps_seven_days(dir: &Path) {
        let names = file_names(dir);
        let kept_old: Vec<String> = (4..=9)
            .map(|day| format!("journal-server.2025-11-0{day}.log"))
            .collect();
        assert_eq!(names.len(), DAYS_KEPT, "{names:?}");
        assert_eq!(names[..6], kept_old[..], "{names:?}");
    }

    // サーバーが動いている間に日付が変わると、古いログのファイルが消され、7日分だけが残る。
    #[test]
    fn a_new_day_while_the_server_runs_removes_the_old_files_and_keeps_seven_days() {
        let dir = tempfile::tempdir().unwrap();
        let day = Arc::new(Mutex::new(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap()));
        let clock = {
            let day = Arc::clone(&day);
            move || *day.lock().unwrap()
        };
        let log = LogFile::open(dir.path(), clock).unwrap();
        write_old_logs(dir.path());

        *day.lock().unwrap() = NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();
        let subscriber = subscriber(filter(None), std::io::sink, log);
        tracing::subscriber::with_default(subscriber, || tracing::info!("sample event"));

        assert_keeps_seven_days(dir.path());
    }

    // 古いログを消すとき、名前が`journal-server.YYYY-MM-DD.log`でないファイルは残る。
    #[test]
    fn removing_the_old_logs_leaves_the_files_of_other_names() {
        let dir = tempfile::tempdir().unwrap();
        write_old_logs(dir.path());
        let others = [
            "notes.txt",
            "journal-server.backup.log",
            "journal-server.2025-11-01.log.bak",
            "other.2025-11-01.log",
            "journal-server.2025-11-31.log",
        ];
        for name in others {
            std::fs::write(dir.path().join(name), "other\n").unwrap();
        }

        appender(dir.path()).unwrap();

        let names = file_names(dir.path());
        for name in others {
            assert!(
                names.contains(&name.to_string()),
                "{name} is gone: {names:?}"
            );
        }
        assert_eq!(names.len(), others.len() + DAYS_KEPT, "{names:?}");
    }

    // パニックの内容が、ログのファイルに書かれる。
    #[test]
    fn a_panic_is_written_to_the_log_file() {
        let dir = tempfile::tempdir().unwrap();
        log_panics();

        log_into(dir.path(), None, || {
            let _ = std::panic::catch_unwind(|| panic!("sample panic"));
        });

        let text = log_text(dir.path());
        assert!(text.contains("sample panic"), "{text}");
    }
}
