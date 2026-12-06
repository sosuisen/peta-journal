//! The judgment of one run, premise by premise (ADR 114, decision 6, "前提ごとの判定"), and
//! what the run records without judging (premises 3 and 5 before their forms are decided, 4, 6,
//! 10 and 11).
//!
//! A version is the content of one write, known by its hash. A version was overwritten when a
//! later write, delete or rename of the same name was done by a device that had seen it there
//! (`before_hash`); such a version may be lost.

use crate::mtime;
use crate::scene::{Role, Roles, Scene};
use crate::wire::{Entry, EntryKind, Event, Kind};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The folder of the sync files of ADR 115, inside the run folder.
const SYNC_FOLDER: &str = ".peta/sync/";

/// Which version becomes the conflict copy, by the time of the writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CopyRule {
    Earlier,
    Later,
}

/// The forms that the developer decides from the first runs (premises 3 and 5). Until a form is
/// decided, its part of the judgment only records what the runs saw.
#[derive(Debug, Default)]
pub struct Forms {
    /// The names of the conflict copies (their last part).
    pub conflict_copy: Option<Regex>,
    pub copy_rule: Option<CopyRule>,
    /// For each scene, the shapes of its settled folder that count as the decided ones.
    pub shapes: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FormsFile {
    conflict_copy: Option<String>,
    copy_rule: Option<CopyRule>,
    #[serde(default)]
    shapes: BTreeMap<String, Vec<String>>,
}

impl Forms {
    pub fn parse(text: &str) -> Result<Forms, String> {
        let file: FormsFile = toml::from_str(text).map_err(|e| e.to_string())?;
        let conflict_copy = file
            .conflict_copy
            .map(|r| Regex::new(&r).map_err(|e| e.to_string()))
            .transpose()?;
        Ok(Forms {
            conflict_copy,
            copy_rule: file.copy_rule,
            shapes: file.shapes,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    Holds,
    Fails(String),
    NotJudged(String),
}

/// What one run judged and recorded.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunJudgment {
    /// By premise. Premises 4, 6 and 7 have no verdict here: 4 and 6 are only recorded, and 7
    /// compares the classes of all the runs of a scene.
    pub verdicts: BTreeMap<u8, Verdict>,
    /// Reads of B and C that failed, such as a sharing violation (premise 1).
    pub unreadable: u32,
    /// `<original name> -> <copy name> (<role>, written earlier|later)`.
    pub copies: Vec<String>,
    /// The settled folder, as `<name>=<role of the version>` or `<name>=absent` (premise 5).
    pub shape: Option<String>,
    /// The mtime class on each judged device (premise 7).
    pub mtime_classes: BTreeMap<String, String>,
    /// The names of the files on each device (premise 9).
    pub names: BTreeMap<String, Vec<String>>,
    /// How long only one file of a pair had arrived on B or C (premise 10).
    pub only_one_ms: Vec<i64>,
    /// How many times B or C saw two files in another order than A wrote them, or in the same
    /// order (premises 4 and 10).
    pub swapped: u32,
    pub in_order: u32,
    /// From A's write to the first sight on B or C (premise 6).
    pub delivery_ms: Vec<i64>,
    /// Whether the page file and the sync file left on their names came from one device, when
    /// two devices wrote the pair (premise 10).
    pub pair_from_one_device: Option<bool>,
    /// Whether `.peta/` is hidden on each device (premise 11).
    pub hidden: BTreeMap<String, bool>,
    pub notes: Vec<String>,
}

/// What the conductor collected of one run.
pub struct RunFacts<'a> {
    pub scene: &'a Scene,
    pub roles: &'a Roles,
    /// The records of each device.
    pub events: &'a BTreeMap<String, Vec<Event>>,
    /// The snapshot of each device once the run settled.
    pub finals: &'a BTreeMap<String, Vec<Entry>>,
    /// The clocks could not be measured well enough: the records that compare times are left out.
    pub clock_uncertain: bool,
    pub forms: &'a Forms,
}

/// One written version.
struct Version<'a> {
    event: &'a Event,
}

impl Version<'_> {
    fn hash(&self) -> &str {
        self.event.hash.as_deref().unwrap_or_default()
    }

    fn path(&self) -> &str {
        self.event.path.as_deref().unwrap_or_default()
    }
}

struct Judge<'a> {
    f: &'a RunFacts<'a>,
    versions: Vec<Version<'a>>,
    commands: Vec<&'a Event>,
    written: BTreeSet<String>,
    out: RunJudgment,
}

pub fn judge(facts: &RunFacts) -> RunJudgment {
    let commands: Vec<&Event> = facts
        .events
        .values()
        .flatten()
        .filter(|e| e.kind == Kind::Command && e.error.is_none())
        .collect();
    let versions: Vec<Version> = commands
        .iter()
        .filter(|e| e.detail == "write" && e.hash.is_some())
        .map(|e| Version { event: e })
        .collect();
    let written = commands
        .iter()
        .filter(|e| e.detail == "write" || e.detail == "rename")
        .filter_map(|e| {
            if e.detail == "rename" {
                e.to.clone()
            } else {
                e.path.clone()
            }
        })
        .collect();
    let mut j = Judge {
        f: facts,
        versions,
        commands,
        written,
        out: RunJudgment::default(),
    };
    j.run();
    j.out
}

impl<'a> Judge<'a> {
    fn run(&mut self) {
        let premises = self.f.scene.premises.clone();
        let has = |p: u8| premises.contains(&p);
        self.out.unreadable = self.unreadable();
        self.out.copies = self.copies().iter().map(|c| c.describe()).collect();
        if has(5) || has(11) {
            self.out.shape = Some(self.shape());
        }
        if has(9) {
            self.out.names = self.names();
        }
        self.out.hidden = self.hidden();
        if has(7) {
            self.classify_mtimes();
        }
        if !self.f.clock_uncertain {
            if has(4) {
                for in_order in self.order_seen() {
                    self.count_order(true, in_order);
                }
            }
            if has(6) {
                self.out.delivery_ms = self.delivery();
            }
            if has(10) {
                for (only_one, written_first, seen_first) in self.pairs_seen() {
                    self.out.only_one_ms.push(only_one);
                    self.count_order(written_first, seen_first);
                }
            }
        }
        if has(10) {
            self.out.pair_from_one_device = self.pair_from_one_device();
        }
        if self.f.scene.record_only {
            return;
        }
        for p in premises {
            let verdict = match p {
                1 => self.premise_1(|_| true),
                2 => self.versions_kept(|_| true),
                3 => self.premise_3(),
                5 => self.premise_5(),
                8 => self.premise_8(),
                9 => self.premise_9(),
                10 => self.premise_10(),
                11 => self.premise_11(),
                _ => continue,
            };
            self.out.verdicts.insert(p, verdict);
        }
    }

    fn device(&self, role: Role) -> &str {
        self.f.roles.device(role)
    }

    fn role_name(&self, device: &str) -> String {
        self.f
            .roles
            .role_of(device)
            .map_or("?".to_string(), |r| format!("{r:?}"))
    }

    fn events_of(&self, device: &str) -> &'a [Event] {
        self.f.events.get(device).map_or(&[], Vec::as_slice)
    }

    fn final_of(&self, device: &str) -> &'a [Entry] {
        self.f.finals.get(device).map_or(&[], Vec::as_slice)
    }

    /// The devices B and C, which receive what A writes.
    fn receivers(&self) -> [&str; 2] {
        [self.device(Role::B), self.device(Role::C)]
    }

    fn version_of(&self, hash: &str) -> Option<&Version<'a>> {
        self.versions.iter().find(|v| v.hash() == hash)
    }

    fn overwritten(&self, v: &Version) -> bool {
        self.commands.iter().any(|c| {
            matches!(c.detail.as_str(), "write" | "delete" | "rename")
                && c.path.as_deref() == Some(v.path())
                && c.before_hash.as_deref() == Some(v.hash())
        })
    }

    /// The first time `device` saw the version `hash`, by a read or a scan.
    fn first_seen(&self, device: &str, hash: &str) -> Option<&'a Event> {
        self.events_of(device)
            .iter()
            .filter(|e| {
                matches!(e.kind, Kind::Read | Kind::Scan) && e.hash.as_deref() == Some(hash)
            })
            .min_by_key(|e| e.t_local)
    }

    fn writes_of(&self, device: &str) -> Vec<&Version<'a>> {
        self.versions
            .iter()
            .filter(|v| v.event.device == device)
            .collect()
    }

    fn unreadable(&self) -> u32 {
        self.receivers()
            .iter()
            .flat_map(|d| self.events_of(d))
            .filter(|e| e.kind == Kind::Read && e.error.is_some())
            .count() as u32
    }

    /// Premise 1: every content that B and C read of a written name is intact and a written
    /// version. A read that failed is counted apart.
    fn premise_1(&self, inside: impl Fn(&str) -> bool) -> Verdict {
        for e in self.receivers().iter().flat_map(|d| self.events_of(d)) {
            let Some(path) = e.path.as_deref() else {
                continue;
            };
            if e.kind != Kind::Read
                || e.error.is_some()
                || !self.written.contains(path)
                || !inside(path)
            {
                continue;
            }
            let hash = e.hash.as_deref().unwrap_or_default();
            if e.intact != Some(true) {
                return Verdict::Fails(format!("{} read {path} in part", e.device));
            }
            if self.version_of(hash).is_none() {
                return Verdict::Fails(format!("{} read {path} as no written version", e.device));
            }
        }
        Verdict::Holds
    }

    /// Premise 2: every version that was not overwritten is, on each device, the content of a
    /// file of the run folder, by its name or as a conflict copy.
    fn versions_kept(&self, which: impl Fn(&Version) -> bool) -> Verdict {
        for v in self
            .versions
            .iter()
            .filter(|v| which(v) && !self.overwritten(v))
        {
            for (device, entries) in self.f.finals {
                if !entries.iter().any(|e| e.hash.as_deref() == Some(v.hash())) {
                    return Verdict::Fails(format!(
                        "the version of {} by {} is missing on {device}",
                        v.path(),
                        self.role_name(&v.event.device)
                    ));
                }
            }
        }
        Verdict::Holds
    }

    /// The conflict copies in the settled folder of A: files whose name was never written and
    /// whose content is a written version.
    fn copies(&self) -> Vec<Copy> {
        let entries = self.final_of(self.device(Role::A));
        entries
            .iter()
            .filter(|e| {
                e.kind == EntryKind::File
                    && !self.written.contains(&e.path)
                    && !is_temporary(&e.path)
            })
            .filter_map(|e| {
                let v = self.version_of(e.hash.as_deref()?)?;
                let kept = entries
                    .iter()
                    .find(|o| o.path == v.path())
                    .and_then(|o| self.version_of(o.hash.as_deref()?));
                let when = kept.map(|k| v.event.t_conductor.cmp(&k.event.t_conductor));
                Some(Copy {
                    original: v.path().to_string(),
                    name: e.path.clone(),
                    role: self.role_name(&v.event.device),
                    when,
                })
            })
            .collect()
    }

    /// Premise 3: the names of the copies match the decided expression, and the version that
    /// became the copy follows the decided rule.
    fn premise_3(&self) -> Verdict {
        if self.f.forms.conflict_copy.is_none() && self.f.forms.copy_rule.is_none() {
            return Verdict::NotJudged("the form of the conflict copies is not decided yet".into());
        }
        self.copies_follow_the_forms(&self.copies())
    }

    fn copies_follow_the_forms(&self, copies: &[Copy]) -> Verdict {
        for c in copies {
            if let Some(regex) = &self.f.forms.conflict_copy
                && !regex.is_match(last_part(&c.name))
            {
                return Verdict::Fails(format!(
                    "the copy name {} is not of the decided form",
                    c.name
                ));
            }
            if let (Some(rule), Some(when), false) =
                (self.f.forms.copy_rule, c.when, self.f.clock_uncertain)
            {
                let follows = match rule {
                    CopyRule::Earlier => when.is_lt(),
                    CopyRule::Later => when.is_gt(),
                };
                if !follows {
                    return Verdict::Fails(format!(
                        "the copy {} does not follow the decided rule",
                        c.name
                    ));
                }
            }
        }
        Verdict::Holds
    }

    /// The settled folder of A, as `<name>=<role>` of each file, `copy(<original>)=<role>` of each
    /// conflict copy and `<name>=absent` of each written name that is gone.
    fn shape(&self) -> String {
        let entries = self.final_of(self.device(Role::A));
        let role_of_hash = |hash: Option<&str>| {
            hash.and_then(|h| self.version_of(h))
                .map_or("?".to_string(), |v| self.role_name(&v.event.device))
        };
        let mut parts: Vec<String> = entries
            .iter()
            .filter(|e| e.kind == EntryKind::File && !is_temporary(&e.path))
            .map(|e| {
                let role = role_of_hash(e.hash.as_deref());
                if self.written.contains(&e.path) {
                    format!("{}={role}", e.path)
                } else {
                    let original = e
                        .hash
                        .as_deref()
                        .and_then(|h| self.version_of(h))
                        .map_or("?", |v| v.path());
                    format!("copy({original})={role}")
                }
            })
            .collect();
        for name in &self.written {
            if !entries.iter().any(|e| &e.path == name) {
                parts.push(format!("{name}=absent"));
            }
        }
        parts.sort();
        parts.join("; ")
    }

    /// Premise 5: the versions are kept as premise 2 asks, and the shape is a decided one.
    fn premise_5(&mut self) -> Verdict {
        let kept = self.versions_kept(|_| true);
        if kept != Verdict::Holds {
            return kept;
        }
        let shape = self.shape();
        match self.f.forms.shapes.get(&self.f.scene.id) {
            Some(decided) if !decided.contains(&shape) => {
                Verdict::Fails(format!("the shape \"{shape}\" is not a decided one"))
            }
            Some(_) => Verdict::Holds,
            None => {
                self.out.notes.push(
                    "premise 5: the shape is not decided yet; only the versions were judged".into(),
                );
                Verdict::Holds
            }
        }
    }

    /// Premise 7: the class of the mtime of the last write or set_mtime of A, on each judged device.
    fn classify_mtimes(&mut self) {
        let a = self.device(Role::A).to_string();
        let Some(last) = self
            .commands
            .iter()
            .filter(|c| c.device == a && matches!(c.detail.as_str(), "write" | "set_mtime"))
            .max_by_key(|c| (c.t_local, c.seq))
        else {
            return;
        };
        let path = last.path.clone().unwrap_or_default();
        let asked = self
            .f
            .scene
            .phases
            .iter()
            .flat_map(|p| &p.actions)
            .filter(|act| act.path == path && act.mtime.is_some())
            .filter_map(|act| act.mtime)
            .next_back();
        let Some(set) = asked.or(last.mtime) else {
            self.out
                .notes
                .push("premise 7: the mtime that A set is unknown".into());
            return;
        };
        for role in self.f.scene.judge_on.clone() {
            let device = self.device(role).to_string();
            let Some(entry) = self.final_of(&device).iter().find(|e| e.path == path) else {
                continue;
            };
            let Some(read) = entry.mtime else { continue };
            let seen = if device == a {
                Some(last.t_local)
            } else {
                entry
                    .hash
                    .as_deref()
                    .and_then(|h| self.first_seen(&device, h))
                    .map(|e| e.t_local)
            };
            let class = mtime::classify(set, read, seen.unwrap_or(i64::MIN / 2));
            self.out.mtime_classes.insert(device, class.to_string());
        }
    }

    /// Premise 8: from the first sight of the version before A's overwrite on, B and C never miss
    /// the file, and the temporary file of the overwrite never reaches them.
    fn premise_8(&self) -> Verdict {
        let a = self.device(Role::A);
        let Some(over) = self.writes_of(a).into_iter().rev().find(|v| {
            v.event
                .before_hash
                .as_deref()
                .is_some_and(|b| b != crate::wire::ABSENT)
        }) else {
            return Verdict::NotJudged("A overwrote no file".into());
        };
        let path = over.path();
        let previous = over.event.before_hash.as_deref().unwrap_or_default();
        let temporary = temporary_of(path);
        for device in self.receivers() {
            let mut events: Vec<&Event> = self.events_of(device).iter().collect();
            events.sort_by_key(|e| (e.t_local, e.seq));
            if events
                .iter()
                .any(|e| e.path.as_deref() == Some(temporary.as_str()))
            {
                return Verdict::Fails(format!("{temporary} reached {device}"));
            }
            let since = events.iter().position(|e| {
                e.path.as_deref() == Some(path) && e.hash.as_deref() == Some(previous)
            });
            for e in events.iter().skip(since.unwrap_or(events.len())) {
                let missing = e.path.as_deref() == Some(path)
                    && ((e.kind == Kind::Scan && e.detail == "gone")
                        || (e.kind == Kind::Read && e.error.as_deref() == Some("not_found")));
                if missing {
                    return Verdict::Fails(format!(
                        "{path} was missing on {device} during the overwrite"
                    ));
                }
            }
        }
        Verdict::Holds
    }

    fn names(&self) -> BTreeMap<String, Vec<String>> {
        self.f
            .finals
            .iter()
            .map(|(d, entries)| {
                let names = entries
                    .iter()
                    .filter(|e| e.kind == EntryKind::File)
                    .map(|e| e.path.clone())
                    .collect();
                (d.clone(), names)
            })
            .collect()
    }

    /// Premise 9: each written name that all three OSes can use, once it is anywhere, is on every
    /// device with the same bytes.
    fn premise_9(&self) -> Verdict {
        for name in self.written.iter().filter(|n| is_portable(n)) {
            let anywhere = self
                .f
                .finals
                .values()
                .any(|es| es.iter().any(|e| &e.path == name));
            if !anywhere {
                continue;
            }
            for (device, entries) in self.f.finals {
                if !entries.iter().any(|e| &e.path == name) {
                    return Verdict::Fails(format!(
                        "{name} is not on {device} with the same bytes"
                    ));
                }
            }
        }
        Verdict::Holds
    }

    fn pair(&self) -> Option<[&'a str; 2]> {
        self.f
            .scene
            .pair
            .as_ref()
            .map(|[p, s]| [p.as_str(), s.as_str()])
    }

    fn pair_writers(&self) -> BTreeSet<&'a str> {
        let Some(pair) = self.pair() else {
            return BTreeSet::new();
        };
        self.versions
            .iter()
            .filter(|v| pair.contains(&v.path()))
            .map(|v| v.event.device.as_str())
            .collect()
    }

    /// Premise 10: when only A wrote the pair, both files of A's last pair are on every device;
    /// when two devices wrote it, premise 2 holds for each of the two files.
    fn premise_10(&self) -> Verdict {
        let Some(pair) = self.pair() else {
            return Verdict::NotJudged("the scene names no pair".into());
        };
        if self.pair_writers().len() > 1 {
            return self.versions_kept(|v| pair.contains(&v.path()));
        }
        for path in pair {
            let Some(last) = self
                .writes_of(self.device(Role::A))
                .into_iter()
                .rfind(|v| v.path() == path)
            else {
                continue;
            };
            for (device, entries) in self.f.finals {
                if !entries
                    .iter()
                    .any(|e| e.path == path && e.hash.as_deref() == Some(last.hash()))
                {
                    return Verdict::Fails(format!("A's last {path} is not on {device}"));
                }
            }
        }
        Verdict::Holds
    }

    /// For each pair A wrote, on B and C: how long only one of the two files had arrived, and
    /// whether they arrived in the order A wrote them (written first, seen first).
    fn pairs_seen(&self) -> Vec<(i64, bool, bool)> {
        let Some([page, sync]) = self.pair() else {
            return Vec::new();
        };
        let writes = self.writes_of(self.device(Role::A));
        let pages = writes.iter().filter(|v| v.path() == page);
        let syncs: Vec<_> = writes.iter().filter(|v| v.path() == sync).collect();
        let mut seen = Vec::new();
        for device in self.receivers() {
            for (p, s) in pages.clone().zip(&syncs) {
                let (Some(seen_p), Some(seen_s)) = (
                    self.first_seen(device, p.hash()),
                    self.first_seen(device, s.hash()),
                ) else {
                    continue;
                };
                let written_page_first =
                    (p.event.t_local, p.event.seq) <= (s.event.t_local, s.event.seq);
                seen.push((
                    (seen_p.t_local - seen_s.t_local).abs(),
                    written_page_first,
                    seen_p.t_local <= seen_s.t_local,
                ));
            }
        }
        seen
    }

    fn count_order(&mut self, written_first: bool, seen_first: bool) {
        if written_first == seen_first {
            self.out.in_order += 1;
        } else {
            self.out.swapped += 1;
        }
    }

    fn pair_from_one_device(&self) -> Option<bool> {
        let [page, sync] = self.pair()?;
        if self.pair_writers().len() < 2 {
            return None;
        }
        let entries = self.final_of(self.device(Role::A));
        let writer = |path: &str| {
            let hash = entries.iter().find(|e| e.path == path)?.hash.as_deref()?;
            Some(self.version_of(hash)?.event.device.clone())
        };
        Some(writer(page)? == writer(sync)?)
    }

    /// Premise 4: whether B and C saw each two files that A wrote one after the other in that
    /// order, one value for each such two files.
    fn order_seen(&self) -> Vec<bool> {
        let writes = self.writes_of(self.device(Role::A));
        let mut seen = Vec::new();
        for device in self.receivers() {
            for w in writes.windows(2) {
                if w[0].path() == w[1].path() {
                    continue;
                }
                let (Some(first), Some(second)) = (
                    self.first_seen(device, w[0].hash()),
                    self.first_seen(device, w[1].hash()),
                ) else {
                    continue;
                };
                seen.push(first.t_conductor <= second.t_conductor);
            }
        }
        seen
    }

    /// Premise 6: the time from each write of A to its first sight on B and C.
    fn delivery(&self) -> Vec<i64> {
        let writes = self.writes_of(self.device(Role::A));
        let mut times = Vec::new();
        for device in self.receivers() {
            for w in &writes {
                if let Some(seen) = self.first_seen(device, w.hash()) {
                    times.push(seen.t_conductor - w.event.t_conductor);
                }
            }
        }
        times
    }

    fn hidden(&self) -> BTreeMap<String, bool> {
        self.f
            .finals
            .iter()
            .filter_map(|(d, entries)| {
                let peta = entries.iter().find(|e| e.path == ".peta")?;
                Some((d.clone(), peta.hidden))
            })
            .collect()
    }

    /// Premise 11: inside `.peta/sync/`, premises 1 and 2 hold, and a conflict copy of a file
    /// there is made there, with a name of the decided form.
    fn premise_11(&self) -> Verdict {
        let inside = |p: &str| p.starts_with(SYNC_FOLDER);
        let read = self.premise_1(inside);
        if read != Verdict::Holds {
            return read;
        }
        let kept = self.versions_kept(|v| inside(v.path()));
        if kept != Verdict::Holds {
            return kept;
        }
        let copies: Vec<Copy> = self
            .copies()
            .into_iter()
            .filter(|c| inside(&c.original))
            .collect();
        if let Some(c) = copies.iter().find(|c| !inside(&c.name)) {
            return Verdict::Fails(format!(
                "the copy of {} was made outside {SYNC_FOLDER}: {}",
                c.original, c.name
            ));
        }
        self.copies_follow_the_forms(&copies)
    }
}

/// A conflict copy found in the settled folder.
struct Copy {
    original: String,
    name: String,
    role: String,
    /// When its version was written, against the version left on the original name.
    when: Option<std::cmp::Ordering>,
}

impl Copy {
    fn describe(&self) -> String {
        let when = match self.when {
            Some(std::cmp::Ordering::Less) => ", written earlier",
            Some(std::cmp::Ordering::Greater) => ", written later",
            Some(std::cmp::Ordering::Equal) => ", written at the same time",
            None => "",
        };
        format!("{} -> {} ({}{when})", self.original, self.name, self.role)
    }
}

fn last_part(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The temporary file of an atomic write of `path`: `.<name>.tmp` in the same folder.
fn temporary_of(path: &str) -> String {
    match path.rsplit_once('/') {
        Some((folder, name)) => format!("{folder}/.{name}.tmp"),
        None => format!(".{path}.tmp"),
    }
}

fn is_temporary(path: &str) -> bool {
    let name = last_part(path);
    name.starts_with('.') && name.ends_with(".tmp")
}

/// Whether Windows, macOS and Linux can all use the name: no `:`, and no part that ends with a
/// dot or a space.
fn is_portable(path: &str) -> bool {
    !path.contains(':')
        && path
            .split('/')
            .all(|p| !p.ends_with('.') && !p.ends_with(' '))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Device, Scenes};
    use crate::wire::{Entry, EntryKind, Event, Kind, Mode};
    use std::collections::BTreeMap;

    fn devices() -> Vec<Device> {
        ["a", "b", "c"]
            .map(|n| Device {
                name: n.into(),
                os: "linux".into(),
            })
            .to_vec()
    }

    fn event(
        device: &str,
        kind: Kind,
        detail: &str,
        path: &str,
        hash: Option<&str>,
        t: i64,
    ) -> Event {
        Event {
            seq: 0,
            run: "run-1".into(),
            scene: "S".into(),
            device: device.into(),
            mode: Mode::Atomic,
            lan_sync: true,
            t_local: t,
            t_conductor: t,
            clock_error: 0,
            kind,
            detail: detail.into(),
            path: Some(path.into()),
            to: None,
            size: None,
            hash: hash.map(str::to_string),
            mtime: None,
            hidden: None,
            before_hash: None,
            intact: None,
            error: None,
        }
    }

    // A write of `hash` to `path` by `device`, which saw `before` there
    fn write(device: &str, path: &str, hash: &str, before: &str, t: i64) -> Event {
        Event {
            before_hash: Some(before.into()),
            ..event(device, Kind::Command, "write", path, Some(hash), t)
        }
    }

    fn delete(device: &str, path: &str, before: &str, t: i64) -> Event {
        Event {
            before_hash: Some(before.into()),
            ..event(device, Kind::Command, "delete", path, None, t)
        }
    }

    // A read right after a notification, intact or not
    fn read(device: &str, path: &str, hash: &str, intact: bool, t: i64) -> Event {
        Event {
            intact: Some(intact),
            ..event(device, Kind::Read, "read", path, Some(hash), t)
        }
    }

    fn file(path: &str, hash: &str) -> Entry {
        Entry {
            path: path.into(),
            kind: EntryKind::File,
            size: Some(1),
            hash: Some(hash.into()),
            mtime: None,
            hidden: false,
            error: None,
        }
    }

    struct Case {
        scene: crate::scene::Scene,
        events: BTreeMap<String, Vec<Event>>,
        finals: BTreeMap<String, Vec<Entry>>,
        forms: Forms,
        clock_uncertain: bool,
    }

    impl Case {
        fn new(scene_toml: &str) -> Case {
            Case {
                scene: Scenes::parse(scene_toml).unwrap().all.remove(0),
                events: ["a", "b", "c"].map(|d| (d.to_string(), Vec::new())).into(),
                finals: ["a", "b", "c"].map(|d| (d.to_string(), Vec::new())).into(),
                forms: Forms::default(),
                clock_uncertain: false,
            }
        }

        fn on(mut self, device: &str, events: Vec<Event>) -> Case {
            self.events.get_mut(device).unwrap().extend(events);
            self
        }

        fn everywhere(mut self, entries: Vec<Entry>) -> Case {
            for d in ["a", "b", "c"] {
                self.finals.insert(d.into(), entries.clone());
            }
            self
        }

        fn finally(mut self, device: &str, entries: Vec<Entry>) -> Case {
            self.finals.insert(device.into(), entries);
            self
        }

        fn judge(&self) -> RunJudgment {
            let roles = self.scene.roles(&devices(), 0).unwrap();
            judge(&RunFacts {
                scene: &self.scene,
                roles: &roles,
                events: &self.events,
                finals: &self.finals,
                clock_uncertain: self.clock_uncertain,
                forms: &self.forms,
            })
        }
    }

    const WRITE_ONE: &str = "[[scene]]\nid = \"S\"\npremises = [1]\n[[scene.phase]]\naction = [{ role = \"A\", op = \"write\", path = \"f\" }]\n";
    const BOTH_WRITE: &str = "[[scene]]\nid = \"S\"\npremises = [2, 3]\n[[scene.phase]]\naction = [{ role = \"A\", op = \"write\", path = \"f\" }, { role = \"B\", op = \"write\", path = \"f\" }]\n";

    // 前提1: 端末Bと端末Cが読んだ中身が、どれも丸ごとで、書いた版なら、成り立つ。読めなかった読みは別に数える。
    #[test]
    fn premise_1_holds_when_every_read_is_an_intact_written_version() {
        let mut unreadable = read("c", "f", "h1", true, 3);
        unreadable.hash = None;
        unreadable.intact = None;
        unreadable.error = Some("sharing_violation".into());
        let j = Case::new(WRITE_ONE)
            .on("a", vec![write("a", "f", "h1", "absent", 1)])
            .on("b", vec![read("b", "f", "h1", true, 2)])
            .on("c", vec![unreadable])
            .judge();
        assert_eq!(j.verdicts[&1], Verdict::Holds);
        assert_eq!(j.unreadable, 1);
    }

    // 前提1: 書いた名前のファイルに、途中の中身が見えたら、外れる。
    #[test]
    fn premise_1_fails_when_a_written_file_is_seen_in_part() {
        let j = Case::new(WRITE_ONE)
            .on("a", vec![write("a", "f", "h1", "absent", 1)])
            .on("b", vec![read("b", "f", "partial", false, 2)])
            .judge();
        assert!(matches!(j.verdicts[&1], Verdict::Fails(_)));
    }

    // 前提1: 書いた版のどれでもない中身が見えたら、外れる。
    #[test]
    fn premise_1_fails_when_a_read_is_no_written_version() {
        let j = Case::new(WRITE_ONE)
            .on("a", vec![write("a", "f", "h1", "absent", 1)])
            .on("c", vec![read("c", "f", "h9", true, 2)])
            .judge();
        assert!(matches!(j.verdicts[&1], Verdict::Fails(_)));
    }

    // 前提2: 上書きを受けていない版が、3台のどれにも、本来の名前か競合コピーで残れば、成り立つ。
    #[test]
    fn premise_2_holds_when_every_version_not_overwritten_stays_everywhere() {
        let j = Case::new(BOTH_WRITE)
            .on("a", vec![write("a", "f", "h1", "absent", 1)])
            .on("b", vec![write("b", "f", "h2", "absent", 1)])
            .everywhere(vec![file("f", "h1"), file("f (b's conflicted copy)", "h2")])
            .judge();
        assert_eq!(j.verdicts[&2], Verdict::Holds);
    }

    // 前提2: 上書きを受けていない版が、1台からでも消えたら、外れる。
    #[test]
    fn premise_2_fails_when_a_version_is_lost_on_one_device() {
        let j = Case::new(BOTH_WRITE)
            .on("a", vec![write("a", "f", "h1", "absent", 1)])
            .on("b", vec![write("b", "f", "h2", "absent", 1)])
            .everywhere(vec![file("f", "h1"), file("f (copy)", "h2")])
            .finally("c", vec![file("f", "h1")])
            .judge();
        assert!(matches!(j.verdicts[&2], Verdict::Fails(_)));
    }

    // 前提2: 前の版を見たうえで上書きした版は、消えてよい。
    #[test]
    fn premise_2_lets_an_overwritten_version_go() {
        let j = Case::new(BOTH_WRITE)
            .on("a", vec![write("a", "f", "h1", "absent", 1)])
            .on("b", vec![write("b", "f", "h2", "h1", 5)])
            .everywhere(vec![file("f", "h2")])
            .judge();
        assert_eq!(j.verdicts[&2], Verdict::Holds);
    }

    // 前提3: 決めた形が無いうちは判定せず、競合コピーの名前と、どの端末の版かを記録する。
    #[test]
    fn premise_3_records_the_copies_until_its_form_is_decided() {
        let j = Case::new(BOTH_WRITE)
            .on("a", vec![write("a", "f", "h1", "absent", 1)])
            .on("b", vec![write("b", "f", "h2", "absent", 2)])
            .everywhere(vec![file("f", "h1"), file("f (copy)", "h2")])
            .judge();
        assert!(matches!(j.verdicts[&3], Verdict::NotJudged(_)));
        assert_eq!(
            j.copies,
            vec!["f -> f (copy) (B, written later)".to_string()]
        );
    }

    // 前提3: 決めた正規表現と決まりに合えば成り立ち、名前が正規表現に合わなければ外れる。
    #[test]
    fn premise_3_holds_or_fails_by_the_decided_form() {
        let case = |copy_name: &str, rule: &str| {
            let mut case = Case::new(BOTH_WRITE)
                .on("a", vec![write("a", "f", "h1", "absent", 1)])
                .on("b", vec![write("b", "f", "h2", "absent", 2)])
                .everywhere(vec![file("f", "h1"), file(copy_name, "h2")]);
            case.forms = Forms::parse(&format!(
                "conflict_copy = '^.+ \\(.+conflicted copy.*\\)$'\ncopy_rule = \"{rule}\"\n"
            ))
            .unwrap();
            case.judge()
        };
        assert_eq!(
            case("f (b's conflicted copy)", "later").verdicts[&3],
            Verdict::Holds
        );
        assert!(matches!(
            case("f (copy)", "later").verdicts[&3],
            Verdict::Fails(_)
        ));
        assert!(matches!(
            case("f (b's conflicted copy)", "earlier").verdicts[&3],
            Verdict::Fails(_)
        ));
    }

    // 決めた形の正規表現が誤っていれば、読み込めない。
    #[test]
    fn forms_with_a_broken_regex_are_refused() {
        assert!(Forms::parse("conflict_copy = '('\n").is_err());
    }

    const DELETE_WHILE_WRITE: &str = "[[scene]]\nid = \"S7\"\npremises = [5, 2]\n[[scene.phase]]\naction = [{ role = \"A\", op = \"write\", path = \"f\" }]\n[[scene.phase]]\naction = [{ role = \"A\", op = \"delete\", path = \"f\" }, { role = \"B\", op = \"write\", path = \"f\" }]\n";

    // 前提5: 形が決まっていなければ、前提2の式だけで判定し、見た形を記録する。
    #[test]
    fn premise_5_judges_the_versions_and_records_the_shape_until_its_form_is_decided() {
        let case = Case::new(DELETE_WHILE_WRITE)
            .on(
                "a",
                vec![
                    write("a", "f", "h0", "absent", 1),
                    delete("a", "f", "h0", 5),
                ],
            )
            .on("b", vec![write("b", "f", "h2", "h0", 5)]);
        let kept = case.everywhere(vec![file("f", "h2")]).judge();
        assert_eq!(kept.verdicts[&5], Verdict::Holds);
        assert_eq!(kept.shape.as_deref(), Some("f=B"));
        let case = Case::new(DELETE_WHILE_WRITE)
            .on(
                "a",
                vec![
                    write("a", "f", "h0", "absent", 1),
                    delete("a", "f", "h0", 5),
                ],
            )
            .on("b", vec![write("b", "f", "h2", "h0", 5)]);
        let lost = case.everywhere(vec![]).judge();
        assert!(matches!(lost.verdicts[&5], Verdict::Fails(_)));
        assert_eq!(lost.shape.as_deref(), Some("f=absent"));
    }

    // 前提5: 決めた形があれば、見た形がそのどれかでなければ外れる。
    #[test]
    fn premise_5_fails_when_the_shape_is_not_a_decided_one() {
        let mut case = Case::new(DELETE_WHILE_WRITE)
            .on(
                "a",
                vec![
                    write("a", "f", "h0", "absent", 1),
                    delete("a", "f", "h0", 5),
                ],
            )
            .on("b", vec![write("b", "f", "h2", "h0", 5)])
            .everywhere(vec![file("f", "h2")]);
        case.forms = Forms::parse("[shapes]\nS7 = [\"f=B; copy(f)=B\"]\n").unwrap();
        assert!(matches!(case.judge().verdicts[&5], Verdict::Fails(_)));
        case.forms = Forms::parse("[shapes]\nS7 = [\"f=B\"]\n").unwrap();
        assert_eq!(case.judge().verdicts[&5], Verdict::Holds);
    }

    // 前提7: 端末Bと端末Cで読んだmtimeを、端末Aが付けたmtimeと比べて分ける。
    #[test]
    fn premise_7_classifies_the_mtime_on_b_and_c() {
        let set = 978_307_200_123_456_789;
        let scene = "[[scene]]\nid = \"S12\"\npremises = [7]\n[[scene.phase]]\naction = [{ role = \"A\", op = \"write\", path = \"f\", mtime = 978307200123456789 }]\n";
        let mut on_b = file("f", "h1");
        on_b.mtime = Some(set);
        let mut on_c = file("f", "h1");
        on_c.mtime = Some(978_307_200_000_000_000);
        let j = Case::new(scene)
            .on("a", vec![write("a", "f", "h1", "absent", 1)])
            .finally("a", vec![file("f", "h1")])
            .finally("b", vec![on_b])
            .finally("c", vec![on_c])
            .judge();
        assert_eq!(
            j.mtime_classes,
            BTreeMap::from([
                ("b".to_string(), "1 same".to_string()),
                ("c".to_string(), "1' s (truncated or half-up)".to_string())
            ])
        );
        assert!(!j.verdicts.contains_key(&7));
    }

    const OVERWRITE: &str = "[[scene]]\nid = \"S17\"\npremises = [8]\n[[scene.phase]]\naction = [{ role = \"A\", op = \"write\", path = \"f\" }]\n[[scene.phase]]\naction = [{ role = \"A\", op = \"write\", path = \"f\" }]\n";

    // 前提8: 前の版を見てから、本来の名前のファイルが消えず、一時ファイルが現れなければ、成り立つ。
    #[test]
    fn premise_8_holds_when_the_file_never_goes_and_no_temporary_file_shows() {
        let j = Case::new(OVERWRITE)
            .on(
                "a",
                vec![
                    write("a", "f", "h1", "absent", 1),
                    write("a", "f", "h2", "h1", 10),
                ],
            )
            .on(
                "b",
                vec![
                    read("b", "f", "h1", true, 2),
                    read("b", "f", "h2", true, 11),
                ],
            )
            .judge();
        assert_eq!(j.verdicts[&8], Verdict::Holds);
    }

    // 前提8: 前の版を見たあとに、走査でファイルが消えていたら、外れる。
    #[test]
    fn premise_8_fails_when_a_scan_misses_the_file() {
        let j = Case::new(OVERWRITE)
            .on(
                "a",
                vec![
                    write("a", "f", "h1", "absent", 1),
                    write("a", "f", "h2", "h1", 10),
                ],
            )
            .on(
                "b",
                vec![
                    read("b", "f", "h1", true, 2),
                    event("b", Kind::Scan, "gone", "f", None, 11),
                    read("b", "f", "h2", true, 12),
                ],
            )
            .judge();
        assert!(matches!(j.verdicts[&8], Verdict::Fails(_)));
    }

    // 前提8: 一時ファイルが端末Cに現れたら、外れる。
    #[test]
    fn premise_8_fails_when_the_temporary_file_reaches_c() {
        let j = Case::new(OVERWRITE)
            .on(
                "a",
                vec![
                    write("a", "f", "h1", "absent", 1),
                    write("a", "f", "h2", "h1", 10),
                ],
            )
            .on(
                "c",
                vec![event("c", Kind::Notify, "create", ".f.tmp", None, 11)],
            )
            .judge();
        assert!(matches!(j.verdicts[&8], Verdict::Fails(_)));
    }

    // 前提9: 端末Bと端末Cの名前が、端末Aの名前とバイト列で同じなら成り立ち、正規化が変われば外れる。
    #[test]
    fn premise_9_compares_the_names_byte_for_byte() {
        let scene = "[[scene]]\nid = \"S18\"\npremises = [9]\n[[scene.phase]]\naction = [{ role = \"A\", op = \"write\", path = \"\u{304C}.txt\" }]\n";
        let case = || Case::new(scene).on("a", vec![write("a", "\u{304C}.txt", "h1", "absent", 1)]);
        let same = case().everywhere(vec![file("\u{304C}.txt", "h1")]).judge();
        assert_eq!(same.verdicts[&9], Verdict::Holds);
        let nfd = case()
            .everywhere(vec![file("\u{304C}.txt", "h1")])
            .finally("b", vec![file("\u{304B}\u{3099}.txt", "h1")])
            .judge();
        assert!(matches!(nfd.verdicts[&9], Verdict::Fails(_)));
    }

    // 記録だけの場面は判定せず、各端末の名前を記録する。
    #[test]
    fn a_record_only_scene_judges_nothing_and_records_the_names() {
        let scene = "[[scene]]\nid = \"S21\"\npremises = [9]\nrecord_only = true\n[[scene.phase]]\naction = [{ role = \"A\", op = \"write\", path = \"dot.\" }]\n";
        let j = Case::new(scene)
            .on("a", vec![write("a", "dot.", "h1", "absent", 1)])
            .finally("a", vec![file("dot.", "h1")])
            .finally("b", vec![file("dot", "h1")])
            .judge();
        assert!(j.verdicts.is_empty());
        assert_eq!(j.names["b"], vec!["dot".to_string()]);
    }

    const PAIR: &str = "[[scene]]\nid = \"S23\"\npremises = [10]\npair = [\"p.md\", \".peta/sync/p.json\"]\n[[scene.phase]]\naction = [{ role = \"A\", op = \"write\", path = \"p.md\" }, { role = \"A\", op = \"write\", path = \".peta/sync/p.json\" }]\n";

    // 前提10: 1台が書いた組は、落ち着いたとき、端末Aが最後に書いた組が3台にそろえば成り立ち、片方だけが届いていた長さと、届く順を記録する。
    #[test]
    fn premise_10_holds_when_the_last_pair_is_on_every_device() {
        let j = Case::new(PAIR)
            .on(
                "a",
                vec![
                    write("a", "p.md", "p1", "absent", 1),
                    write("a", ".peta/sync/p.json", "s1", "absent", 2),
                ],
            )
            .on(
                "b",
                vec![
                    read("b", ".peta/sync/p.json", "s1", true, 10),
                    read("b", "p.md", "p1", true, 13),
                ],
            )
            .on(
                "c",
                vec![
                    read("c", "p.md", "p1", true, 10),
                    read("c", ".peta/sync/p.json", "s1", true, 11),
                ],
            )
            .everywhere(vec![file("p.md", "p1"), file(".peta/sync/p.json", "s1")])
            .judge();
        assert_eq!(j.verdicts[&10], Verdict::Holds);
        assert_eq!(j.only_one_ms, vec![3, 1]);
        assert_eq!((j.swapped, j.in_order), (1, 1));
    }

    // 前提10: 落ち着いても、端末Aが最後に書いた組でない中身が残れば、外れる。
    #[test]
    fn premise_10_fails_when_an_older_pair_stays() {
        let j = Case::new(PAIR)
            .on(
                "a",
                vec![
                    write("a", "p.md", "p1", "absent", 1),
                    write("a", ".peta/sync/p.json", "s1", "absent", 2),
                ],
            )
            .everywhere(vec![file("p.md", "p1"), file(".peta/sync/p.json", "s1")])
            .finally("c", vec![file("p.md", "p1")])
            .judge();
        assert!(matches!(j.verdicts[&10], Verdict::Fails(_)));
    }

    // 前提10: 2台が書いた組では、本来の名前に残ったページのファイルと同期情報のファイルが、同じ端末の版だったかを記録する。
    #[test]
    fn premise_10_records_whether_the_pair_left_on_the_names_came_from_one_device() {
        let scene = "[[scene]]\nid = \"S26\"\npremises = [10, 2]\npair = [\"p.md\", \".peta/sync/p.json\"]\n[[scene.phase]]\naction = [{ role = \"A\", op = \"write\", path = \"p.md\" }, { role = \"A\", op = \"write\", path = \".peta/sync/p.json\" }, { role = \"B\", op = \"write\", path = \"p.md\" }, { role = \"B\", op = \"write\", path = \".peta/sync/p.json\" }]\n";
        let j = Case::new(scene)
            .on(
                "a",
                vec![
                    write("a", "p.md", "pa", "absent", 1),
                    write("a", ".peta/sync/p.json", "sa", "absent", 1),
                ],
            )
            .on(
                "b",
                vec![
                    write("b", "p.md", "pb", "absent", 1),
                    write("b", ".peta/sync/p.json", "sb", "absent", 1),
                ],
            )
            .everywhere(vec![
                file("p.md", "pa"),
                file("p (copy).md", "pb"),
                file(".peta/sync/p.json", "sb"),
                file(".peta/sync/p (copy).json", "sa"),
            ])
            .judge();
        assert_eq!(j.verdicts[&10], Verdict::Holds);
        assert_eq!(j.pair_from_one_device, Some(false));
    }

    // 前提4と6: 2つのファイルが届いた順と、届くまでの時間を記録し、時計が不確かなら時間を外す。
    #[test]
    fn premises_4_and_6_record_the_order_and_the_delivery_time() {
        let scene = "[[scene]]\nid = \"S6\"\npremises = [4, 6]\n[[scene.phase]]\naction = [{ role = \"A\", op = \"write\", path = \"p\" }, { role = \"A\", op = \"write\", path = \"q\" }]\n";
        let case = || {
            Case::new(scene)
                .on(
                    "a",
                    vec![
                        write("a", "p", "hp", "absent", 100),
                        write("a", "q", "hq", "absent", 101),
                    ],
                )
                .on(
                    "b",
                    vec![
                        read("b", "q", "hq", true, 2000),
                        read("b", "p", "hp", true, 2100),
                    ],
                )
                .on(
                    "c",
                    vec![
                        read("c", "p", "hp", true, 1500),
                        read("c", "q", "hq", true, 1600),
                    ],
                )
        };
        let j = case().judge();
        assert_eq!((j.swapped, j.in_order), (1, 1));
        assert_eq!(j.delivery_ms, vec![2000, 1899, 1400, 1499]);
        let mut uncertain = case();
        uncertain.clock_uncertain = true;
        let j = uncertain.judge();
        assert!(j.delivery_ms.is_empty());
        assert_eq!((j.swapped, j.in_order), (0, 0));
        assert!(j.verdicts.is_empty());
    }

    // 前提11: .peta/sync/の中の競合コピーが.peta/sync/の中にでき、版が残れば成り立ち、.peta/が隠れているかを記録する。
    #[test]
    fn premise_11_holds_when_the_copy_stays_in_the_sync_folder() {
        let scene = "[[scene]]\nid = \"S33\"\npremises = [11, 2]\n[[scene.phase]]\naction = [{ role = \"A\", op = \"write\", path = \".peta/sync/s.json\" }, { role = \"B\", op = \"write\", path = \".peta/sync/s.json\" }]\n";
        let dir = Entry {
            path: ".peta".into(),
            kind: EntryKind::Dir,
            size: None,
            hash: None,
            mtime: None,
            hidden: true,
            error: None,
        };
        let case = |copy: &str| {
            Case::new(scene)
                .on(
                    "a",
                    vec![write("a", ".peta/sync/s.json", "h1", "absent", 1)],
                )
                .on(
                    "b",
                    vec![write("b", ".peta/sync/s.json", "h2", "absent", 2)],
                )
                .everywhere(vec![
                    dir.clone(),
                    file(".peta/sync/s.json", "h1"),
                    file(copy, "h2"),
                ])
                .judge()
        };
        let inside = case(".peta/sync/s (copy).json");
        assert_eq!(inside.verdicts[&11], Verdict::Holds);
        assert_eq!(inside.hidden.get("a"), Some(&true));
        assert!(matches!(
            case("s (copy).json").verdicts[&11],
            Verdict::Fails(_)
        ));
    }
}
