use super::*;
use crate::goals::board::tests::{board, finish, integrate, start};
use crate::goals::view::waits::trace;

#[test]
fn two_routes_to_one_source_are_not_two_sources() {
    let mut b = board(&[
        ("base", &[], "a"),
        ("left", &["base"], "b"),
        ("right", &["base"], "c"),
        ("end", &["left", "right"], "d"),
        ("overlap", &[], "a"),
        ("other", &[], "z"),
        ("release", &["end", "other"], "e"),
        ("notify", &["release", "base"], "f"),
    ]);
    let step = start(&mut b, "base");
    let report_all = report(&b, true, 0, None).unwrap();
    assert_eq!(
        report_all.counts,
        WaitCounts {
            waiting: 6,
            shared: 2,
            overlaps: 1,
            unresolved: 0
        }
    );
    assert_eq!(report_all.source_count, 2);
    let base = &report_all.sources[0];
    assert_eq!(
        base.source,
        WaitSource {
            ticket: "base".into(),
            waiting: 6,
            direct: 4,
            shared: 2
        }
    );
    assert_eq!(base.state, "working");
    assert!(report_all.sources.iter().all(|s| s.affected.is_none()));
    let detail = report(&b, true, 0, Some("base")).unwrap();
    assert_eq!(detail.source_count, 2);
    assert_eq!(detail.sources.len(), 1);
    assert_eq!(detail.counts, report_all.counts);
    let rows = detail.sources[0].affected.as_ref().unwrap();
    assert_eq!(rows.len(), 6);
    let waiter = |id| rows.iter().find(|r| r.ticket == id).unwrap();
    assert!(!waiter("end").shared);
    assert_eq!(waiter("end").via, "left");
    assert_eq!(waiter("overlap").reason, Reason::Overlap);
    assert!(waiter("release").shared && waiter("notify").shared);
    assert_eq!(waiter("notify").via, "base");
    assert!(report(&b, true, 0, Some("left")).is_none());
    finish(&mut b, &step).unwrap();
    assert!(report(&b, false, 0, Some("base")).is_none());
    let after = report(&b, false, 0, None).unwrap();
    assert_eq!(
        (
            after.counts.waiting,
            after.counts.shared,
            after.source_count
        ),
        (3, 3, 3)
    );
}

#[test]
fn one_finished_source_may_leave_every_waiter_in_place() {
    let mut b = board(&[
        ("a", &[], "a"),
        ("b", &[], "b"),
        ("join", &["a", "b"], "c"),
        ("release", &["join"], "d"),
    ]);
    let counts = |b: &Board| {
        let r = report(b, true, 0, None).unwrap();
        (r.counts.waiting, r.counts.shared, r.source_count)
    };
    assert_eq!(counts(&b), (2, 2, 2));
    integrate(&mut b, "a").unwrap();
    assert_eq!(counts(&b), (2, 0, 1));
    integrate(&mut b, "b").unwrap();
    assert_eq!(counts(&b), (1, 0, 1));
    integrate(&mut b, "join").unwrap();
    assert_eq!(counts(&b), (0, 0, 0));
}

// A single-ticket trace is a useful independent check. Compare totals and
// paths on many shapes, including diamonds, independent holds and shared files.
#[test]
fn totals_agree_with_every_individual_trace() {
    let ids: Vec<_> = (0..25).map(|i| format!("t{i}")).collect();
    for seed in 0..32 {
        let deps: Vec<Vec<_>> = (0..ids.len())
            .map(|i| {
                (0..i)
                    .filter(|j| (i * (seed + 1) + j * (seed + 5)) % 13 < 1 + seed % 4)
                    .map(|j| ids[j].as_str())
                    .collect()
            })
            .collect();
        let rows: Vec<_> = ids
            .iter()
            .enumerate()
            .map(|(i, id)| {
                (
                    id.as_str(),
                    deps[i].as_slice(),
                    ids[i % (3 + seed)].as_str(),
                )
            })
            .collect();
        let mut b = board(&rows);
        for i in (seed % 9..ids.len()).step_by(9) {
            b.tickets[i].held = true;
        }
        let decisions = scheduler::explain(&b, 15, 0);
        let totals = summary(&b, &decisions);
        let traces: Vec<_> = (0..ids.len())
            .filter_map(|i| trace(&b, &decisions, i))
            .collect();
        let count = |test: &dyn Fn(&super::super::WaitTrace) -> bool| {
            traces.iter().filter(|t| test(t)).count()
        };
        assert_eq!(totals.counts.waiting, traces.len());
        assert_eq!(totals.counts.shared, count(&|t| t.roots.len() > 1));
        assert_eq!(totals.counts.unresolved, count(&|t| t.incomplete));
        for id in &ids {
            let mut expected = WaitSource {
                ticket: id.clone(),
                waiting: 0,
                direct: 0,
                shared: 0,
            };
            for t in &traces {
                if let Some(&i) = t.roots.iter().find(|&&i| &t.steps[i].ticket == id) {
                    expected.waiting += 1;
                    expected.direct += usize::from(t.steps[i].parent == Some(0));
                    expected.shared += usize::from(t.roots.len() > 1);
                }
            }
            let actual = totals.sources.iter().find(|s| s.ticket == *id);
            assert_eq!(actual, (expected.waiting > 0).then_some(&expected));
        }
    }
}

#[test]
fn cycles_and_stale_links_do_not_hide_known_sources() {
    let b = board(&[
        ("free", &[], "a"),
        ("other", &[], "b"),
        ("end", &["free", "other"], "c"),
        ("release", &["end"], "d"),
    ]);
    for other in [Some(2), Some(1), Some(9999), None] {
        let mut decisions = scheduler::explain(&b, 3, 0);
        decisions[1] = Some(Dispatch {
            reason: Reason::Overlap,
            other,
            executor: None,
            until: None,
        });
        let total = summary(&b, &decisions);
        assert_eq!((total.counts.waiting, total.counts.unresolved), (3, 3));
        assert_eq!(total.sources.len(), 1);
        assert_eq!(total.sources[0].ticket, "free");
        assert_eq!(
            total.sources[0].waiting,
            if other == Some(2) { 3 } else { 2 }
        );
    }
}

#[test]
fn rank_actionable_sources_then_limits_then_the_largest_groups() {
    let mut b = board(&[
        ("small", &[], "a"),
        ("large", &[], "b"),
        ("cap", &[], "c"),
        ("hold", &[], "d"),
        ("one", &["small", "large", "cap", "hold"], "e"),
        ("two", &["large"], "f"),
    ]);
    b.tickets[3].held = true;
    let mut decisions = scheduler::explain(&b, 12, 0);
    decisions[2].as_mut().unwrap().reason = Reason::Quota;
    let summary = summary(&b, &decisions);
    let order: Vec<_> = summary.sources.iter().map(|s| s.ticket.as_str()).collect();
    assert_eq!(order, ["hold", "cap", "large", "small"]);
    assert_eq!(summary.counts.shared, 1);
    assert!(summary.sources.iter().all(|s| s.shared == 1));
}

#[test]
#[ignore = "large goal timing check"]
fn broad_goal() {
    let ids: Vec<_> = (0..5000).map(|i| format!("t{i}")).collect();
    for (sources, width) in [(1, 1), (2500, 1), (1000, 50)] {
        let deps: Vec<Vec<_>> = (0..ids.len())
            .map(|i| {
                if i < sources {
                    vec![]
                } else if i == sources {
                    ids[..sources].iter().map(String::as_str).collect()
                } else {
                    ids[sources.max(i - width)..i]
                        .iter()
                        .map(String::as_str)
                        .collect()
                }
            })
            .collect();
        let rows: Vec<_> = ids
            .iter()
            .enumerate()
            .map(|(i, id)| (id.as_str(), deps[i].as_slice(), id.as_str()))
            .collect();
        let b = board(&rows);
        let decisions = scheduler::explain(&b, 8, 0);
        let at = std::time::Instant::now();
        let totals = summary(&b, &decisions);
        eprintln!(
            "{sources} roots x {width} edges, {:?}, {} bytes",
            at.elapsed(),
            serde_json::to_vec(&totals).unwrap().len()
        );
        assert_eq!(totals.sources.len(), sources);
        assert_eq!(totals.counts.waiting, 5000 - sources);
        assert_eq!(
            totals.counts.shared,
            if sources > 1 { 5000 - sources } else { 0 }
        );
        assert!(totals.sources.iter().all(|s| s.waiting == 5000 - sources));
    }
}
