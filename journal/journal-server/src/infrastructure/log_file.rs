//! The log of the server, written to the screen and to a file in the log folder.

use std::path::Path;

use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::EnvFilter;

/// The number of days of log files kept, today's file among them. The developer chose seven
/// days on 2026-11-29: at the present pace of the development, a fault shows within a week.
pub const DAYS_KEPT: usize = 7;

/// Opens the log file of today in the folder, `journal-server.YYYY-MM-DD.log`, and removes the
/// old ones. The date is that of UTC, as are the times of the lines.
///
/// The subscriber writes each event straight to the file, not through
/// `tracing_appender::non_blocking`: the lines already written then stay when the server
/// crashes or is killed, where a buffer would lose its last lines. The server logs too little
/// for the wait on the file to matter.
pub fn appender(dir: &Path) -> anyhow::Result<RollingFileAppender> {
    Ok(RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("journal-server")
        .filename_suffix("log")
        .max_log_files(DAYS_KEPT)
        .build(dir)?)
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

    /// Writes the log files of nine days of November 2025 into the folder, each created after
    /// the one before it: the appender takes the oldest files by their creation time.
    fn write_old_logs(dir: &Path) {
        let mut before = std::time::SystemTime::UNIX_EPOCH;
        for day in 1..=9 {
            let path = dir.join(format!("journal-server.2025-11-0{day}.log"));
            write_old_log(&path, day, before);
            let created = std::fs::metadata(&path).unwrap().created().unwrap();
            assert!(
                created > before,
                "{path:?} is not newer than the file before it"
            );
            before = created;
        }
    }

    /// Writes an old log file and gives it the creation time of the start of its day.
    ///
    /// Why not wait for the clock to move between the files, as the other systems do: the
    /// creation time on NTFS comes from a clock that moves in steps of about 15.6 ms, and a
    /// file made within 15 seconds after a file of the same name was removed gets the time of
    /// the removed one (file name tunneling). A wait that made the same file again never ended
    /// (#1516); a set time depends on neither (#1444).
    #[cfg(windows)]
    fn write_old_log(path: &Path, day: u64, _before: std::time::SystemTime) {
        use std::os::windows::fs::FileTimesExt;
        // 2025-11-01T00:00:00Z
        const NOVEMBER_FIRST: u64 = 1_761_955_200;
        let created = std::time::UNIX_EPOCH
            + std::time::Duration::from_secs(NOVEMBER_FIRST + (day - 1) * 24 * 60 * 60);
        std::fs::write(path, "old\n").unwrap();
        let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_times(std::fs::FileTimes::new().set_created(created))
            .unwrap();
    }

    /// Writes an old log file once the clock of the file system has moved past `before`.
    ///
    /// Elsewhere: Linux cannot set the creation time, and its clock may give two files written one after
    /// the other the same time. Before the file, probe files with new names wait until the
    /// clock has moved on, for at most five seconds.
    #[cfg(not(windows))]
    fn write_old_log(path: &Path, day: u64, before: std::time::SystemTime) {
        let dir = path.parent().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        for probe in 0.. {
            let probe = dir.join(format!("probe-{day}-{probe}.tmp"));
            std::fs::write(&probe, "").unwrap();
            let created = std::fs::metadata(&probe).unwrap().created().unwrap();
            std::fs::remove_file(&probe).unwrap();
            if created > before {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the clock of the file system did not move for five seconds"
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        std::fs::write(path, "old\n").unwrap();
    }

    // ファイルを開くとき、古いログのファイルが消され、7日分だけが残る。
    #[test]
    fn opening_the_log_removes_the_old_files_and_keeps_seven_days() {
        let dir = tempfile::tempdir().unwrap();
        write_old_logs(dir.path());

        appender(dir.path()).unwrap();

        let names = file_names(dir.path());
        let kept_old: Vec<String> = (4..=9)
            .map(|day| format!("journal-server.2025-11-0{day}.log"))
            .collect();
        assert_eq!(names.len(), 7, "{names:?}");
        assert_eq!(names[..6], kept_old[..], "{names:?}");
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
