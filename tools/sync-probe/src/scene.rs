//! The scenes (ADR 114, decision 6), written as data in `scenes.toml`, and how one run of a
//! scene turns into the requests that the conductor sends to the agents.

use crate::wire::{Content, Mode, Request};
use serde::{Deserialize, Serialize};

/// The largest file that a scene or an agent writes (decision 3, decision 10).
pub const MAX_FILE_SIZE: usize = 8 * 1024 * 1024;
/// The size of a write that names none.
pub const DEFAULT_SIZE: usize = 1000;

const BUILT_IN: &str = include_str!("../scenes.toml");

/// A device of the probe, as the conductor knows it: its name and the OS its agent reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    pub os: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord)]
pub enum Role {
    A,
    B,
    C,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    #[default]
    Any,
    Linux,
    Windows,
    Macos,
}

/// How the conductor decides that a phase has settled (decision 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Settle {
    /// The three snapshots agree, and then stay the same for the quiet time.
    #[default]
    Match,
    /// The snapshots stay the same for the quiet time. For the scenes whose names cannot agree
    /// across the OSes (S18 to S21).
    Stable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Write,
    SetMtime,
    SetHidden,
    Delete,
    Rename,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub role: Role,
    pub op: Op,
    pub path: String,
    pub to: Option<String>,
    #[serde(default = "default_size")]
    pub size: usize,
    #[serde(default)]
    pub delay_ms: i64,
    pub after_delivery_ms: Option<i64>,
    pub mtime: Option<i64>,
    pub mode: Option<Mode>,
}

fn default_size() -> usize {
    DEFAULT_SIZE
}

/// A step that the developer does by hand in the middle of a phase (S22). `{C}` in a message
/// stands for the name of device C, `{lead}` for `lead_ms` in seconds.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manual {
    pub before: String,
    /// How long after the start of the phase the actions run: the developer acts meanwhile.
    pub lead_ms: i64,
    /// How long after the last action the conductor asks for `after`.
    pub wait_after_ms: i64,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phase {
    pub manual: Option<Manual>,
    #[serde(rename = "action")]
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub id: String,
    #[serde(default)]
    pub title: String,
    pub premises: Vec<u8>,
    #[serde(default)]
    pub record_only: bool,
    #[serde(default = "default_modes")]
    pub modes: Vec<Mode>,
    #[serde(default = "default_lan_sync")]
    pub lan_sync: Vec<bool>,
    #[serde(default = "default_reps")]
    pub reps: u32,
    #[serde(default)]
    pub a: Platform,
    #[serde(default)]
    pub settle: Settle,
    #[serde(default = "default_judge_on")]
    pub judge_on: Vec<Role>,
    pub pair: Option<[String; 2]>,
    #[serde(rename = "phase")]
    pub phases: Vec<Phase>,
}

fn default_modes() -> Vec<Mode> {
    vec![Mode::Atomic]
}

fn default_lan_sync() -> Vec<bool> {
    vec![true]
}

fn default_reps() -> u32 {
    3
}

fn default_judge_on() -> Vec<Role> {
    vec![Role::B, Role::C]
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenes {
    #[serde(rename = "scene")]
    pub all: Vec<Scene>,
}

impl Scenes {
    pub fn parse(text: &str) -> Result<Scenes, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    /// The scenes of `scenes.toml`, built into the program.
    pub fn built_in() -> Scenes {
        Scenes::parse(BUILT_IN).expect("scenes.toml is valid")
    }

    pub fn find(&self, id: &str) -> Option<&Scene> {
        self.all.iter().find(|s| s.id == id)
    }
}

/// Which device plays which role in one run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roles {
    names: [String; 3],
}

impl Roles {
    pub fn device(&self, role: Role) -> &str {
        &self.names[role as usize]
    }

    pub fn role_of(&self, device: &str) -> Option<Role> {
        [Role::A, Role::B, Role::C]
            .into_iter()
            .find(|r| self.device(*r) == device)
    }
}

/// One action of a run, ready to be sent once the conductor knows when the phase starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    pub device: String,
    pub role: Role,
    /// From the start of the phase.
    pub delay_ms: i64,
    pub op: Op,
    pub path: String,
    pub to: Option<String>,
    pub content: Content,
    pub mode: Mode,
    pub mtime: Option<i64>,
}

impl Planned {
    /// The request for the agent, to be carried out at `at` on the clock of the agent.
    pub fn request(&self, at: i64) -> Request {
        let path = self.path.clone();
        match self.op {
            Op::Write => Request::Write {
                path,
                content: self.content.clone(),
                at,
                mode: self.mode,
                mtime: self.mtime,
            },
            Op::SetMtime => Request::SetMtime {
                path,
                mtime: self.mtime.unwrap_or_default(),
                at,
            },
            Op::SetHidden => Request::SetHidden { path, at },
            Op::Delete => Request::Delete { path, at },
            Op::Rename => Request::Rename {
                from: path,
                to: self.to.clone().unwrap_or_default(),
                at,
            },
        }
    }
}

impl Scene {
    /// The modes and LAN sync settings of the runs, in the order they run.
    pub fn variants(&self) -> Vec<(Mode, bool)> {
        self.modes
            .iter()
            .flat_map(|m| self.lan_sync.iter().map(move |l| (*m, *l)))
            .collect()
    }

    /// The bytes that a run writes on the three devices together.
    pub fn bytes(&self) -> u64 {
        self.phases
            .iter()
            .flat_map(|p| &p.actions)
            .filter(|a| a.op == Op::Write)
            .map(|a| a.size as u64)
            .sum()
    }

    /// The roles of the devices in the run `rep` (0, 1, 2): device A takes each device in turn,
    /// or is the device of the OS the scene names, with B and C taking turns.
    pub fn roles(&self, devices: &[Device], rep: u32) -> Result<Roles, String> {
        if devices.len() != 3 {
            return Err(format!("{}: three devices are needed", self.id));
        }
        let rep = rep as usize;
        let names = match self.a {
            Platform::Any => [0, 1, 2].map(|i| devices[(rep + i) % 3].name.clone()),
            platform => {
                let os = match platform {
                    Platform::Linux => "linux",
                    Platform::Windows => "windows",
                    _ => "macos",
                };
                let a = devices
                    .iter()
                    .position(|d| d.os == os)
                    .ok_or_else(|| format!("{}: no device runs {os}", self.id))?;
                let others: Vec<&Device> = devices
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != a)
                    .map(|(_, d)| d)
                    .collect();
                let (b, c) = if rep.is_multiple_of(2) {
                    (others[0], others[1])
                } else {
                    (others[1], others[0])
                };
                [devices[a].name.clone(), b.name.clone(), c.name.clone()]
            }
        };
        Ok(Roles { names })
    }

    /// The actions of the phase `phase` of a run, with the paths under the run folder and a
    /// content of its own for each write. `delivery_ms` is the measured delivery time (S4).
    pub fn plan(
        &self,
        phase: usize,
        run: &str,
        roles: &Roles,
        mode: Mode,
        delivery_ms: i64,
    ) -> Vec<Planned> {
        self.phases[phase]
            .actions
            .iter()
            .enumerate()
            .map(|(i, a)| Planned {
                device: roles.device(a.role).to_string(),
                role: a.role,
                delay_ms: a.after_delivery_ms.map_or(a.delay_ms, |d| delivery_ms + d),
                op: a.op,
                path: format!("{run}/{}", a.path),
                to: a.to.as_ref().map(|to| format!("{run}/{to}")),
                content: Content {
                    label: format!("{run}:{}:{phase}:{i}", self.id),
                    size: a.size,
                },
                mode: a.mode.unwrap_or(mode),
                mtime: a.mtime,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{Mode, Request};

    fn devices() -> Vec<Device> {
        vec![
            Device {
                name: "spica".into(),
                os: "linux".into(),
            },
            Device {
                name: "polaris".into(),
                os: "windows".into(),
            },
            Device {
                name: "achernar".into(),
                os: "macos".into(),
            },
        ]
    }

    fn scene(toml: &str) -> Scene {
        Scenes::parse(toml).unwrap().all.remove(0)
    }

    // 組み込みの場面は、S1からS34の34で、ADRの表のとおりの前提を確かめる。
    #[test]
    fn the_built_in_scenes_are_s1_to_s34_with_the_premises_of_the_adr() {
        let scenes = Scenes::built_in();
        let ids: Vec<&str> = scenes.all.iter().map(|s| s.id.as_str()).collect();
        let expected: Vec<String> = (1..=34).map(|n| format!("S{n}")).collect();
        assert_eq!(ids, expected);
        let premises = |id: &str| {
            let mut p = scenes.find(id).unwrap().premises.clone();
            p.sort();
            p
        };
        assert_eq!(premises("S1"), vec![1]);
        assert_eq!(premises("S2"), vec![2, 3]);
        assert_eq!(premises("S7"), vec![2, 5]);
        assert_eq!(premises("S11"), vec![6]);
        assert_eq!(premises("S17"), vec![8]);
        assert_eq!(premises("S20"), vec![2, 9]);
        assert_eq!(premises("S22"), vec![2, 3, 5]);
        assert_eq!(premises("S30"), vec![2, 5, 10, 11]);
        assert_eq!(premises("S33"), vec![2, 3, 11]);
        assert!(scenes.find("S21").unwrap().record_only);
        assert!(scenes.find("S34").unwrap().record_only);
    }

    // 組み込みの場面の回は、書き方とLAN同期の組み合わせと3回ずつで、合わせて120である（決定10）。
    #[test]
    fn the_built_in_scenes_make_120_runs() {
        let scenes = Scenes::built_in();
        let runs: usize = scenes
            .all
            .iter()
            .map(|s| s.variants().len() * s.reps as usize)
            .sum();
        assert_eq!(runs, 120);
        let s5 = scenes.find("S5").unwrap();
        assert_eq!(
            s5.variants(),
            vec![(Mode::Direct, true), (Mode::Atomic, true)]
        );
        let s6 = scenes.find("S6").unwrap();
        assert_eq!(
            s6.variants(),
            vec![(Mode::Atomic, true), (Mode::Atomic, false)]
        );
    }

    // 組み込みの場面のどのファイルも8MiB以下で、S1は8MiBのファイルを書く。
    #[test]
    fn no_built_in_scene_writes_a_file_over_8_mib() {
        let scenes = Scenes::built_in();
        for s in &scenes.all {
            for a in s.phases.iter().flat_map(|p| &p.actions) {
                assert!(a.size <= MAX_FILE_SIZE, "{}", s.id);
            }
        }
        assert_eq!(scenes.find("S1").unwrap().bytes(), MAX_FILE_SIZE as u64);
    }

    // 端末Aは、回ごとに3台を順に回る。
    #[test]
    fn device_a_takes_each_device_in_turn() {
        let s = scene(
            "[[scene]]\nid = \"X\"\npremises = [1]\n[[scene.phase]]\naction = [{ role = \"A\", op = \"write\", path = \"f.txt\" }]\n",
        );
        let names = |rep| {
            let roles = s.roles(&devices(), rep).unwrap();
            [Role::A, Role::B, Role::C].map(|r| roles.device(r).to_string())
        };
        assert_eq!(names(0), ["spica", "polaris", "achernar"]);
        assert_eq!(names(1), ["polaris", "achernar", "spica"]);
        assert_eq!(names(2), ["achernar", "spica", "polaris"]);
    }

    // OSを決めた場面では、端末Aはそのモードの端末で、BとCが回ごとに入れ替わる。
    #[test]
    fn a_scene_for_linux_makes_the_linux_device_a() {
        let s = scene(
            "[[scene]]\nid = \"X\"\npremises = [9]\na = \"linux\"\n[[scene.phase]]\naction = [{ role = \"A\", op = \"write\", path = \"f.txt\" }]\n",
        );
        let roles = s.roles(&devices(), 1).unwrap();
        assert_eq!(roles.device(Role::A), "spica");
        assert_eq!(roles.device(Role::B), "achernar");
        assert_eq!(roles.role_of("polaris"), Some(Role::C));
        let without_linux = &devices()[1..];
        assert!(s.roles(without_linux, 0).is_err());
    }

    // 場面の命令は、回のフォルダーの下のパスと、回ごとに一意な中身と、ずらした時刻を持つ。
    #[test]
    fn a_phase_turns_into_timed_requests_under_the_run() {
        let s = scene(
            "[[scene]]\nid = \"X\"\npremises = [2]\n[[scene.phase]]\naction = [\n  { role = \"A\", op = \"write\", path = \"f.txt\", size = 500 },\n  { role = \"B\", op = \"write\", path = \"f.txt\", delay_ms = 100 },\n  { role = \"A\", op = \"rename\", path = \"f.txt\", to = \"g.txt\", delay_ms = 200 },\n]\n",
        );
        let roles = s.roles(&devices(), 0).unwrap();
        let planned = s.plan(0, "run-1", &roles, Mode::Atomic, 5000);
        assert_eq!(planned.len(), 3);
        assert_eq!(planned[0].device, "spica");
        assert_eq!(planned[1].device, "polaris");
        assert_eq!(planned[1].delay_ms, 100);
        match &planned[0].request(10_000) {
            Request::Write {
                path,
                content,
                at,
                mode,
                mtime,
            } => {
                assert_eq!(path, "run-1/f.txt");
                assert_eq!(content.size, 500);
                assert_eq!(*at, 10_000);
                assert_eq!(*mode, Mode::Atomic);
                assert_eq!(*mtime, None);
            }
            other => panic!("{other:?}"),
        }
        let label = |p: &Planned| match p.request(0) {
            Request::Write { content, .. } => content.label,
            other => panic!("{other:?}"),
        };
        assert_ne!(label(&planned[0]), label(&planned[1]));
        assert_eq!(
            planned[2].request(7),
            Request::Rename {
                from: "run-1/f.txt".into(),
                to: "run-1/g.txt".into(),
                at: 7
            }
        );
    }

    // 届く時間からずらす命令は、測った届く時間を足した時刻になる（S4）。
    #[test]
    fn an_action_after_the_delivery_waits_for_the_measured_delivery_time() {
        let s = scene(
            "[[scene]]\nid = \"X\"\npremises = [2]\n[[scene.phase]]\naction = [{ role = \"B\", op = \"write\", path = \"f.txt\", after_delivery_ms = -1000 }]\n",
        );
        let roles = s.roles(&devices(), 0).unwrap();
        assert_eq!(
            s.plan(0, "run-1", &roles, Mode::Atomic, 6000)[0].delay_ms,
            5000
        );
    }

    // 回の書く量は、場面のすべての書き込みの大きさの和である。
    #[test]
    fn the_bytes_of_a_run_are_the_sizes_of_its_writes() {
        let s = scene(
            "[[scene]]\nid = \"X\"\npremises = [2]\n[[scene.phase]]\naction = [{ role = \"A\", op = \"write\", path = \"f\", size = 300 }, { role = \"A\", op = \"delete\", path = \"f\" }]\n[[scene.phase]]\naction = [{ role = \"B\", op = \"write\", path = \"g\" }]\n",
        );
        assert_eq!(s.bytes(), 300 + DEFAULT_SIZE as u64);
    }
}
