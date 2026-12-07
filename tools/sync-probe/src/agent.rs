//! The agent (`sync-probe agent`): carries out the requests of the conductor in its
//! `peta-sync-probe/`, at the times they name, and records what it did and saw (ADR 114,
//! decisions 1, 4, 5 and 7). Every file access goes through `ProbeRoot`.

use crate::framing;
use crate::probe_root::{ProbeError, ProbeRoot, RunId, describe};
use crate::scene::MAX_FILE_SIZE;
use crate::wire::{ABSENT, ClockReading, EntryKind, Event, Kind, Mode, Request, Snapshot};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How often the agent scans the folder of the run, to catch what the notifications missed.
const SCAN_EVERY: Duration = Duration::from_secs(1);

/// The milliseconds since the Unix epoch on this machine's clock.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// What the agent writes at most (decision 3): one file, and all writes of one day. The daily
/// limit is the second guard; the conductor keeps the limit of the three devices (decision 10).
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub file: usize,
    pub daily: u64,
}

impl Limits {
    pub const ADR: Limits = Limits {
        file: MAX_FILE_SIZE,
        daily: 100 * 1024 * 1024,
    };
}

/// The values of the current run, from `begin`.
#[derive(Debug, Clone)]
struct Context {
    run: RunId,
    scene: String,
    device: String,
    mode: Mode,
    lan_sync: bool,
    offset_ms: i64,
    clock_error_ms: i64,
}

#[derive(Default)]
struct State {
    context: Option<Context>,
    events: Vec<Event>,
    next_seq: u64,
    log: Option<File>,
    /// What the last scan saw: the hash of each file, `None` for a folder or a link
    scanned: BTreeMap<String, Option<String>>,
}

/// A command waiting for its time. Commands at the same time run in the order they came.
struct Job {
    at: i64,
    order: u64,
    request: Request,
}

impl PartialEq for Job {
    fn eq(&self, other: &Self) -> bool {
        (self.at, self.order) == (other.at, other.order)
    }
}
impl Eq for Job {}
impl PartialOrd for Job {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Job {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.at, self.order).cmp(&(other.at, other.order))
    }
}

struct Inner {
    probe: ProbeRoot,
    log_folder: PathBuf,
    limits: Limits,
    state: Mutex<State>,
    queue: Mutex<(BinaryHeap<Reverse<Job>>, u64)>,
    wake: Condvar,
    /// One scan at a time: two at once would both report what the other already reported
    scanning: Mutex<()>,
}

pub struct Agent {
    inner: Arc<Inner>,
    _watcher: RecommendedWatcher,
}

impl Agent {
    /// Checks the folders (decision 3), starts the watcher and the scan (decision 5) and the
    /// worker that carries out the commands. It does not start when the watcher cannot: a scan
    /// alone would miss what lives a short time.
    pub fn start(dropbox: &Path, log: &Path, limits: Limits) -> Result<Agent, String> {
        let probe = ProbeRoot::open(dropbox).map_err(|e| e.to_string())?;
        probe.ensure_outside(log).map_err(|e| e.to_string())?;
        fs::create_dir_all(log).map_err(|e| format!("cannot make the log folder: {e}"))?;
        let inner = Arc::new(Inner {
            probe,
            log_folder: log.to_path_buf(),
            limits,
            state: Mutex::new(State {
                next_seq: 1,
                ..State::default()
            }),
            queue: Mutex::new((BinaryHeap::new(), 0)),
            wake: Condvar::new(),
            scanning: Mutex::new(()),
        });
        let weak = Arc::downgrade(&inner);
        let mut watcher = notify::recommended_watcher(move |result| {
            if let Some(inner) = weak.upgrade() {
                inner.on_notify(result);
            }
        })
        .map_err(|e| format!("cannot watch the folder: {e}"))?;
        watcher
            .watch(inner.probe.watched(), RecursiveMode::Recursive)
            .map_err(|e| format!("cannot watch the folder: {e}"))?;
        spawn_worker(Arc::downgrade(&inner));
        spawn_scan(Arc::downgrade(&inner));
        Ok(Agent {
            inner,
            _watcher: watcher,
        })
    }

    /// Carries out a request. A command on a file is checked now and carried out at its time; a
    /// path outside the current run, or a write over the limit of a file, is refused now.
    pub fn handle(&self, request: Request) -> Result<Value, String> {
        let inner = &self.inner;
        match request {
            Request::Begin {
                run,
                scene,
                device,
                mode,
                lan_sync,
                offset_ms,
                clock_error_ms,
            } => {
                let run = RunId::parse(&run).map_err(|e| e.to_string())?;
                inner.begin(Context {
                    run,
                    scene,
                    device,
                    mode,
                    lan_sync,
                    offset_ms,
                    clock_error_ms,
                })?;
                Ok(json!({}))
            }
            Request::Snapshot => Ok(json!(self.snapshot())),
            // The watcher misses a file written into a new folder before it watches the folder,
            // and the scan of each second may not have come yet: the conductor judges on these
            // records what the snapshots showed, so they must hold all the folder holds now
            Request::Events { since } => {
                inner.scan();
                Ok(json!(self.events(since)))
            }
            Request::Clock => Ok(json!(self.clock())),
            Request::RemoveRun { run } => {
                let run = RunId::parse(&run).map_err(|e| e.to_string())?;
                inner.probe.remove_run(&run).map_err(|e| e.to_string())?;
                Ok(json!({}))
            }
            command => {
                inner.check(&command)?;
                inner.schedule(command);
                Ok(json!({ "accepted": true }))
            }
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let run = self.inner.context().map(|c| c.run);
        Snapshot {
            entries: run
                .map(|r| self.inner.probe.snapshot(&r))
                .unwrap_or_default(),
            runs: self.inner.probe.runs(),
        }
    }

    /// The records of the current run from the sequence number `since` on.
    pub fn events(&self, since: u64) -> Vec<Event> {
        let state = self.inner.state.lock().unwrap();
        let run = state.context.as_ref().map(|c| c.run.as_str().to_string());
        state
            .events
            .iter()
            .filter(|e| e.seq >= since && Some(&e.run) == run.as_ref())
            .cloned()
            .collect()
    }

    pub fn clock(&self) -> ClockReading {
        ClockReading {
            t_local: now_ms(),
            os: std::env::consts::OS.to_string(),
        }
    }
}

fn spawn_worker(weak: Weak<Inner>) {
    std::thread::spawn(move || {
        while let Some(inner) = weak.upgrade() {
            if let Some(job) = inner.next_due() {
                inner.execute(job.request);
            }
        }
    });
}

fn spawn_scan(weak: Weak<Inner>) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(SCAN_EVERY);
            let Some(inner) = weak.upgrade() else { break };
            inner.scan();
        }
    });
}

/// The `before_hash` of a command: the hash, `absent`, or why the file could not be read.
fn before_text(result: Result<Option<String>, ProbeError>) -> String {
    match result {
        Ok(Some(hash)) => hash,
        Ok(None) => ABSENT.to_string(),
        Err(ProbeError::Io(e)) => format!("unreadable: {}", describe(&e)),
        Err(e) => format!("unreadable: {e}"),
    }
}

fn error_text(e: &ProbeError) -> String {
    match e {
        ProbeError::Io(e) => describe(e),
        ProbeError::Refused(why) => why.clone(),
        other => other.to_string(),
    }
}

/// A path of a command without the folder of the run in front.
fn in_run(path: &str) -> String {
    path.split_once('/')
        .map_or(path, |(_, rest)| rest)
        .to_string()
}

impl Inner {
    fn context(&self) -> Option<Context> {
        self.state.lock().unwrap().context.clone()
    }

    fn begin(&self, context: Context) -> Result<(), String> {
        let log = self.new_log_file(&context)?;
        let mut state = self.state.lock().unwrap();
        state.context = Some(context);
        state.log = Some(log);
        state.scanned.clear();
        Ok(())
    }

    /// A new JSONL file for the run: a restarted agent never writes over an old one (decision 7).
    fn new_log_file(&self, c: &Context) -> Result<File, String> {
        for n in 0.. {
            let suffix = if n == 0 {
                String::new()
            } else {
                format!("-{n}")
            };
            let path =
                self.log_folder
                    .join(format!("{}-{}{suffix}.jsonl", c.run.as_str(), c.device));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => return Ok(file),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("cannot write the log: {e}")),
            }
        }
        unreachable!()
    }

    fn check(&self, command: &Request) -> Result<(), String> {
        let context = self.context().ok_or("no run has begun")?;
        let run = &context.run;
        let check = |path: &str| {
            self.probe
                .resolve(run, path)
                .map(|_| ())
                .map_err(|e| e.to_string())
        };
        match command {
            Request::Write { path, content, .. } => {
                check(path)?;
                if content.size > self.limits.file {
                    return Err(format!(
                        "a write of {} bytes is over the limit of a file",
                        content.size
                    ));
                }
                Ok(())
            }
            Request::Rename { from, to, .. } => check(from).and(check(to)),
            Request::SetMtime { path, .. }
            | Request::SetHidden { path, .. }
            | Request::Delete { path, .. } => check(path),
            _ => Err("not a command".to_string()),
        }
    }

    fn schedule(&self, request: Request) {
        let at = match &request {
            Request::Write { at, .. }
            | Request::SetMtime { at, .. }
            | Request::SetHidden { at, .. }
            | Request::Delete { at, .. }
            | Request::Rename { at, .. } => *at,
            _ => 0,
        };
        let mut queue = self.queue.lock().unwrap();
        let order = queue.1;
        queue.1 += 1;
        queue.0.push(Reverse(Job { at, order, request }));
        self.wake.notify_all();
    }

    /// The next job whose time has come, after waiting at most a little while.
    fn next_due(&self) -> Option<Job> {
        let mut queue = self.queue.lock().unwrap();
        let wait = match queue.0.peek() {
            Some(Reverse(job)) if job.at <= now_ms() => return queue.0.pop().map(|Reverse(j)| j),
            Some(Reverse(job)) => Duration::from_millis((job.at - now_ms()).clamp(1, 100) as u64),
            None => Duration::from_millis(100),
        };
        let _ = self.wake.wait_timeout(queue, wait).unwrap();
        None
    }

    fn execute(&self, request: Request) {
        let Some(c) = self.context() else { return };
        let run = &c.run;
        let probe = &self.probe;
        let (detail, path, result) = match &request {
            Request::Write {
                path,
                content,
                mode,
                mtime,
                ..
            } => {
                let before = before_text(probe.hash_of(run, path));
                let bytes = framing::framed(&content.label, content.size);
                let result = self
                    .take_quota(bytes.len() as u64)
                    .and_then(|()| probe.write(run, path, &bytes, *mode, *mtime));
                ("write", path, result.map(|()| (before, None)))
            }
            Request::Delete { path, .. } => {
                let before = before_text(probe.hash_of(run, path));
                (
                    "delete",
                    path,
                    probe.delete(run, path).map(|()| (before, None)),
                )
            }
            Request::Rename { from, to, .. } => {
                let before = before_text(probe.hash_of(run, from));
                (
                    "rename",
                    from,
                    probe
                        .rename(run, from, to)
                        .map(|()| (before, Some(in_run(to)))),
                )
            }
            Request::SetMtime { path, mtime, .. } => {
                let before = before_text(probe.hash_of(run, path));
                (
                    "set_mtime",
                    path,
                    probe.set_mtime(run, path, *mtime).map(|()| (before, None)),
                )
            }
            Request::SetHidden { path, .. } => {
                let before = before_text(probe.hash_of(run, path));
                (
                    "set_hidden",
                    path,
                    probe.set_hidden(run, path).map(|()| (before, None)),
                )
            }
            _ => return,
        };
        let mut event = blank(&c, Kind::Command, detail);
        event.path = Some(in_run(path));
        match result {
            Ok((before, to)) => {
                event.before_hash = Some(before);
                event.to = to;
                let looked = probe.look(run, request_target(&request));
                if let Ok((_, entry)) = looked {
                    event.size = entry.size;
                    event.hash = entry.hash;
                    event.mtime = entry.mtime;
                    event.hidden = Some(entry.hidden);
                }
            }
            Err(e) => {
                event.kind = Kind::Error;
                event.error = Some(error_text(&e));
            }
        }
        self.record(event);
    }

    /// Counts a write into the bytes of the day in the log folder, or refuses it over the limit.
    fn take_quota(&self, bytes: u64) -> Result<(), ProbeError> {
        let day = chrono::Local::now().format("%Y-%m-%d");
        let path = self.log_folder.join(format!("written-{day}.txt"));
        let used: u64 = fs::read_to_string(&path)
            .ok()
            .and_then(|t| t.trim().parse().ok())
            .unwrap_or(0);
        if used + bytes > self.limits.daily {
            return Err(ProbeError::Refused("quota".to_string()));
        }
        fs::write(&path, (used + bytes).to_string())?;
        Ok(())
    }

    fn on_notify(&self, result: notify::Result<notify::Event>) {
        let Some(c) = self.context() else { return };
        let event = match result {
            Ok(event) => event,
            Err(e) => {
                let mut overflow = blank(&c, Kind::Overflow, "error");
                overflow.error = Some(
                    e.to_string()
                        .replace(&self.probe.watched().display().to_string(), ""),
                );
                return self.record(overflow);
            }
        };
        // The reads of the agent itself make accesses: reading on them would never end. Only the
        // close of a file written is kept, as it tells that a write has ended
        let written = notify::event::AccessKind::Close(notify::event::AccessMode::Write);
        if matches!(event.kind, notify::EventKind::Access(kind) if kind != written) {
            return;
        }
        if event.need_rescan() {
            self.record(blank(&c, Kind::Overflow, "rescan"));
        }
        for path in &event.paths {
            let is_dir = std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir());
            // The folder of the run itself, when it arrives
            if is_dir && path == &self.probe.watched().join(c.run.as_str()) {
                self.read_inside(&c, "");
                continue;
            }
            let Some((run, rel)) = self.probe.locate(path) else {
                continue;
            };
            if run != c.run.as_str() {
                continue;
            }
            let mut notified = blank(&c, Kind::Notify, &format!("{:?}", event.kind));
            notified.path = Some(rel.clone());
            self.record(notified);
            if is_dir {
                self.read_inside(&c, &format!("{rel}/"));
            } else {
                self.read_now(&c, &rel);
            }
        }
    }

    /// Reads the files under a folder that has just appeared. The watcher watches a new folder
    /// only once it has seen it, so it never tells of the files that came with it.
    fn read_inside(&self, c: &Context, prefix: &str) {
        for entry in self.probe.snapshot(&c.run) {
            if entry.kind == EntryKind::File && entry.path.starts_with(prefix) {
                self.read_now(c, &entry.path);
            }
        }
    }

    /// Reads a file right after its notification, so that a temporary file or a part of a
    /// content is seen before it goes (decision 5).
    fn read_now(&self, c: &Context, rel: &str) {
        let mut read = blank(c, Kind::Read, "read");
        read.path = Some(rel.to_string());
        match self
            .probe
            .look(&c.run, &format!("{}/{rel}", c.run.as_str()))
        {
            Ok((Some(bytes), entry)) => {
                read.intact = Some(framing::is_intact(&bytes));
                read.size = entry.size;
                read.hash = entry.hash;
                read.mtime = entry.mtime;
                read.hidden = Some(entry.hidden);
            }
            Ok((None, _)) => return,
            Err(e) => read.error = Some(error_text(&e)),
        }
        self.record(read);
    }

    /// Records what changed in the folder of the run since the last scan.
    fn scan(&self) {
        let _one = self.scanning.lock().unwrap();
        let Some(c) = self.context() else { return };
        let entries = self.probe.snapshot(&c.run);
        let before = std::mem::take(&mut self.state.lock().unwrap().scanned);
        let mut now = BTreeMap::new();
        for entry in entries {
            let detail = match before.get(&entry.path) {
                None => Some("appeared"),
                Some(hash) if *hash != entry.hash => Some("changed"),
                Some(_) => None,
            };
            now.insert(entry.path.clone(), entry.hash.clone());
            if let Some(detail) = detail {
                let mut scanned = blank(&c, Kind::Scan, detail);
                scanned.hidden = Some(entry.hidden);
                scanned.size = entry.size;
                scanned.mtime = entry.mtime;
                scanned.error = entry.error;
                scanned.hash = if entry.kind == EntryKind::File {
                    entry.hash
                } else {
                    None
                };
                scanned.path = Some(entry.path);
                self.record(scanned);
            }
        }
        for path in before.keys().filter(|p| !now.contains_key(*p)) {
            let mut gone = blank(&c, Kind::Scan, "gone");
            gone.path = Some(path.clone());
            self.record(gone);
        }
        let mut state = self.state.lock().unwrap();
        if state.context.as_ref().map(|s| &s.run) == Some(&c.run) {
            state.scanned = now;
        }
    }

    fn record(&self, mut event: Event) {
        let mut state = self.state.lock().unwrap();
        event.seq = state.next_seq;
        state.next_seq += 1;
        if let Some(log) = state.log.as_mut()
            && let Ok(line) = serde_json::to_string(&event)
        {
            let _ = writeln!(log, "{line}");
        }
        state.events.push(event);
    }
}

/// The path whose file a command leaves: the new name of a rename.
fn request_target(request: &Request) -> &str {
    match request {
        Request::Rename { to, .. } => to,
        Request::Write { path, .. }
        | Request::Delete { path, .. }
        | Request::SetMtime { path, .. }
        | Request::SetHidden { path, .. } => path,
        _ => "",
    }
}

/// An event of the run with the time now and no other value.
fn blank(c: &Context, kind: Kind, detail: &str) -> Event {
    let t_local = now_ms();
    Event {
        seq: 0,
        run: c.run.as_str().to_string(),
        scene: c.scene.clone(),
        device: c.device.clone(),
        mode: c.mode,
        lan_sync: c.lan_sync,
        t_local,
        t_conductor: t_local - c.offset_ms,
        clock_error: c.clock_error_ms,
        kind,
        detail: detail.to_string(),
        path: None,
        to: None,
        size: None,
        hash: None,
        mtime: None,
        hidden: None,
        before_hash: None,
        intact: None,
        error: None,
    }
}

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
        let lines: Vec<crate::wire::Event> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert!(
            lines
                .iter()
                .any(|e| e.kind == Kind::Command && e.detail == "write")
        );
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
        // The watcher watches a new folder once it has seen it made
        std::thread::sleep(Duration::from_millis(200));
        let bytes = framing::framed("from B", 300);
        std::fs::write(folder.join("g.txt"), &bytes).unwrap();
        for _ in 0..300 {
            let events = s.agent.events(0);
            let full = Some(framing::hash(&bytes));
            let read = events.iter().find(|e| {
                e.kind == Kind::Read && e.path.as_deref() == Some("g.txt") && e.hash == full
            });
            if let Some(read) = read {
                assert_eq!(read.intact, Some(true));
                assert!(events.iter().any(|e| e.kind == Kind::Notify));
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the watcher did not read g.txt");
    }

    // 中身を持って現れたフォルダーは、見張りが中のファイルを知らせないので、現れた時に中を読む。回のフォルダーそのものも同じである。
    #[test]
    fn a_folder_that_arrives_with_files_is_read_at_once() {
        let s = setup(1_000_000);
        begin(&s.agent, "run-1");
        let outside = s._dropbox.path().join("ready");
        std::fs::create_dir_all(outside.join("sub")).unwrap();
        let bytes = framing::framed("ready", 300);
        std::fs::write(outside.join("a.txt"), &bytes).unwrap();
        std::fs::write(outside.join("sub").join("b.txt"), &bytes).unwrap();
        std::fs::rename(&outside, s._dropbox.path().join(PROBE_FOLDER).join("run-1")).unwrap();
        let full = Some(framing::hash(&bytes));
        let read = |path: &str| {
            s.agent
                .events(0)
                .iter()
                .any(|e| e.kind == Kind::Read && e.path.as_deref() == Some(path) && e.hash == full)
        };
        // Sooner than the scan, which runs each second
        for _ in 0..50 {
            if read("a.txt") && read("sub/b.txt") {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!(
            "the files of the folder were not read: {:?}",
            s.agent.events(0)
        );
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

    // 記録を返す前に走査するので、見張りが知らせなかったファイルも、次の走査を待たずに記録に載る。
    #[test]
    fn the_records_sent_to_the_conductor_hold_what_the_folder_holds_now() {
        let s = setup(1_000_000);
        let folder = s._dropbox.path().join(PROBE_FOLDER).join("run-1");
        std::fs::create_dir(&folder).unwrap();
        // Before the run begins, the watcher records nothing
        std::fs::write(folder.join("h.txt"), b"x").unwrap();
        begin(&s.agent, "run-1");
        let events: Vec<Event> =
            serde_json::from_value(s.agent.handle(Request::Events { since: 0 }).unwrap()).unwrap();
        let scanned: Vec<&str> = events
            .iter()
            .filter(|e| e.kind == Kind::Scan && e.detail == "appeared")
            .filter_map(|e| e.path.as_deref())
            .collect();
        assert_eq!(scanned, vec!["h.txt"]);
    }
}
