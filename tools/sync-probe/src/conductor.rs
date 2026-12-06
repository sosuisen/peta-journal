//! The conductor (`sync-probe run`, on spica): runs the scenes on the three agents, waits until
//! each run settles, judges it and writes the results (ADR 114, decisions 4, 5, 7 and 10). It
//! keeps the limits of decision 10 itself: the plan file counts the time and the bytes of each
//! day, and it rests and stops on its own.

use crate::agent::now_ms;
use crate::cli::{RunArgs, refuse_dropbox_name};
use crate::http::post;
use crate::judge::{Forms, RunFacts, RunJudgment, Verdict, judge};
use crate::scene::{Device, Role, Roles, Scene, Scenes, Settle};
use crate::wire::{ClockReading, Entry, Event, Kind, Mode, Request, Snapshot};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

/// The device whose agent removes the folder of each run (decision 3).
pub const REMOVER: &str = "spica";

/// The times and the limits of decisions 4, 5 and 10. The tests run the conductor with shorter
/// ones.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// From sending the commands of a phase to its start, for the commands to arrive.
    pub lead_ms: i64,
    pub poll_ms: i64,
    /// How long the snapshots must stay the same (decision 5).
    pub quiet_ms: i64,
    /// From the last command to the end of the wait (decision 5).
    pub settle_limit_ms: i64,
    /// From giving back the network to the end of the wait, in S22.
    pub manual_limit_ms: i64,
    /// The last part of the wait that tells "not delivered" from "not settled".
    pub final_window_ms: i64,
    /// The rest after each run.
    pub rest_ms: i64,
    /// After this much running, the conductor rests `block_rest_ms`.
    pub block_ms: i64,
    pub block_rest_ms: i64,
    pub daily_ms: i64,
    pub daily_bytes: u64,
    /// The largest error of a clock offset that the runs compare times with.
    pub clock_error_ms: i64,
    /// The delivery time for S4 until runs have measured one.
    pub default_delivery_ms: i64,
}

impl Timing {
    pub const ADR: Timing = Timing {
        lead_ms: 3_000,
        poll_ms: 1_000,
        quiet_ms: 30_000,
        settle_limit_ms: 10 * 60_000,
        manual_limit_ms: 30 * 60_000,
        final_window_ms: 5 * 60_000,
        rest_ms: 2 * 60_000,
        block_ms: 30 * 60_000,
        block_rest_ms: 30 * 60_000,
        daily_ms: 2 * 60 * 60_000,
        daily_bytes: 100 * 1024 * 1024,
        clock_error_ms: 50,
        default_delivery_ms: 5_000,
    };
}

/// One `clock` of an agent: when the conductor sent it, the time of the agent, and when the
/// answer came, the first and the last on the clock of the conductor.
#[derive(Debug, Clone, Copy)]
pub struct ClockSample {
    pub sent: i64,
    pub agent: i64,
    pub received: i64,
}

/// The offset of the agent's clock and its error, from the sample of the shortest round trip
/// (decision 4).
pub fn offset_of(samples: &[ClockSample]) -> Option<(i64, i64)> {
    let best = samples.iter().min_by_key(|s| s.received - s.sent)?;
    let rtt = best.received - best.sent;
    Some((best.agent - (best.sent + best.received) / 2, (rtt + 1) / 2))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettleEnd {
    Settled,
    /// No snapshot changed in the last part of the wait.
    NotDelivered,
    /// A snapshot kept changing to the end of the wait.
    NotSettled,
}

/// The names and hashes of the entries of each device.
type Listing = BTreeMap<String, Vec<(String, Option<String>)>>;

/// The wait for a phase to settle (decision 5).
pub struct Settling {
    from: i64,
    mode: Settle,
    limit_ms: i64,
    last: Option<Listing>,
    last_change: i64,
}

impl Settling {
    /// A wait that starts at the last command `from`.
    pub fn new(from: i64, mode: Settle, limit_ms: i64) -> Settling {
        Settling {
            from,
            mode,
            limit_ms,
            last: None,
            last_change: from,
        }
    }

    /// Takes the snapshots of the three devices at `now`, and tells how the wait ended, if it did.
    pub fn step(
        &mut self,
        snapshots: &BTreeMap<String, Vec<Entry>>,
        now: i64,
        t: &Timing,
    ) -> Option<SettleEnd> {
        let names: Listing = snapshots
            .iter()
            .map(|(d, es)| {
                (
                    d.clone(),
                    es.iter()
                        .map(|e| (e.path.clone(), e.hash.clone()))
                        .collect(),
                )
            })
            .collect();
        if self.last.as_ref() != Some(&names) {
            self.last_change = now;
            self.last = Some(names.clone());
        }
        let mut lists = names.values();
        let first = lists.next();
        let agree = self.mode == Settle::Stable || lists.all(|l| Some(l) == first);
        if agree && now - self.last_change >= t.quiet_ms {
            return Some(SettleEnd::Settled);
        }
        if now - self.from >= self.limit_ms {
            return Some(if now - self.last_change >= t.final_window_ms {
                SettleEnd::NotDelivered
            } else {
                SettleEnd::NotSettled
            });
        }
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pending,
    Running,
    Done,
    /// Stopped in the middle (decision 7): not judged, run again at the end of the plan.
    Interrupted,
    /// A file of a removed run came back during it (decision 3): not judged.
    Mixed,
    NotDelivered,
    NotSettled,
}

/// One run of the plan, with what it did and found.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanRun {
    pub scene: String,
    pub mode: Mode,
    pub lan_sync: bool,
    pub rep: u32,
    pub status: Status,
    pub run: Option<String>,
    /// The devices that played A, B and C.
    pub roles: Vec<String>,
    pub started_ms: Option<i64>,
    /// After the rest that follows the run (decision 10).
    pub ended_ms: Option<i64>,
    pub bytes: u64,
    /// From the last command to the end of the wait, the longest of the phases.
    pub settle_ms: Option<i64>,
    pub clock_uncertain: bool,
    pub judgment: Option<RunJudgment>,
    /// Why the conductor stopped the day after this run (decision 10).
    pub stop: Option<String>,
    pub note: Option<String>,
}

/// The runs of a selection of scenes, kept in `--out` (decision 7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub selection: String,
    pub runs: Vec<PlanRun>,
}

impl Plan {
    /// Each scene times its modes, LAN sync settings and repetitions. The runs without LAN sync
    /// come last, together, so that the developer switches LAN sync off and on once (decision 10).
    pub fn new(selection: &str, scenes: &[&Scene]) -> Plan {
        let mut runs: Vec<PlanRun> = Vec::new();
        for scene in scenes {
            for (mode, lan_sync) in scene.variants() {
                for rep in 0..scene.reps {
                    runs.push(PlanRun {
                        scene: scene.id.clone(),
                        mode,
                        lan_sync,
                        rep,
                        status: Status::Pending,
                        run: None,
                        roles: Vec::new(),
                        started_ms: None,
                        ended_ms: None,
                        bytes: scene.bytes(),
                        settle_ms: None,
                        clock_uncertain: false,
                        judgment: None,
                        stop: None,
                        note: None,
                    });
                }
            }
        }
        runs.sort_by_key(|r| !r.lan_sync);
        Plan {
            selection: selection.to_string(),
            runs,
        }
    }

    /// A run that was running when the conductor stopped is interrupted, and runs again at the
    /// end of the plan (decision 7).
    pub fn resume(&mut self) {
        let mut again = Vec::new();
        for run in self.runs.iter_mut().filter(|r| r.status == Status::Running) {
            run.status = Status::Interrupted;
            again.push(PlanRun {
                status: Status::Pending,
                run: None,
                roles: Vec::new(),
                started_ms: None,
                ended_ms: None,
                settle_ms: None,
                clock_uncertain: false,
                judgment: None,
                stop: None,
                note: None,
                ..run.clone()
            });
        }
        self.runs.extend(again);
    }
}

/// A day on the clock of the conductor, from its start to the start of the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Day {
    pub start_ms: i64,
    pub end_ms: i64,
}

impl Day {
    /// The local day of `ms`.
    pub fn of(ms: i64) -> Day {
        use chrono::{Local, TimeZone};
        let date = Local
            .timestamp_millis_opt(ms)
            .single()
            .map_or_else(|| Local::now().date_naive(), |t| t.date_naive());
        let start = |d: chrono::NaiveDate| {
            Local
                .from_local_datetime(&d.and_hms_opt(0, 0, 0).unwrap_or_default())
                .earliest()
                .map_or(ms, |t| t.timestamp_millis())
        };
        Day {
            start_ms: start(date),
            end_ms: start(date.succ_opt().unwrap_or(date)),
        }
    }

    fn holds(&self, ms: Option<i64>) -> bool {
        ms.is_some_and(|ms| (self.start_ms..self.end_ms).contains(&ms))
    }

    fn label(&self) -> String {
        local_time(self.start_ms, "%Y-%m-%d")
    }
}

fn local_time(ms: i64, format: &str) -> String {
    use chrono::{Local, TimeZone};
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map_or(String::new(), |t| t.format(format).to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gate {
    Go,
    /// The 30 minutes of rest after 30 minutes of running.
    RestUntil(i64),
    /// The day is over: its time or its bytes are used, or a stop happened.
    StopUntil(i64, String),
}

/// Whether the next run, which writes `bytes`, may start at `now` (decision 10).
pub fn gate(plan: &Plan, now: i64, day: Day, bytes: u64, t: &Timing) -> Gate {
    let mut today: Vec<&PlanRun> = plan
        .runs
        .iter()
        .filter(|r| day.holds(r.started_ms) && r.ended_ms.is_some())
        .collect();
    today.sort_by_key(|r| r.started_ms);
    if let Some(stopped) = today.iter().find_map(|r| r.stop.clone()) {
        return Gate::StopUntil(day.end_ms, stopped);
    }
    let length = |r: &PlanRun| r.ended_ms.unwrap_or_default() - r.started_ms.unwrap_or_default();
    if today.iter().map(|r| length(r)).sum::<i64>() >= t.daily_ms {
        return Gate::StopUntil(day.end_ms, "today's two hours are used".into());
    }
    if today.iter().map(|r| r.bytes).sum::<u64>() + bytes > t.daily_bytes {
        return Gate::StopUntil(
            day.end_ms,
            "the next run would write more than 100 MiB today".into(),
        );
    }
    // The running since the last rest of 30 minutes, and when the last run ended
    let mut block = 0;
    let mut last_end = None;
    for r in &today {
        if last_end.is_some_and(|end| r.started_ms.unwrap_or_default() - end >= t.block_rest_ms) {
            block = 0;
        }
        block += length(r);
        last_end = r.ended_ms;
    }
    match last_end {
        Some(end) if now - end < t.block_rest_ms && block >= t.block_ms => {
            Gate::RestUntil(end + t.block_rest_ms)
        }
        _ => Gate::Go,
    }
}

/// Whether a run that took `settle_ms` to settle took more than three times the median of the
/// first three runs of the day (decision 10).
pub fn too_slow(plan: &Plan, day: Day, settle_ms: i64) -> bool {
    let mut today: Vec<&PlanRun> = plan
        .runs
        .iter()
        .filter(|r| day.holds(r.started_ms) && r.settle_ms.is_some())
        .collect();
    today.sort_by_key(|r| r.started_ms);
    let mut first: Vec<i64> = today.iter().take(3).filter_map(|r| r.settle_ms).collect();
    if first.len() < 3 {
        return false;
    }
    first.sort();
    settle_ms > 3 * first[1]
}

/// `text` with every address of an agent replaced by the name of its device (decision 7).
pub fn redact(text: &str, agents: &[(String, SocketAddr)]) -> String {
    agents.iter().fold(text.to_string(), |t, (name, addr)| {
        t.replace(&addr.to_string(), name)
            .replace(&addr.ip().to_string(), name)
    })
}

/// A new id of a run, from the date and time and a number that differs on each call.
pub fn new_run_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos() as u64);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    let mixed =
        (nanos ^ (std::process::id() as u64) << 20 ^ n.wrapping_mul(0x9E37_79B9)) & 0xff_ffff;
    format!(
        "run-{}-{mixed:06x}{n}",
        local_time(now_ms(), "%Y%m%d-%H%M%S")
    )
}

/// The results of the runs of `day` in Markdown (decision 7).
pub fn summary(plan: &Plan, scenes: &Scenes, day: Day) -> String {
    let runs: Vec<&PlanRun> = plan
        .runs
        .iter()
        .filter(|r| day.holds(r.started_ms))
        .collect();
    let mut ids: Vec<&str> = Vec::new();
    for r in &runs {
        if !ids.contains(&r.scene.as_str()) {
            ids.push(&r.scene);
        }
    }
    let judged = |id: &str| -> Vec<&RunJudgment> {
        runs.iter()
            .filter(|r| r.scene == id && r.status == Status::Done)
            .filter_map(|r| r.judgment.as_ref())
            .collect()
    };
    let mut out = format!(
        "# sync-probe の結果 {}（{}）\n\n",
        day.label(),
        plan.selection
    );
    out.push_str("## 前提ごとの判定\n\n| 場面 | 前提 | 成り立った回数／判定した回数 | 判定しなかった回 |\n|---|---|---|---|\n");
    let mut candidates = Vec::new();
    for id in &ids {
        let js = judged(id);
        let mut varied = Vec::new();
        let premises: BTreeSet<u8> = js.iter().flat_map(|j| j.verdicts.keys().copied()).collect();
        for p in premises {
            let verdicts: Vec<&Verdict> = js.iter().filter_map(|j| j.verdicts.get(&p)).collect();
            let holds = verdicts.iter().filter(|v| ***v == Verdict::Holds).count();
            let fails = verdicts
                .iter()
                .filter(|v| matches!(v, Verdict::Fails(_)))
                .count();
            let not = verdicts.len() - holds - fails;
            out.push_str(&format!(
                "| {id} | {p} | {holds}/{} | {not} |\n",
                holds + fails
            ));
            if holds > 0 && fails > 0 {
                varied.push(format!("前提{p}"));
            }
        }
        if scenes.find(id).is_some_and(|s| s.premises.contains(&7)) && !js.is_empty() {
            let mut by_device: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
            for j in &js {
                for (d, c) in &j.mtime_classes {
                    by_device.entry(d).or_default().insert(c);
                }
            }
            let steady = by_device.values().all(|c| c.len() <= 1);
            out.push_str(&format!(
                "| {id} | 7 | {}/{} | 0 |\n",
                if steady { js.len() } else { 0 },
                js.len()
            ));
            if !steady {
                varied.push("前提7".into());
            }
        }
        let shapes: BTreeSet<&str> = js.iter().filter_map(|j| j.shape.as_deref()).collect();
        if shapes.len() > 1 {
            varied.push("形".into());
        }
        let copies: BTreeSet<&Vec<String>> = js.iter().map(|j| &j.copies).collect();
        if copies.len() > 1 {
            varied.push("競合コピー".into());
        }
        if !varied.is_empty() {
            candidates.push(format!("- {id}（{}）", varied.join("、")));
        }
    }
    out.push_str("\n## 回\n\n| 回 | 場面 | 書き方 | LAN同期 | 端末A | 状態 | 落ち着くまで（秒） | 時計 |\n|---|---|---|---|---|---|---|---|\n");
    for r in &runs {
        out.push_str(&format!(
            "| {} | {} | {:?} | {} | {} | {:?} | {} | {} |\n",
            r.run.as_deref().unwrap_or("-"),
            r.scene,
            r.mode,
            if r.lan_sync { "入" } else { "切" },
            r.roles.first().map_or("-", String::as_str),
            r.status,
            r.settle_ms
                .map_or("-".to_string(), |s| (s / 1000).to_string()),
            if r.clock_uncertain { "不確か" } else { "" },
        ));
        if let Some(stop) = &r.stop {
            out.push_str(&format!("|  | 止めた理由: {stop} |  |  |  |  |  |  |\n"));
        }
    }
    out.push_str("\n## 記録（判定しないもの）\n");
    for id in &ids {
        out.push_str(&records(id, &runs));
    }
    out.push_str("\n## 回数を増やす候補\n\n");
    if candidates.is_empty() {
        out.push_str("なし\n");
    } else {
        out.push_str(&candidates.join("\n"));
        out.push('\n');
    }
    out
}

/// The records of one scene that are not judged.
fn records(id: &str, runs: &[&PlanRun]) -> String {
    let mine: Vec<&&PlanRun> = runs
        .iter()
        .filter(|r| r.scene == id && r.status == Status::Done && r.judgment.is_some())
        .collect();
    let js = |lan: Option<bool>| -> Vec<&RunJudgment> {
        mine.iter()
            .filter(|r| lan.is_none_or(|l| r.lan_sync == l))
            .filter_map(|r| r.judgment.as_ref())
            .collect()
    };
    let all = js(None);
    let mut lines = Vec::new();
    let mut unique = |label: &str, values: Vec<String>| {
        let set: BTreeSet<String> = values.into_iter().filter(|v| !v.is_empty()).collect();
        if !set.is_empty() {
            lines.push(format!(
                "- {label}: {}",
                set.into_iter().collect::<Vec<_>>().join(" / ")
            ));
        }
    };
    unique(
        "競合コピー",
        all.iter().flat_map(|j| j.copies.clone()).collect(),
    );
    unique("形", all.iter().filter_map(|j| j.shape.clone()).collect());
    unique(
        "mtime",
        all.iter()
            .flat_map(|j| j.mtime_classes.iter().map(|(d, c)| format!("{d}: {c}")))
            .collect(),
    );
    unique(
        "名前",
        all.iter()
            .flat_map(|j| {
                j.names
                    .iter()
                    .map(|(d, n)| format!("{d}: {}", n.join(", ")))
            })
            .collect(),
    );
    unique(
        ".peta/が隠れていたか",
        all.iter()
            .flat_map(|j| j.hidden.iter().map(|(d, h)| format!("{d}: {h}")))
            .collect(),
    );
    unique(
        "外れた理由",
        all.iter()
            .flat_map(|j| {
                j.verdicts.values().filter_map(|v| {
                    if let Verdict::Fails(why) = v {
                        Some(why.clone())
                    } else {
                        None
                    }
                })
            })
            .collect(),
    );
    unique("メモ", all.iter().flat_map(|j| j.notes.clone()).collect());
    for (lan, label) in [(true, "LAN同期 入"), (false, "LAN同期 切")] {
        let part = js(Some(lan));
        if let Some(d) = spread(part.iter().flat_map(|j| j.delivery_ms.clone()).collect()) {
            lines.push(format!("- 届くまでの時間（ミリ秒、{label}）: {d}"));
        }
        if let Some(d) = spread(part.iter().flat_map(|j| j.only_one_ms.clone()).collect()) {
            lines.push(format!(
                "- 組の片方だけが届いていた間（ミリ秒、{label}）: {d}"
            ));
        }
        let swapped: u32 = part.iter().map(|j| j.swapped).sum();
        let total = swapped + part.iter().map(|j| j.in_order).sum::<u32>();
        if total > 0 {
            lines.push(format!(
                "- 書いた順と入れ替わって届いた数（{label}）: {swapped}/{total}"
            ));
        }
    }
    let same = all
        .iter()
        .filter(|j| j.pair_from_one_device == Some(true))
        .count();
    let apart = all
        .iter()
        .filter(|j| j.pair_from_one_device == Some(false))
        .count();
    if same + apart > 0 {
        lines.push(format!(
            "- 本来の名前に残った組: 同じ端末の版 {same}回、別々の端末の版 {apart}回"
        ));
    }
    let unreadable: u32 = all.iter().map(|j| j.unreadable).sum();
    if unreadable > 0 {
        lines.push(format!("- 読めなかった読み: {unreadable}"));
    }
    if lines.is_empty() {
        return String::new();
    }
    format!("\n### {id}\n\n{}\n", lines.join("\n"))
}

/// `min / median / max (n)` of the values.
fn spread(mut values: Vec<i64>) -> Option<String> {
    if values.is_empty() {
        return None;
    }
    values.sort();
    Some(format!(
        "{} / {} / {}（{}件）",
        values[0],
        values[values.len() / 2],
        values[values.len() - 1],
        values.len()
    ))
}

/// How the conductor tells the developer something and waits for Enter.
pub trait Operator {
    fn say(&mut self, message: &str);
    fn confirm(&mut self, message: &str);
}

fn sleep_until(ms: i64) {
    let wait = ms - now_ms();
    if wait > 0 {
        std::thread::sleep(Duration::from_millis(wait as u64));
    }
}

/// How the wait of a phase ended, with the last snapshots, whether a removed run came back,
/// and how long the wait took from the last command.
struct PhaseEnd {
    end: SettleEnd,
    snapshots: BTreeMap<String, Vec<Entry>>,
    mixed: bool,
    took: i64,
}

/// The conductor with its agents and its plan.
pub struct Conductor<'a> {
    agents: Vec<(String, SocketAddr)>,
    devices: Vec<Device>,
    scenes: Scenes,
    forms: Forms,
    out: PathBuf,
    plan: Plan,
    timing: Timing,
    operator: &'a mut dyn Operator,
    lan_sync: bool,
}

/// Runs the plan of `args` until it is done, or the day stops (decision 10).
pub fn run(args: &RunArgs, timing: Timing, operator: &mut dyn Operator) -> Result<(), String> {
    refuse_dropbox_name(&args.out)?;
    if args.agents.len() != 3 || !args.agents.iter().any(|(n, _)| n == REMOVER) {
        return Err(format!(
            "--agents needs three devices, {REMOVER} among them"
        ));
    }
    let scenes = Scenes::built_in();
    let selection = args.scenes.join(",");
    let selected: Vec<&Scene> = if args.scenes == ["all"] {
        scenes.all.iter().collect()
    } else {
        args.scenes
            .iter()
            .map(|id| scenes.find(id).ok_or(format!("no scene {id}")))
            .collect::<Result<_, _>>()?
    };
    fs::create_dir_all(&args.out)
        .map_err(|e| format!("cannot make {}: {e}", args.out.display()))?;
    let forms_path = args.out.join("forms.toml");
    let forms = match fs::read_to_string(&forms_path) {
        Ok(text) => Forms::parse(&text).map_err(|e| format!("forms.toml: {e}"))?,
        Err(_) => Forms::default(),
    };
    let plan_path = args
        .out
        .join(format!("plan-{}.json", selection.replace(',', "-")));
    let plan = match fs::read_to_string(&plan_path) {
        Ok(text) if args.resume => {
            let mut plan: Plan =
                serde_json::from_str(&text).map_err(|e| format!("{}: {e}", plan_path.display()))?;
            plan.resume();
            plan
        }
        Ok(_) => {
            return Err(format!(
                "{} exists: continue it with --resume",
                plan_path.display()
            ));
        }
        Err(_) if args.resume => return Err(format!("no plan to resume: {}", plan_path.display())),
        Err(_) => Plan::new(&selection, &selected),
    };
    let mut conductor = Conductor {
        agents: args.agents.clone(),
        devices: Vec::new(),
        scenes: scenes.clone(),
        forms,
        out: args.out.clone(),
        plan,
        timing,
        operator,
        lan_sync: true,
    };
    conductor.save()?;
    conductor.devices = conductor.devices()?;
    conductor.remove_leftovers()?;
    let result = conductor.run_plan();
    if !conductor.lan_sync {
        conductor
            .operator
            .say("3台のDropboxで、LAN同期を入れ直してください。");
    }
    conductor.write_summary()?;
    result
}

impl Conductor<'_> {
    fn plan_path(&self) -> PathBuf {
        self.out.join(format!(
            "plan-{}.json",
            self.plan.selection.replace(',', "-")
        ))
    }

    fn save(&self) -> Result<(), String> {
        let text = serde_json::to_string_pretty(&self.plan).map_err(|e| e.to_string())?;
        fs::write(self.plan_path(), text).map_err(|e| format!("cannot write the plan: {e}"))
    }

    fn file_name(&self, day: Day, suffix: &str) -> PathBuf {
        self.out.join(format!(
            "{}-{}{suffix}",
            day.label(),
            self.plan.selection.replace(',', "-")
        ))
    }

    fn write_summary(&self) -> Result<(), String> {
        let day = Day::of(now_ms());
        let text = redact(&summary(&self.plan, &self.scenes, day), &self.agents);
        fs::write(self.file_name(day, ".md"), text)
            .map_err(|e| format!("cannot write the results: {e}"))
    }

    fn call(&self, name: &str, request: &Request) -> Result<serde_json::Value, String> {
        let addr = self
            .agents
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, a)| *a)
            .ok_or(format!("no agent {name}"))?;
        post(addr, request, Duration::from_secs(10))
            .map_err(|e| redact(&format!("{name}: {e}"), &self.agents))
    }

    fn ask<T: serde::de::DeserializeOwned>(
        &self,
        name: &str,
        request: &Request,
    ) -> Result<T, String> {
        serde_json::from_value(self.call(name, request)?).map_err(|e| format!("{name}: {e}"))
    }

    fn snapshots(&self) -> Result<BTreeMap<String, Snapshot>, String> {
        self.agents
            .iter()
            .map(|(n, _)| Ok((n.clone(), self.ask(n, &Request::Snapshot)?)))
            .collect()
    }

    /// The devices in the order of `--agents`, with the OS their agents report.
    fn devices(&self) -> Result<Vec<Device>, String> {
        self.agents
            .iter()
            .map(|(name, _)| {
                let reading: ClockReading = self.ask(name, &Request::Clock)?;
                Ok(Device {
                    name: name.clone(),
                    os: reading.os,
                })
            })
            .collect()
    }

    /// Ten clocks, measured again up to three times while the error is over the limit
    /// (decision 4). Returns the offset, the error, and whether it stayed over the limit.
    fn measure(&self, name: &str) -> Result<(i64, i64, bool), String> {
        let mut last = (0, i64::MAX);
        for _ in 0..4 {
            let mut samples = Vec::new();
            for _ in 0..10 {
                let sent = now_ms();
                let reading: ClockReading = self.ask(name, &Request::Clock)?;
                samples.push(ClockSample {
                    sent,
                    agent: reading.t_local,
                    received: now_ms(),
                });
            }
            last = offset_of(&samples).unwrap_or(last);
            if last.1 <= self.timing.clock_error_ms {
                return Ok((last.0, last.1, false));
            }
        }
        Ok((last.0, last.1, true))
    }

    /// Removes the run folders that a stopped run left, and waits until they are gone from the
    /// three devices (decision 7).
    fn remove_leftovers(&mut self) -> Result<(), String> {
        let snapshots = self.snapshots()?;
        let leftovers: BTreeSet<String> = snapshots.values().flat_map(|s| s.runs.clone()).collect();
        for run in leftovers {
            self.operator
                .say(&format!("前の回のフォルダー {run} を消します。"));
            let _ = self.call(REMOVER, &Request::RemoveRun { run: run.clone() });
            if !self.wait_gone(&run)? {
                return Err(format!("{run} did not go from the three devices"));
            }
        }
        Ok(())
    }

    fn wait_gone(&self, run: &str) -> Result<bool, String> {
        let start = now_ms();
        while now_ms() - start < self.timing.settle_limit_ms {
            if self
                .snapshots()?
                .values()
                .all(|s| !s.runs.iter().any(|r| r == run))
            {
                return Ok(true);
            }
            std::thread::sleep(Duration::from_millis(self.timing.poll_ms as u64));
        }
        Ok(false)
    }

    fn run_plan(&mut self) -> Result<(), String> {
        while let Some(index) = self
            .plan
            .runs
            .iter()
            .position(|r| r.status == Status::Pending)
        {
            let now = now_ms();
            match gate(
                &self.plan,
                now,
                Day::of(now),
                self.plan.runs[index].bytes,
                &self.timing,
            ) {
                Gate::Go => {}
                Gate::RestUntil(until) => {
                    self.operator.say(&format!(
                        "30分回したので、{}まで休みます。",
                        local_time(until, "%H:%M")
                    ));
                    sleep_until(until);
                    continue;
                }
                Gate::StopUntil(until, why) => {
                    self.operator.say(&format!(
                        "今日の回を止めます（{why}）。Dropboxのアプリに知らせが出ていないかを見て、{}以降に --resume で続けてください。",
                        local_time(until, "%Y-%m-%d %H:%M")
                    ));
                    return Ok(());
                }
            }
            if self.plan.runs[index].lan_sync != self.lan_sync {
                self.lan_sync = self.plan.runs[index].lan_sync;
                let what = if self.lan_sync {
                    "入れて"
                } else {
                    "切って"
                };
                self.operator.confirm(&format!(
                    "3台のDropboxで、LAN同期を{what}から、Enterを押してください。"
                ));
            }
            if let Err(why) = self.run_one(index) {
                let run = &mut self.plan.runs[index];
                run.status = Status::Interrupted;
                run.note = Some(why.clone());
                self.save()?;
                return Err(format!("the run was interrupted: {why}"));
            }
            self.write_summary()?;
        }
        self.operator.say("計画の回を、すべて回しました。");
        Ok(())
    }

    /// The median of the delivery times that the runs have measured, for S4.
    fn delivery_ms(&self) -> i64 {
        let mut times: Vec<i64> = self
            .plan
            .runs
            .iter()
            .filter_map(|r| r.judgment.as_ref())
            .flat_map(|j| j.delivery_ms.clone())
            .collect();
        times.sort();
        times
            .get(times.len() / 2)
            .copied()
            .unwrap_or(self.timing.default_delivery_ms)
    }

    fn run_one(&mut self, index: usize) -> Result<(), String> {
        let t = self.timing;
        let planned_run = self.plan.runs[index].clone();
        let scene = self
            .scenes
            .find(&planned_run.scene)
            .cloned()
            .ok_or("no such scene")?;
        let roles = scene.roles(&self.devices, planned_run.rep)?;
        let id = new_run_id();
        {
            let run = &mut self.plan.runs[index];
            run.status = Status::Running;
            run.run = Some(id.clone());
            run.started_ms = Some(now_ms());
            run.roles = [Role::A, Role::B, Role::C]
                .iter()
                .map(|r| roles.device(*r).to_string())
                .collect();
        }
        self.save()?;
        self.operator.say(&format!(
            "{} を回します（{}、{:?}）。",
            scene.id, id, planned_run.mode
        ));
        let mut offsets = BTreeMap::new();
        let mut uncertain = false;
        for (name, _) in self.agents.clone() {
            let (offset, error, over) = self.measure(&name)?;
            uncertain |= over;
            self.call(
                &name,
                &Request::Begin {
                    run: id.clone(),
                    scene: scene.id.clone(),
                    device: name.clone(),
                    mode: planned_run.mode,
                    lan_sync: planned_run.lan_sync,
                    offset_ms: offset,
                    clock_error_ms: error,
                },
            )?;
            offsets.insert(name, offset);
        }
        let mut settle_ms = 0;
        let mut finals = BTreeMap::new();
        let mut mixed = false;
        for phase in 0..scene.phases.len() {
            let PhaseEnd {
                end,
                snapshots,
                mixed: mixed_here,
                took,
            } = self.run_phase(&scene, phase, &id, &roles, planned_run.mode, &offsets)?;
            mixed |= mixed_here;
            settle_ms = settle_ms.max(took);
            if end != SettleEnd::Settled {
                let run = &mut self.plan.runs[index];
                run.status = if end == SettleEnd::NotDelivered {
                    Status::NotDelivered
                } else {
                    Status::NotSettled
                };
                run.stop = Some(format!("{:?} in phase {}", end, phase + 1));
                run.settle_ms = Some(settle_ms);
                run.ended_ms = Some(now_ms());
                return self.save();
            }
            finals = snapshots;
        }
        let mut events = BTreeMap::new();
        for (name, _) in &self.agents {
            let list: Vec<Event> = self.ask(name, &Request::Events { since: 0 })?;
            events.insert(name.clone(), list);
        }
        let judgment = judge(&RunFacts {
            scene: &scene,
            roles: &roles,
            events: &events,
            finals: &finals,
            clock_uncertain: uncertain,
            forms: &self.forms,
        });
        if judgment
            .verdicts
            .values()
            .any(|v| matches!(v, Verdict::Fails(_)))
        {
            self.keep_failed(&id, &judgment, &events)?;
        }
        let error = events
            .values()
            .flatten()
            .find(|e| e.kind == Kind::Error && e.error.as_deref() != Some("sharing_violation"));
        let mut stop = error.map(|e| {
            format!(
                "{} recorded an error: {} {}",
                e.device,
                e.detail,
                e.error.clone().unwrap_or_default()
            )
        });
        self.call(REMOVER, &Request::RemoveRun { run: id.clone() })?;
        if !self.wait_gone(&id)? {
            stop = Some(format!("{id} did not go from the three devices"));
        }
        let day = Day::of(now_ms());
        if stop.is_none() && too_slow(&self.plan, day, settle_ms) {
            stop = Some(format!(
                "the run took {} s to settle, over three times the first runs of the day",
                settle_ms / 1000
            ));
        }
        {
            let run = &mut self.plan.runs[index];
            run.status = if mixed { Status::Mixed } else { Status::Done };
            run.settle_ms = Some(settle_ms);
            run.clock_uncertain = uncertain;
            run.judgment = Some(judgment);
            run.stop = stop;
        }
        self.save()?;
        sleep_until(now_ms() + t.rest_ms);
        self.plan.runs[index].ended_ms = Some(now_ms());
        self.save()
    }

    /// Sends the commands of a phase, waits for the manual steps, and waits until it settles.
    /// Returns how the wait ended, the last snapshots, whether a removed run came back, and
    /// how long the wait took from the last command.
    fn run_phase(
        &mut self,
        scene: &Scene,
        phase: usize,
        id: &str,
        roles: &Roles,
        mode: Mode,
        offsets: &BTreeMap<String, i64>,
    ) -> Result<PhaseEnd, String> {
        let t = self.timing;
        let planned = scene.plan(phase, id, roles, mode, self.delivery_ms());
        let manual = scene.phases[phase].manual.clone();
        let lead = manual.as_ref().map_or(t.lead_ms, |m| m.lead_ms);
        let start = now_ms() + lead;
        for p in &planned {
            self.call(
                &p.device,
                &p.request(start + p.delay_ms + offsets[&p.device]),
            )?;
        }
        let last_at = start + planned.iter().map(|p| p.delay_ms).max().unwrap_or(0);
        let mut limit = t.settle_limit_ms;
        if let Some(m) = &manual {
            let fill = |text: &str| {
                text.replace("{C}", roles.device(Role::C))
                    .replace("{lead}", &(lead / 1000).to_string())
            };
            self.operator.confirm(&fill(&m.before));
            if now_ms() > start {
                return Err("Enter came after the commands had run".into());
            }
            sleep_until(last_at + m.wait_after_ms);
            self.operator.confirm(&fill(&m.after));
            limit = t.manual_limit_ms;
        }
        sleep_until(last_at);
        let from = now_ms();
        let earlier: BTreeSet<String> = self
            .plan
            .runs
            .iter()
            .filter_map(|r| r.run.clone())
            .filter(|r| r != id)
            .collect();
        let mut settling = Settling::new(from, scene.settle, limit);
        let mut mixed = false;
        loop {
            let now = now_ms();
            match self.snapshots() {
                Ok(snapshots) => {
                    mixed |= snapshots
                        .values()
                        .any(|s| s.runs.iter().any(|r| earlier.contains(r)));
                    let entries: BTreeMap<String, Vec<Entry>> =
                        snapshots.into_iter().map(|(n, s)| (n, s.entries)).collect();
                    if let Some(end) = settling.step(&entries, now, &t) {
                        return Ok(PhaseEnd {
                            end,
                            snapshots: entries,
                            mixed,
                            took: now - last_at,
                        });
                    }
                }
                Err(e) if now - from >= limit => return Err(e),
                Err(_) => {}
            }
            std::thread::sleep(Duration::from_millis(t.poll_ms as u64));
        }
    }

    /// Keeps the records of a run that failed a premise, next to the results (decision 7).
    fn keep_failed(
        &self,
        id: &str,
        judgment: &RunJudgment,
        events: &BTreeMap<String, Vec<Event>>,
    ) -> Result<(), String> {
        let path = self.file_name(Day::of(now_ms()), "-failed.jsonl");
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| e.to_string())?;
        let head = serde_json::json!({ "run": id, "judgment": judgment });
        let mut text = redact(&head.to_string(), &self.agents);
        text.push('\n');
        for event in events.values().flatten() {
            text.push_str(&redact(
                &serde_json::to_string(event).map_err(|e| e.to_string())?,
                &self.agents,
            ));
            text.push('\n');
        }
        file.write_all(text.as_bytes()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::judge::{RunJudgment, Verdict};
    use crate::scene::Scenes;
    use crate::wire::{Entry, EntryKind, Mode};
    use std::collections::BTreeMap;

    const MIN: i64 = 60_000;

    fn timing() -> Timing {
        Timing::ADR
    }

    // 往復のいちばん短かった1回で、agentの時刻から、送った時刻と受けた時刻の真ん中を引いた値をずれとし、誤差はその往復の半分である。
    #[test]
    fn the_offset_comes_from_the_shortest_round_trip() {
        let samples = [
            ClockSample {
                sent: 1000,
                agent: 6050,
                received: 1100,
            },
            ClockSample {
                sent: 2000,
                agent: 7010,
                received: 2021,
            },
            ClockSample {
                sent: 3000,
                agent: 8040,
                received: 3060,
            },
        ];
        assert_eq!(offset_of(&samples), Some((5000, 11)));
        assert_eq!(offset_of(&[]), None);
    }

    fn snapshot(entries: &[(&str, &str)]) -> Vec<Entry> {
        entries
            .iter()
            .map(|(p, h)| Entry {
                path: p.to_string(),
                kind: EntryKind::File,
                size: None,
                hash: Some(h.to_string()),
                mtime: None,
                hidden: false,
                error: None,
            })
            .collect()
    }

    fn three(
        a: &[(&str, &str)],
        b: &[(&str, &str)],
        c: &[(&str, &str)],
    ) -> BTreeMap<String, Vec<Entry>> {
        BTreeMap::from([
            ("a".into(), snapshot(a)),
            ("b".into(), snapshot(b)),
            ("c".into(), snapshot(c)),
        ])
    }

    // 3台が一致し、そのあと静かな時間のあいだ変わらなければ、落ち着いたとみなす。
    #[test]
    fn a_run_settles_when_the_three_agree_and_stay_quiet() {
        let t = timing();
        let mut s = Settling::new(0, Settle::Match, t.settle_limit_ms);
        let same = three(&[("f", "h")], &[("f", "h")], &[("f", "h")]);
        assert_eq!(s.step(&three(&[("f", "h")], &[], &[]), 1000, &t), None);
        assert_eq!(s.step(&same, 5000, &t), None);
        assert_eq!(s.step(&same, 5000 + t.quiet_ms - 1, &t), None);
        assert_eq!(
            s.step(&same, 5000 + t.quiet_ms, &t),
            Some(SettleEnd::Settled)
        );
    }

    // フォルダーが変わらないだけでは、3台が一致しない限り、落ち着いたとみなさない。
    #[test]
    fn a_quiet_folder_that_does_not_agree_has_not_settled() {
        let t = timing();
        let mut s = Settling::new(0, Settle::Match, t.settle_limit_ms);
        let apart = three(&[("f", "h")], &[("f", "h")], &[]);
        assert_eq!(s.step(&apart, 1000, &t), None);
        assert_eq!(s.step(&apart, 1000 + 2 * t.quiet_ms, &t), None);
    }

    // 名前が一致しえない場面では、静かな時間のあいだ変わらなければ、落ち着いたとみなす。
    #[test]
    fn a_stable_scene_settles_on_quiet_alone() {
        let t = timing();
        let mut s = Settling::new(0, Settle::Stable, t.settle_limit_ms);
        let apart = three(&[("f", "h")], &[("F", "h")], &[("f", "h")]);
        assert_eq!(s.step(&apart, 1000, &t), None);
        assert_eq!(
            s.step(&apart, 1000 + t.quiet_ms, &t),
            Some(SettleEnd::Settled)
        );
    }

    // 上限までに一致しなければ、最後の5分間に何も変わらなかったなら「届かなかった」、変わり続けたなら「落ち着かなかった」である。
    #[test]
    fn a_run_that_does_not_agree_by_the_limit_is_not_delivered_or_not_settled() {
        let t = timing();
        let apart = three(&[("f", "h")], &[], &[]);
        let mut still = Settling::new(0, Settle::Match, t.settle_limit_ms);
        assert_eq!(still.step(&apart, 0, &t), None);
        assert_eq!(
            still.step(&apart, t.settle_limit_ms, &t),
            Some(SettleEnd::NotDelivered)
        );
        let mut moving = Settling::new(0, Settle::Match, t.settle_limit_ms);
        assert_eq!(moving.step(&apart, 0, &t), None);
        let changed = three(&[("f", "h2")], &[], &[]);
        assert_eq!(moving.step(&changed, t.settle_limit_ms - 4 * MIN, &t), None);
        assert_eq!(
            moving.step(&changed, t.settle_limit_ms, &t),
            Some(SettleEnd::NotSettled)
        );
        let from = 60 * MIN;
        let mut later = Settling::new(from, Settle::Match, t.settle_limit_ms);
        assert_eq!(later.step(&apart, from, &t), None);
        assert_eq!(later.step(&apart, from + t.settle_limit_ms - 1, &t), None);
        assert_eq!(
            later.step(&apart, from + t.settle_limit_ms, &t),
            Some(SettleEnd::NotDelivered)
        );
    }

    fn scenes() -> Scenes {
        Scenes::built_in()
    }

    // 計画は、場面ごとに書き方とLAN同期の組と回数を並べ、LAN同期を切った回をまとめて最後に置く。
    #[test]
    fn a_plan_lists_every_run_with_the_runs_without_lan_sync_last() {
        let scenes = scenes();
        let selected: Vec<&Scene> = ["S5", "S6", "S7"]
            .iter()
            .map(|id| scenes.find(id).unwrap())
            .collect();
        let plan = Plan::new("S5,S6,S7", &selected);
        let shape: Vec<(String, Mode, bool, u32)> = plan
            .runs
            .iter()
            .map(|r| (r.scene.clone(), r.mode, r.lan_sync, r.rep))
            .collect();
        assert_eq!(shape.len(), 6 + 6 + 3);
        assert_eq!(shape[0], ("S5".into(), Mode::Direct, true, 0));
        assert_eq!(shape[3], ("S5".into(), Mode::Atomic, true, 0));
        assert!(shape[..12].iter().all(|s| s.2));
        assert!(shape[12..].iter().all(|s| s.0 == "S6" && !s.2));
        assert!(plan.runs.iter().all(|r| r.status == Status::Pending));
    }

    // 途中で止まった回は、中断と記録し、回し直す回を計画の最後に足す。
    #[test]
    fn resuming_marks_a_running_run_interrupted_and_adds_it_again_at_the_end() {
        let scenes = scenes();
        let mut plan = Plan::new("S7", &[scenes.find("S7").unwrap()]);
        let fresh = plan.runs[0].clone();
        let stopped = &mut plan.runs[0];
        stopped.status = Status::Running;
        stopped.run = Some("run-x".into());
        stopped.roles = vec!["spica".into(), "polaris".into(), "achernar".into()];
        stopped.started_ms = Some(MIN);
        stopped.ended_ms = Some(2 * MIN);
        stopped.settle_ms = Some(30_000);
        stopped.clock_uncertain = true;
        stopped.judgment = Some(RunJudgment::default());
        stopped.stop = Some("stopped".into());
        stopped.note = Some("note".into());
        plan.resume();
        assert_eq!(plan.runs[0].status, Status::Interrupted);
        assert_eq!(plan.runs.len(), 4);
        assert_eq!(plan.runs.last().unwrap(), &fresh);
    }

    fn done(started: i64, ended: i64, bytes: u64) -> PlanRun {
        let scenes = scenes();
        let mut run = Plan::new("S7", &[scenes.find("S7").unwrap()])
            .runs
            .remove(0);
        run.status = Status::Done;
        run.started_ms = Some(started);
        run.ended_ms = Some(ended);
        run.bytes = bytes;
        run
    }

    fn plan_of(runs: Vec<PlanRun>) -> Plan {
        Plan {
            selection: "S7".into(),
            runs,
        }
    }

    const DAY: Day = Day {
        start_ms: 0,
        end_ms: 24 * 60 * MIN,
    };

    // 上限に届いていなければ、次の回を始める。
    #[test]
    fn the_next_run_starts_within_the_limits() {
        let plan = plan_of(vec![done(0, 3 * MIN, 1000)]);
        assert_eq!(gate(&plan, 4 * MIN, DAY, 1000, &timing()), Gate::Go);
    }

    // 30分回したら、最後の回の終わりから30分休む。
    #[test]
    fn after_30_minutes_of_runs_the_conductor_rests_30_minutes() {
        let runs: Vec<PlanRun> = (0..10)
            .map(|i| done(i * 3 * MIN, (i + 1) * 3 * MIN, 0))
            .collect();
        let plan = plan_of(runs);
        assert_eq!(
            gate(&plan, 30 * MIN, DAY, 0, &timing()),
            Gate::RestUntil(60 * MIN)
        );
        assert_eq!(gate(&plan, 60 * MIN, DAY, 0, &timing()), Gate::Go);
    }

    // 回のあいだに30分休んでいれば、そこから新しく30分を数える。
    #[test]
    fn a_rest_of_30_minutes_between_runs_starts_a_new_block() {
        let plan = plan_of(vec![done(0, 20 * MIN, 0), done(60 * MIN, 75 * MIN, 0)]);
        assert_eq!(gate(&plan, 75 * MIN, DAY, 0, &timing()), Gate::Go);
        let close = plan_of(vec![done(0, 20 * MIN, 0), done(40 * MIN, 55 * MIN, 0)]);
        assert_eq!(
            gate(&close, 55 * MIN, DAY, 0, &timing()),
            Gate::RestUntil(85 * MIN)
        );
    }

    // 1日に回した時間が2時間に届いたら、その日は止まり、次の日から回せる。
    #[test]
    fn after_two_hours_a_day_the_conductor_stops_until_the_next_day() {
        let runs: Vec<PlanRun> = (0..4)
            .map(|i| done(i * 60 * MIN, i * 60 * MIN + 30 * MIN, 0))
            .collect();
        let plan = plan_of(runs);
        assert!(
            matches!(gate(&plan, 5 * 60 * MIN, DAY, 0, &timing()), Gate::StopUntil(t, _) if t == DAY.end_ms)
        );
    }

    // その日の書く量が100MiBを超える回は、始めない。
    #[test]
    fn a_run_that_would_pass_100_mib_a_day_does_not_start() {
        let plan = plan_of(vec![done(0, MIN, 100 * 1024 * 1024 - 10)]);
        assert!(matches!(
            gate(&plan, 40 * MIN, DAY, 11, &timing()),
            Gate::StopUntil(..)
        ));
        assert_eq!(gate(&plan, 40 * MIN, DAY, 10, &timing()), Gate::Go);
    }

    // 前の日の回は、その日の時間と量に数えない。
    #[test]
    fn the_runs_of_another_day_do_not_count() {
        let yesterday = Day {
            start_ms: -24 * 60 * MIN,
            end_ms: 0,
        };
        let plan = plan_of(
            (0..4)
                .map(|i| {
                    done(
                        yesterday.start_ms + i * 40 * MIN,
                        yesterday.start_ms + i * 40 * MIN + 30 * MIN,
                        0,
                    )
                })
                .collect(),
        );
        assert_eq!(gate(&plan, MIN, DAY, 0, &timing()), Gate::Go);
    }

    // その日に止める時が起きていたら、その日はもう回さない。
    #[test]
    fn a_day_with_a_stop_runs_nothing_more() {
        let mut run = done(0, MIN, 0);
        run.stop = Some("not delivered".into());
        assert!(matches!(
            gate(&plan_of(vec![run]), 40 * MIN, DAY, 0, &timing()),
            Gate::StopUntil(..)
        ));
    }

    // 落ち着くまでの時間が、その日の初めの3回の真ん中の値の3倍を超えたら、止める。
    #[test]
    fn a_settle_three_times_the_first_ones_of_the_day_is_a_stop() {
        let runs: Vec<PlanRun> = [40_000, 50_000, 60_000]
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let mut r = done(i as i64 * MIN, (i as i64 + 1) * MIN, 0);
                r.settle_ms = Some(*s);
                r
            })
            .collect();
        let mut plan = plan_of(runs);
        let mut yesterday = done(-60 * MIN, -59 * MIN, 0);
        yesterday.settle_ms = Some(1_000);
        let unsettled = done(0, MIN, 0);
        plan.runs.insert(0, yesterday);
        plan.runs.insert(0, unsettled);
        assert!(!too_slow(&plan, DAY, 150_000));
        assert!(too_slow(&plan, DAY, 150_001));
        assert!(!too_slow(&plan_of(vec![]), DAY, 1_000_000));
    }

    fn judged(scene: &str, verdicts: &[(u8, Verdict)], shape: Option<&str>) -> PlanRun {
        let scenes = scenes();
        let mut run = Plan::new(scene, &[scenes.find(scene).unwrap()])
            .runs
            .remove(0);
        run.status = Status::Done;
        run.started_ms = Some(0);
        run.ended_ms = Some(MIN);
        run.roles = vec!["spica".into(), "polaris".into(), "achernar".into()];
        run.judgment = Some(RunJudgment {
            verdicts: verdicts.iter().cloned().collect(),
            shape: shape.map(str::to_string),
            delivery_ms: vec![1200, 1800],
            ..RunJudgment::default()
        });
        run
    }

    // 結果の表は、前提ごとの成り立った回数と判定した回数、見た形、届くまでの時間を載せ、結果が回によって変わった場面を、回数を増やす候補に挙げる。
    #[test]
    fn the_summary_counts_the_verdicts_and_names_the_scenes_whose_results_vary() {
        let plan = Plan {
            selection: "S7".into(),
            runs: vec![
                judged(
                    "S7",
                    &[(2, Verdict::Holds), (5, Verdict::Holds)],
                    Some("f=B"),
                ),
                judged(
                    "S7",
                    &[(2, Verdict::Holds), (5, Verdict::Holds)],
                    Some("f=B; copy(f)=A"),
                ),
                judged(
                    "S7",
                    &[(2, Verdict::Fails("lost".into())), (5, Verdict::Holds)],
                    Some("f=B"),
                ),
            ],
        };
        let text = summary(&plan, &scenes(), DAY);
        assert!(text.contains("| S7 | 2 | 2/3 |"), "{text}");
        assert!(text.contains("| S7 | 5 | 3/3 |"), "{text}");
        assert!(text.contains("f=B; copy(f)=A"), "{text}");
        assert!(text.contains("1200"), "{text}");
        let candidates = text.split("## 回数を増やす候補").nth(1).unwrap();
        assert!(candidates.contains("S7"), "{text}");
    }

    // premise 7は、同じ端末で、同じ場面のどの回も同じ判定なら成り立つ。
    #[test]
    fn premise_7_holds_when_each_device_gets_one_class_in_every_run_of_a_scene() {
        let with = |classes: &[(&str, &str)]| {
            let mut run = judged("S12", &[], None);
            run.judgment.as_mut().unwrap().mtime_classes = classes
                .iter()
                .map(|(d, c)| (d.to_string(), c.to_string()))
                .collect();
            run
        };
        let steady = Plan {
            selection: "S12".into(),
            runs: vec![
                with(&[("polaris", "1 same")]),
                with(&[("polaris", "1 same")]),
            ],
        };
        assert!(summary(&steady, &scenes(), DAY).contains("| S12 | 7 | 2/2 |"));
        let varying = Plan {
            selection: "S12".into(),
            runs: vec![
                with(&[("polaris", "1 same")]),
                with(&[("polaris", "2 arrival")]),
            ],
        };
        assert!(summary(&varying, &scenes(), DAY).contains("| S12 | 7 | 0/2 |"));
    }

    // 記録に書く文は、agentのIPアドレスを端末名に置き換える。
    #[test]
    fn the_addresses_of_the_agents_become_their_names() {
        let agents = vec![("spica".to_string(), "192.168.1.10:47114".parse().unwrap())];
        assert_eq!(
            redact("cannot reach 192.168.1.10:47114 (192.168.1.10)", &agents),
            "cannot reach spica (spica)"
        );
    }

    // 回のidは、回のフォルダーの名前として使える形で、回ごとに違う。
    #[test]
    fn run_ids_are_valid_and_unique() {
        let a = new_run_id();
        let b = new_run_id();
        assert!(crate::probe_root::RunId::parse(&a).is_ok(), "{a}");
        assert_ne!(a, b);
    }
}
