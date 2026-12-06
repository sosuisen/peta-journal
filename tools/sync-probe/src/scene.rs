//! The scenes (ADR 114, decision 6), written as data in `scenes.toml`, and how one run of a
//! scene turns into the requests that the conductor sends to the agents.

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
