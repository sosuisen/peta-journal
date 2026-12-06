//! The judgment of one run, premise by premise (ADR 114, decision 6, "前提ごとの判定"), and
//! what the run records without judging (premises 3 and 5 before their forms are decided, 4, 6,
//! 10 and 11).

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
                ("c".to_string(), "1' s (truncated)".to_string())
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
