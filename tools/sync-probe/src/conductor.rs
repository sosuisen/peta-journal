//! The conductor (`sync-probe run`, on spica): runs the scenes on the three agents, waits until
//! each run settles, judges it and writes the results (ADR 114, decisions 4, 5, 7 and 10). It
//! keeps the limits of decision 10 itself: the plan file counts the time and the bytes of each
//! day, and it rests and stops on its own.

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
                received: 2020,
            },
            ClockSample {
                sent: 3000,
                agent: 8040,
                received: 3060,
            },
        ];
        assert_eq!(offset_of(&samples), Some((5000, 10)));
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
        plan.runs[0].status = Status::Running;
        plan.runs[0].run = Some("run-x".into());
        plan.resume();
        assert_eq!(plan.runs[0].status, Status::Interrupted);
        assert_eq!(plan.runs.len(), 4);
        let again = plan.runs.last().unwrap();
        assert_eq!(
            (again.status, again.rep, again.run.clone()),
            (Status::Pending, 0, None)
        );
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
        let plan = plan_of(runs);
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
