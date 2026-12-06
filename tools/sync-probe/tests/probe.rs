//! The conductor and three agents over HTTP on this machine, with a fake cloud storage that
//! copies files between three temp folders (ADR 114, decision 3, "テスト"). No test touches
//! Dropbox.

use std::collections::BTreeMap;
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use sync_probe::agent::{Agent, Limits};
use sync_probe::cli::RunArgs;
use sync_probe::conductor::{self, Operator, Plan, Status, Timing};
use sync_probe::http;
use sync_probe::judge::Verdict;
use sync_probe::probe_root::PROBE_FOLDER;
use sync_probe::scene::Scenes;
use tempfile::TempDir;

/// What a folder holds: each file with its content, each folder with `None`.
type Tree = BTreeMap<String, Option<Vec<u8>>>;

fn read_tree(root: &Path, prefix: &str, tree: &mut Tree) {
    let Ok(children) = fs::read_dir(root) else {
        return;
    };
    for child in children.flatten() {
        let name = child.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') && name.ends_with(".tmp") {
            continue;
        }
        let path = format!("{prefix}{name}");
        if child.path().is_dir() {
            tree.insert(path.clone(), None);
            read_tree(&child.path(), &format!("{path}/"), tree);
        } else if let Ok(bytes) = fs::read(child.path()) {
            tree.insert(path, Some(bytes));
        }
    }
}

/// A fake cloud storage: every 20 ms it takes what changed in each folder up to its server,
/// and gives the server's state to every folder. A later change on a device wins.
struct FakeCloud {
    stop: Arc<AtomicBool>,
}

impl FakeCloud {
    fn start(folders: Vec<PathBuf>) -> FakeCloud {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        std::thread::spawn(move || {
            let mut server = Tree::new();
            let mut seen = vec![Tree::new(); folders.len()];
            while !stopped.load(Ordering::Relaxed) {
                let mut now = Vec::new();
                for (i, folder) in folders.iter().enumerate() {
                    let mut tree = Tree::new();
                    read_tree(folder, "", &mut tree);
                    for (path, content) in &tree {
                        if seen[i].get(path) != Some(content) {
                            server.insert(path.clone(), content.clone());
                        }
                    }
                    for path in seen[i].keys().filter(|p| !tree.contains_key(*p)) {
                        let inside = format!("{path}/");
                        server.retain(|k, _| k != path && !k.starts_with(&inside));
                    }
                    now.push(tree);
                }
                for (i, folder) in folders.iter().enumerate() {
                    give(folder, &now[i], &server);
                    seen[i] = server.clone();
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        FakeCloud { stop }
    }
}

impl Drop for FakeCloud {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Makes `folder`, which held `had`, hold `server`. What changed in the folder since it was
/// read is left alone, to be taken up on the next round: a file written or changed since, and a
/// folder removed since, with all that was in it. Undoing such a change would bring back a run
/// folder that the agent of spica had just removed, which no real cloud does (issue #1789).
fn give(folder: &Path, had: &Tree, server: &Tree) {
    let unchanged =
        |path: &str| fs::read(folder.join(path)).ok() == had.get(path).cloned().flatten();
    // `path` or a folder above it was there at the read, and is gone now
    let removed = |path: &str| {
        Path::new(path).ancestors().any(|a| {
            let a = a.to_string_lossy();
            had.get(a.as_ref()) == Some(&None) && !folder.join(a.as_ref()).is_dir()
        })
    };
    for (path, content) in server {
        let full = folder.join(path);
        match content {
            None if !removed(path) => {
                let _ = fs::create_dir_all(&full);
            }
            Some(bytes)
                if had.get(path) != Some(content)
                    && (!had.contains_key(path) || unchanged(path))
                    && (!full.exists() || had.contains_key(path))
                    && !removed(path) =>
            {
                let _ = fs::create_dir_all(full.parent().unwrap());
                let _ = fs::write(&full, bytes);
            }
            _ => {}
        }
    }
    // Children come before their folder; a folder that holds something new is kept
    for (path, content) in had.iter().rev() {
        if server.contains_key(path) {
            continue;
        }
        let full = folder.join(path);
        match content {
            None => {
                let _ = fs::remove_dir(&full);
            }
            Some(_) if unchanged(path) => {
                let _ = fs::remove_file(&full);
            }
            Some(_) => {}
        }
    }
}

fn tree(items: &[(&str, Option<&str>)]) -> Tree {
    items
        .iter()
        .map(|(p, c)| (p.to_string(), c.map(|c| c.as_bytes().to_vec())))
        .collect()
}

// 偽のクラウドが読んだあとに端末で消されたフォルダーは、偽のクラウドが作り直さない。
#[test]
fn the_fake_cloud_does_not_make_again_a_folder_removed_after_its_read() {
    let folder = TempDir::new().unwrap();
    let had = tree(&[("run-1", None), ("run-1/f", Some("x"))]);
    // The agent removes the run after the fake cloud read the folder, and before it gives
    give(folder.path(), &had, &had);
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
}

// 偽のクラウドが読んだあとに端末で消されたフォルダーへは、ほかの端末から来たファイルを書かない。
#[test]
fn the_fake_cloud_does_not_write_into_a_folder_removed_after_its_read() {
    let folder = TempDir::new().unwrap();
    let had = tree(&[("run-1", None)]);
    let server = tree(&[("run-1", None), ("run-1/g", Some("y"))]);
    give(folder.path(), &had, &server);
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
}

// ほかの端末で消されたフォルダーでも、偽のクラウドが読んだあとに端末で書かれたファイルは消さない。
#[test]
fn the_fake_cloud_keeps_a_file_written_after_its_read_in_a_removed_folder() {
    let folder = TempDir::new().unwrap();
    fs::create_dir(folder.path().join("run-1")).unwrap();
    fs::write(folder.path().join("run-1").join("new"), "z").unwrap();
    let had = tree(&[("run-1", None)]);
    give(folder.path(), &had, &Tree::new());
    assert_eq!(
        fs::read(folder.path().join("run-1").join("new")).unwrap(),
        b"z"
    );
}

/// The developer, who presses Enter at once.
#[derive(Default)]
struct Quiet {
    said: Vec<String>,
}

impl Operator for Quiet {
    fn say(&mut self, message: &str) {
        self.said.push(message.to_string());
    }

    fn confirm(&mut self, message: &str) {
        self.said.push(message.to_string());
    }
}

const FAST: Timing = Timing {
    lead_ms: 300,
    poll_ms: 50,
    quiet_ms: 500,
    settle_limit_ms: 20_000,
    manual_limit_ms: 20_000,
    final_window_ms: 3_000,
    rest_ms: 0,
    block_ms: 3_600_000,
    block_rest_ms: 3_600_000,
    daily_ms: 3_600_000,
    daily_bytes: 100 * 1024 * 1024,
    clock_error_ms: 50,
    default_delivery_ms: 500,
};

struct Probe {
    _folders: Vec<TempDir>,
    out: TempDir,
    agents: Vec<(String, SocketAddr)>,
    dropboxes: Vec<PathBuf>,
    _cloud: FakeCloud,
}

/// Three devices, each with a folder of the fake cloud and an agent that listens on 127.0.0.1.
fn probe() -> Probe {
    let mut folders = Vec::new();
    let mut agents = Vec::new();
    let mut dropboxes = Vec::new();
    for name in ["spica", "polaris", "achernar"] {
        let dropbox = TempDir::new().unwrap();
        fs::create_dir(dropbox.path().join(PROBE_FOLDER)).unwrap();
        let log = TempDir::new().unwrap();
        let agent = Agent::start(dropbox.path(), log.path(), Limits::ADR).unwrap();
        let server = http::listen("127.0.0.1:0".parse().unwrap()).unwrap();
        let addr = server.server_addr().to_ip().unwrap();
        std::thread::spawn(move || http::serve(server, agent, "127.0.0.1".parse().unwrap()));
        agents.push((name.to_string(), addr));
        dropboxes.push(dropbox.path().join(PROBE_FOLDER));
        folders.push(dropbox);
        folders.push(log);
    }
    let cloud = FakeCloud::start(dropboxes.clone());
    Probe {
        _folders: folders,
        out: TempDir::new().unwrap(),
        agents,
        dropboxes,
        _cloud: cloud,
    }
}

fn args(p: &Probe, scenes: &[&str], resume: bool) -> RunArgs {
    RunArgs {
        scenes: scenes.iter().map(|s| s.to_string()).collect(),
        agents: p.agents.clone(),
        out: p.out.path().to_path_buf(),
        resume,
    }
}

fn read_plan(out: &Path, name: &str) -> Plan {
    serde_json::from_str(&fs::read_to_string(out.join(name)).unwrap()).unwrap()
}

// 偽のクラウドストレージの上で、場面を3回ずつ回し、落ち着いた回を判定して、計画と結果の表を書き、回のフォルダーを消す。
#[test]
fn the_conductor_runs_scenes_on_three_agents_and_writes_the_results() {
    let p = probe();
    let mut developer = Quiet::default();
    conductor::run(&args(&p, &["S7", "S11"], false), FAST, &mut developer).unwrap();
    let plan = read_plan(p.out.path(), "plan-S7-S11.json");
    assert_eq!(plan.runs.len(), 3 + 6);
    assert!(
        plan.runs.iter().all(|r| r.status == Status::Done),
        "{:?}",
        plan.runs
            .iter()
            .map(|r| (&r.scene, r.status, &r.note, &r.stop))
            .collect::<Vec<_>>()
    );
    for run in plan.runs.iter().filter(|r| r.scene == "S7") {
        let verdicts = &run.judgment.as_ref().unwrap().verdicts;
        // The fake cloud keeps the change it takes last, so whether B's version is kept depends
        // on the race; either way, premise 2 is judged
        assert!(
            !matches!(verdicts[&2], Verdict::NotJudged(_)),
            "{verdicts:?}"
        );
    }
    let s11 = plan.runs.iter().find(|r| r.scene == "S11").unwrap();
    assert_eq!(s11.judgment.as_ref().unwrap().delivery_ms.len(), 2);
    let md = fs::read_dir(p.out.path())
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().ends_with("-S7-S11.md"))
        .unwrap();
    let text = fs::read_to_string(md.path()).unwrap();
    assert!(
        text.contains("| S7 | 2 | ") && text.contains("/3 |"),
        "{text}"
    );
    assert!(!text.contains("127.0.0.1"), "{text}");
    assert!(developer.said.iter().any(|m| m.contains("LAN同期を切って")));
    for folder in &p.dropboxes {
        assert_eq!(fs::read_dir(folder).unwrap().count(), 0);
    }
}

// 途中で止まった計画を--resumeで続けると、残った回のフォルダーを消し、止まった回を中断として、最後に回し直す。
#[test]
fn resuming_removes_the_leftovers_and_runs_the_interrupted_run_again() {
    let p = probe();
    let scenes = Scenes::built_in();
    let mut plan = Plan::new("S14", &[scenes.find("S14").unwrap()]);
    plan.runs.truncate(1);
    plan.runs[0].status = Status::Running;
    plan.runs[0].run = Some("run-left-1".into());
    fs::write(
        p.out.path().join("plan-S14.json"),
        serde_json::to_string(&plan).unwrap(),
    )
    .unwrap();
    fs::create_dir(p.dropboxes[0].join("run-left-1")).unwrap();
    fs::write(p.dropboxes[0].join("run-left-1").join("f"), "x").unwrap();
    conductor::run(&args(&p, &["S14"], true), FAST, &mut Quiet::default()).unwrap();
    let plan = read_plan(p.out.path(), "plan-S14.json");
    let statuses: Vec<Status> = plan.runs.iter().map(|r| r.status).collect();
    assert_eq!(statuses, vec![Status::Interrupted, Status::Done]);
    for folder in &p.dropboxes {
        assert_eq!(fs::read_dir(folder).unwrap().count(), 0);
    }
}

// 計画があるのに--resumeを付けなければ、断る。
#[test]
fn an_existing_plan_needs_resume() {
    let out = TempDir::new().unwrap();
    fs::write(out.path().join("plan-S14.json"), "{}").unwrap();
    let args = RunArgs {
        scenes: vec!["S14".into()],
        agents: three_nowheres(),
        out: out.path().to_path_buf(),
        resume: false,
    };
    let error = conductor::run(&args, FAST, &mut Quiet::default()).unwrap_err();
    assert!(error.contains("--resume"), "{error}");
}

// 結果のフォルダーがDropboxの名前を持てば、断り、何も作らない。
#[test]
fn an_out_folder_in_dropbox_is_refused() {
    let base = TempDir::new().unwrap();
    let out = base.path().join("Dropbox").join("results");
    let args = RunArgs {
        scenes: vec!["S14".into()],
        agents: three_nowheres(),
        out: out.clone(),
        resume: false,
    };
    assert!(conductor::run(&args, FAST, &mut Quiet::default()).is_err());
    assert!(!out.exists());
}

// 知らない場面と、spicaを含まない端末の並びは、断る。
#[test]
fn an_unknown_scene_or_no_spica_is_refused() {
    let out = TempDir::new().unwrap();
    let mut args = RunArgs {
        scenes: vec!["S99".into()],
        agents: three_nowheres(),
        out: out.path().to_path_buf(),
        resume: false,
    };
    assert!(
        conductor::run(&args, FAST, &mut Quiet::default())
            .unwrap_err()
            .contains("S99")
    );
    args.scenes = vec!["S14".into()];
    args.agents[0].0 = "vega".into();
    assert!(
        conductor::run(&args, FAST, &mut Quiet::default())
            .unwrap_err()
            .contains("spica")
    );
}

fn three_nowheres() -> Vec<(String, SocketAddr)> {
    ["spica", "polaris", "achernar"]
        .iter()
        .map(|n| (n.to_string(), "127.0.0.1:9".parse().unwrap()))
        .collect()
}
