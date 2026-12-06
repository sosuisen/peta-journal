//! The agent (`sync-probe agent`): carries out the requests of the conductor in its
//! `peta-sync-probe/`, at the times they name, and records what it did and saw (ADR 114,
//! decisions 1, 4, 5 and 7). Every file access goes through `ProbeRoot`.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framing;
    use crate::probe_root::PROBE_FOLDER;
    use crate::wire::{Content, Kind, Mode, Request};
    use std::time::Duration;
    use tempfile::TempDir;

    struct Setup {
        _dropbox: TempDir,
        _log: TempDir,
        agent: Agent,
    }

    fn setup(daily_limit: u64) -> Setup {
        let dropbox = TempDir::new().unwrap();
        std::fs::create_dir(dropbox.path().join(PROBE_FOLDER)).unwrap();
        let log = TempDir::new().unwrap();
        let limits = Limits {
            file: 2000,
            daily: daily_limit,
        };
        let agent = Agent::start(dropbox.path(), log.path(), limits).unwrap();
        Setup {
            _dropbox: dropbox,
            _log: log,
            agent,
        }
    }

    fn begin(agent: &Agent, run: &str) {
        agent
            .handle(Request::Begin {
                run: run.into(),
                scene: "S1".into(),
                device: "spica".into(),
                mode: Mode::Atomic,
                lan_sync: true,
                offset_ms: 1000,
                clock_error_ms: 3,
            })
            .unwrap();
    }

    fn write(path: &str, label: &str, size: usize, at: i64) -> Request {
        Request::Write {
            path: path.into(),
            content: Content {
                label: label.into(),
                size,
            },
            at,
            mode: Mode::Atomic,
            mtime: None,
        }
    }

    // Waits until the agent has recorded `n` commands or errors of the run
    fn commands(agent: &Agent, n: usize) -> Vec<crate::wire::Event> {
        for _ in 0..200 {
            let events: Vec<_> = agent
                .events(0)
                .into_iter()
                .filter(|e| matches!(e.kind, Kind::Command | Kind::Error))
                .collect();
            if events.len() >= n {
                return events;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the agent did not carry out {n} commands");
    }

    // 書く命令は、指定の時刻に、枠付きの中身を書き、直前のハッシュと書いたハッシュを、指揮役の時計の時刻とともに記録する。
    #[test]
    fn a_write_runs_at_its_time_and_records_the_hashes_before_and_after() {
        let s = setup(1_000_000);
        begin(&s.agent, "run-1");
        let at = now_ms() + 200;
        s.agent
            .handle(write("run-1/f.txt", "one", 500, at))
            .unwrap();
        s.agent
            .handle(write("run-1/f.txt", "two", 500, at + 10))
            .unwrap();
        let events = commands(&s.agent, 2);
        let first = &events[0];
        assert_eq!(first.kind, Kind::Command);
        assert_eq!(first.detail, "write");
        assert_eq!(first.path.as_deref(), Some("f.txt"));
        assert_eq!(first.before_hash.as_deref(), Some(crate::wire::ABSENT));
        assert_eq!(
            first.hash,
            Some(framing::hash(&framing::framed("one", 500)))
        );
        assert!(first.t_local >= at);
        assert_eq!(first.t_conductor, first.t_local - 1000);
        assert_eq!(
            (first.run.as_str(), first.device.as_str(), first.clock_error),
            ("run-1", "spica", 3)
        );
        assert_eq!(events[1].before_hash, first.hash);
    }

    // 消す命令と改名する命令も、直前のハッシュを記録する。
    #[test]
    fn a_delete_and_a_rename_record_the_hash_before() {
        let s = setup(1_000_000);
        begin(&s.agent, "run-1");
        let at = now_ms();
        s.agent.handle(write("run-1/a", "a", 100, at)).unwrap();
        s.agent
            .handle(Request::Rename {
                from: "run-1/a".into(),
                to: "run-1/b".into(),
                at: at + 1,
            })
            .unwrap();
        s.agent
            .handle(Request::Delete {
                path: "run-1/b".into(),
                at: at + 2,
            })
            .unwrap();
        let events = commands(&s.agent, 3);
        let written = events[0].hash.clone();
        assert_eq!(
            (events[1].detail.as_str(), events[1].to.as_deref()),
            ("rename", Some("b"))
        );
        assert_eq!(events[1].before_hash, written);
        assert_eq!(events[2].before_hash, written);
        assert!(s.agent.snapshot().entries.is_empty());
    }

    // 今の回のフォルダーの外のパスの命令は、受けない。
    #[test]
    fn a_command_outside_the_current_run_is_refused() {
        let s = setup(1_000_000);
        begin(&s.agent, "run-1");
        assert!(s.agent.handle(write("run-2/f.txt", "x", 100, 0)).is_err());
        assert!(s.agent.handle(write("../f.txt", "x", 100, 0)).is_err());
    }

    // 回を始める前の命令は、受けない。
    #[test]
    fn a_command_before_a_run_is_refused() {
        let s = setup(1_000_000);
        assert!(s.agent.handle(write("run-1/f.txt", "x", 100, 0)).is_err());
    }

    // 1つのファイルの上限を超える書き込みは、受けない。
    #[test]
    fn a_write_over_the_file_limit_is_refused() {
        let s = setup(1_000_000);
        begin(&s.agent, "run-1");
        assert!(s.agent.handle(write("run-1/f.txt", "x", 2001, 0)).is_err());
        assert!(s.agent.handle(write("run-1/f.txt", "x", 2000, 0)).is_ok());
    }

    // その日に書いた量が上限を超える書き込みは、書かずにエラーとして記録する。
    #[test]
    fn a_write_over_the_daily_limit_is_recorded_as_an_error() {
        let s = setup(1500);
        begin(&s.agent, "run-1");
        let at = now_ms();
        s.agent.handle(write("run-1/a", "a", 1000, at)).unwrap();
        s.agent.handle(write("run-1/b", "b", 1000, at + 1)).unwrap();
        let events = commands(&s.agent, 2);
        assert_eq!(events[1].kind, Kind::Error);
        assert_eq!(events[1].error.as_deref(), Some("quota"));
        assert_eq!(s.agent.snapshot().entries.len(), 1);
    }

    // set_hiddenは、Windowsのほかでは、エラーとして記録する。
    #[cfg(not(windows))]
    #[test]
    fn set_hidden_is_an_error_off_windows() {
        let s = setup(1_000_000);
        begin(&s.agent, "run-1");
        s.agent
            .handle(Request::SetHidden {
                path: "run-1/x".into(),
                at: 0,
            })
            .unwrap();
        assert_eq!(commands(&s.agent, 1)[0].kind, Kind::Error);
    }

    // snapshotは、今の回の中身と、残っている回のフォルダーの名前を返し、回を消す命令で消える。
    #[test]
    fn a_snapshot_lists_the_run_and_remove_run_removes_it() {
        let s = setup(1_000_000);
        begin(&s.agent, "run-1");
        s.agent
            .handle(write("run-1/d/f.txt", "x", 100, now_ms()))
            .unwrap();
        commands(&s.agent, 1);
        let snapshot = s.agent.snapshot();
        assert_eq!(snapshot.runs, vec!["run-1".to_string()]);
        assert_eq!(
            snapshot
                .entries
                .iter()
                .map(|e| e.path.as_str())
                .collect::<Vec<_>>(),
            vec!["d", "d/f.txt"]
        );
        s.agent
            .handle(Request::RemoveRun {
                run: "run-1".into(),
            })
            .unwrap();
        assert!(s.agent.snapshot().runs.is_empty());
    }

    // eventsは、指定の番号から後の記録だけを返す。
    #[test]
    fn events_since_a_number_returns_the_later_ones() {
        let s = setup(1_000_000);
        begin(&s.agent, "run-1");
        let at = now_ms();
        s.agent.handle(write("run-1/a", "a", 100, at)).unwrap();
        s.agent.handle(write("run-1/b", "b", 100, at + 1)).unwrap();
        let all = commands(&s.agent, 2);
        let later = s.agent.events(all[1].seq);
        assert!(later.iter().all(|e| e.seq >= all[1].seq));
        assert!(later.iter().any(|e| e.seq == all[1].seq));
    }

    // 記録は、回ごとのJSONLのファイルにも書き、同じ回をやり直しても前のファイルを消さない。
    #[test]
    fn the_records_go_to_a_jsonl_file_per_run_and_a_new_file_never_replaces_an_old_one() {
        let s = setup(1_000_000);
        begin(&s.agent, "run-1");
        s.agent
            .handle(write("run-1/a", "a", 100, now_ms()))
            .unwrap();
        commands(&s.agent, 1);
        begin(&s.agent, "run-1");
        let mut files: Vec<String> = std::fs::read_dir(s._log.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".jsonl"))
            .collect();
        files.sort();
        assert_eq!(
            files,
            vec![
                "run-1-spica-1.jsonl".to_string(),
                "run-1-spica.jsonl".to_string()
            ]
        );
        let text = std::fs::read_to_string(s._log.path().join("run-1-spica.jsonl")).unwrap();
        let line: crate::wire::Event = serde_json::from_str(text.lines().next().unwrap()).unwrap();
        assert_eq!(line.detail, "write");
    }

    // clockは、agentの時刻とOSを返す。
    #[test]
    fn clock_tells_the_time_and_the_os() {
        let s = setup(1_000_000);
        let before = now_ms();
        let reading = s.agent.clock();
        assert!(reading.t_local >= before);
        assert_eq!(reading.os, std::env::consts::OS);
    }

    // 別のプロセスが回のフォルダーに書いたファイルを、見張りが通知で読み、丸ごとかを記録する。
    #[test]
    fn the_watcher_reads_a_file_that_arrives_and_records_whether_it_is_intact() {
        let s = setup(1_000_000);
        begin(&s.agent, "run-1");
        let folder = s._dropbox.path().join(PROBE_FOLDER).join("run-1");
        std::fs::create_dir(&folder).unwrap();
        let bytes = framing::framed("from B", 300);
        std::fs::write(folder.join("g.txt"), &bytes).unwrap();
        for _ in 0..300 {
            let events = s.agent.events(0);
            let read = events.iter().find(|e| {
                e.kind == Kind::Read && e.path.as_deref() == Some("g.txt") && e.hash.is_some()
            });
            if let Some(read) = read {
                assert_eq!(read.intact, Some(true));
                assert_eq!(read.hash, Some(framing::hash(&bytes)));
                assert!(events.iter().any(|e| e.kind == Kind::Notify));
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the watcher did not read g.txt");
    }

    // 1秒ごとの走査は、ファイルが現れたことと消えたことを記録する。
    #[test]
    fn the_scan_records_a_file_that_appears_and_goes() {
        let s = setup(1_000_000);
        begin(&s.agent, "run-1");
        let folder = s._dropbox.path().join(PROBE_FOLDER).join("run-1");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("h.txt"), b"x").unwrap();
        let seen = |detail: &str| {
            for _ in 0..300 {
                if s.agent.events(0).iter().any(|e| {
                    e.kind == Kind::Scan && e.detail == detail && e.path.as_deref() == Some("h.txt")
                }) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            false
        };
        assert!(seen("appeared"));
        std::fs::remove_file(folder.join("h.txt")).unwrap();
        assert!(seen("gone"));
    }
}
