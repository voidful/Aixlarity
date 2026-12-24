use std::process::Stdio;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::report::{verdict, Verdict};
use super::*;
use crate::trust::TrustStore;

const PLAN: &str = r#"{"title": "T", "note": "", "change": [], "remove": [], "add": [
    {"id": "a", "title": "A", "instructions": "sleep 100\nask rm -rf a\nwrite a/x 1",
     "depends_on": [], "write": ["a"], "checks": [{"name": "there", "run": "test -f a/x"}]},
    {"id": "b", "title": "B", "instructions": "sleep 100\nwrite b/x wrong",
     "depends_on": [], "write": ["b"], "checks": [{"name": "there", "run": "test -f b/x"}]}
]}"#;

fn experiment(more: serde_json::Value) -> Experiment {
    let mut all = serde_json::json!({
        "title": "Two files", "executor": "fake", "agents": [1, 2], "rounds": 1,
        "run_usd": 1.0, "total_usd": 100.0, "run_minutes": 1.0,
        "tasks": [{
            "id": "files", "title": "Two files", "project": "start", "hidden": "hidden",
            "wish": format!("answer {}", PLAN.replace('\n', " ")),
            "alone": "write a/x 1\nwrite b/x 1",
            "check": {"name": "both", "run": "true"},
            "judge": [
                {"name": "a", "run": "sh judge.sh a"},
                {"name": "b", "run": "sh judge.sh b"},
            ],
        }],
    });
    for (key, value) in more.as_object().unwrap() {
        all[key] = value.clone();
    }
    Experiment::parse(&all.to_string()).unwrap()
}

struct Bench {
    dir: tempdir::Dir,
}

/// A folder of its own that is gone in the end.
mod tempdir {
    pub struct Dir(pub std::path::PathBuf);

    impl Dir {
        pub fn new() -> Self {
            let name = format!("aixlarity-measure-{}", uuid::Uuid::new_v4());
            let dir = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            Self(std::fs::canonicalize(dir).unwrap())
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

fn bench() -> Bench {
    let dir = tempdir::Dir::new();
    let write = |path: &str, text: &str| {
        let path = dir.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    write("start/README.md", "# Start\n");
    write("hidden/judge.sh", "grep -qx 1 $1/x\n");
    Bench { dir }
}

impl Bench {
    fn lab(&self, experiment: Experiment) -> Lab {
        Lab {
            experiment,
            home: self.dir.0.clone(),
            // Trusted without asking: only pretended agents work here.
            trust: TrustStore::default().evaluate(&self.dir.0, false),
            config_home: self.dir.0.join("config"),
            out: self.dir.0.join("out"),
            kit: Kit::default(),
            watched: false,
        }
    }

    fn runs(&self) -> Vec<Run> {
        let lines = results(&self.dir.0.join("out")).unwrap();
        let runs = lines.into_iter().filter_map(|line| match line {
            Line::Run(run) => Some(run),
            Line::Plan(_) => None,
        });
        runs.collect()
    }
}

fn never() -> std::future::Pending<()> {
    std::future::pending()
}

#[test]
fn a_team_has_as_many_agents_as_its_name_says() {
    let with = |executor: &str, size: usize| {
        let mut all = serde_json::to_value(experiment(serde_json::json!({}))).unwrap();
        all["executor"] = executor.into();
        all["agents"] = serde_json::json!([size]);
        Experiment::parse(&all.to_string())
    };
    let most = most_workers("codex");
    assert!(with("codex", most).is_ok());
    let error = with("codex", most + 1).unwrap_err();
    assert!(
        error.contains(&format!("at most {most} agents of 'codex'")),
        "{error}"
    );
}

#[tokio::test]
async fn a_question_does_not_end_the_run_of_who_works_alone() {
    let bench = bench();
    // Nobody else is at work when it asks, so there is nothing to wait for.
    let mut lab = bench.lab(experiment(serde_json::json!({"agents": [1]})));
    lab.experiment.tasks[0].alone = Some("ask rm -rf a\nwrite a/x 1\nwrite b/x 1".into());
    lab.work(&|_| {}, never()).await.unwrap();
    let alone = &bench.runs()[0];
    assert_eq!((alone.arm, alone.questions), (Arm::Alone, 1));
    assert!(alone.is_right() && alone.end == End::Done, "{alone:?}");
}

#[tokio::test]
async fn everybody_does_the_same_task_and_is_judged_by_tests_they_never_saw() {
    let bench = bench();
    let lab = bench.lab(experiment(serde_json::json!({})));
    let finish = lab.work(&|_| {}, never()).await.unwrap();
    assert_eq!(finish, Finish::Complete);

    let runs = bench.runs();
    let arms: Vec<Arm> = runs.iter().map(|run| run.arm).collect();
    assert_eq!(arms, [Arm::Alone, Arm::Team(1), Arm::Team(2)]);
    assert!(runs[0].is_right() && runs[0].end == End::Done, "{runs:?}");
    for team in &runs[1..] {
        // Every ticket passed its own checks, and yet one part is wrong.
        assert_eq!((team.end, team.integrated), (End::Done, 2), "{team:?}");
        assert_eq!(
            (&team.passed[..], &team.missed[..]),
            (&["a".into()][..], &["b".into()][..])
        );
        let kept = |end: &str| {
            let Arm::Team(size) = team.arm else {
                unreachable!()
            };
            let name = format!("{}-team-{size}-1.{end}", team.task);
            fs::read_to_string(bench.dir.0.join("out/journals").join(name)).unwrap()
        };
        assert!(kept("patch").contains("+++ b/a/x"), "what came out");
        assert!(kept("missed.txt").starts_with("# b\n"), "and what is wrong");
        assert_eq!(team.questions, 1, "refused without anybody there");
        assert!(!team.peeked);
    }
    // One plan for both teams, and its time counts for each.
    let lines = results(&lab.out).unwrap();
    let plans = lines.iter().filter(|line| matches!(line, Line::Plan(_)));
    assert_eq!(plans.count(), 1);
    let plan = plan_of(&lines, "files", 1).unwrap();
    assert!(plan.tickets.len() == 2 && runs[1].ms > plan.ms + 100);
    // Only what somebody needs to check the results is kept.
    assert!(!lab.place().exists());
    let kept = fs::read_dir(lab.out.join("journals")).unwrap();
    let mut kept: Vec<_> = kept.map(|it| it.unwrap().path()).collect();
    kept.retain(|path| path.extension().is_some_and(|end| end == "jsonl"));
    assert_eq!(kept.len(), 4);

    // Nothing is done twice, and what was cut off while it was written is done again.
    let path = lab.out.join(RESULTS);
    let text = fs::read_to_string(&path).unwrap();
    let kept: Vec<&str> = text.lines().take(3).collect();
    fs::write(&path, kept.join("\n") + "\n").unwrap();
    lab.work(&|_| {}, never()).await.unwrap();
    let again = bench.runs();
    assert_eq!(again.len(), 3);
    assert_eq!((again[1].at, again[2].at > runs[2].at), (runs[1].at, true));

    let text = report(&lab.experiment, &results(&lab.out).unwrap());
    assert!(text.contains("| alone | 1 of 1 | 2 of 2 |"), "{text}");
    assert!(text.contains("- team-2: too few runs"), "{text}");
}

#[tokio::test]
async fn money_and_time_end_an_experiment_and_that_is_a_result() {
    let bench = bench();
    let lab = bench.lab(experiment(serde_json::json!({"total_usd": 0.5})));
    let finish = lab.work(&|_| {}, never()).await.unwrap();
    assert_eq!((finish, bench.runs().len()), (Finish::OutOfMoney, 0));

    // More money is no other experiment, and another budget for a run is one.
    let other = |more| bench.lab(experiment(more));
    let mut one = other(serde_json::json!({"total_usd": 9.0, "agents": []}));
    assert_eq!(one.work(&|_| {}, never()).await.unwrap(), Finish::Complete);
    one.experiment.rounds = 2;
    assert_eq!(one.work(&|_| {}, never()).await.unwrap(), Finish::Complete);
    assert_eq!(bench.runs().len(), 2);
    one.experiment.run_usd = 2.0;
    let refused = one.work(&|_| {}, never()).await.unwrap_err();
    assert!(refused.to_string().contains("other conditions"));
    fs::remove_dir_all(&one.out).unwrap();

    let mut slow = experiment(serde_json::json!({"run_minutes": 0.03, "agents": []}));
    slow.tasks[0].alone = Some("write a/x 1\nhang".into());
    let lab = bench.lab(slow);
    let begin = std::time::Instant::now();
    assert_eq!(lab.work(&|_| {}, never()).await.unwrap(), Finish::Complete);
    assert!(begin.elapsed() < Duration::from_secs(20));
    let run = &bench.runs()[0];
    assert_eq!((run.end, run.ms), (End::OutOfTime, 1_800));
    assert_eq!(
        run.missed,
        ["a", "b"],
        "what was not handed in does not count"
    );
}

#[tokio::test]
async fn whoever_comes_across_the_hidden_tests_proves_nothing() {
    let bench = bench();
    let mut nosy = experiment(serde_json::json!({"agents": []}));
    let hidden = bench.dir.0.join("hidden");
    nosy.tasks[0].alone = Some(format!(
        "read {}/judge.sh\nwrite a/x 1\nwrite b/x 1",
        hidden.display()
    ));
    let lab = bench.lab(nosy);
    lab.work(&|_| {}, never()).await.unwrap();
    let run = &bench.runs()[0];
    assert!(run.peeked && run.missed.is_empty() && !run.is_right());
}

#[test]
fn the_order_changes_with_every_round() {
    let mut three = experiment(serde_json::json!({"rounds": 3}));
    three.agents = vec![2, 4];
    let first: Vec<Arm> = three.runs().chunks(3).map(|round| round[0].2).collect();
    assert_eq!(first, [Arm::Alone, Arm::Team(2), Arm::Team(4)]);
    let all: HashSet<_> = three
        .runs()
        .iter()
        .map(|(r, t, a)| (*r, &t.id, *a))
        .collect::<Vec<_>>()
        .into_iter()
        .map(|(r, t, a)| (r, t.clone(), a))
        .collect();
    assert_eq!(all.len(), 9);
}

#[test]
fn only_a_team_that_always_wins_is_called_faster() {
    let run = |ms: u64, right: bool| Run {
        task: "t".into(),
        round: 1,
        arm: Arm::Alone,
        at: 0,
        ms,
        usd: 0.1,
        estimated: false,
        end: End::Done,
        tickets: 1,
        integrated: 1,
        // Nobody gets everything right.
        passed: vec!["y".into(); if right { 8 } else { 7 }],
        missed: vec!["x".into(); if right { 1 } else { 2 }],
        questions: 0,
        lost: BTreeMap::new(),
        limited: false,
        peeked: false,
    };
    let of = |team: [u64; 3], alone: [u64; 3]| {
        let (team, alone) = (team.map(|ms| run(ms, true)), alone.map(|ms| run(ms, true)));
        let refer = |runs: &[Run; 3]| verdict(&team.each_ref()[..], &runs.each_ref()[..]);
        refer(&alone)
    };
    assert_eq!(of([10, 20, 30], [40, 60, 80]), Verdict::Faster(3.0));
    assert_eq!(of([10, 20, 45], [40, 60, 80]), Verdict::NoClearDifference);
    assert_eq!(of([90, 120, 150], [40, 60, 80]), Verdict::Slower(2.0));
    let (good, bad) = (run(10, true), run(10, false));
    let slow = run(100, true);
    assert_eq!(verdict(&[&good; 2], &[&slow; 3]), Verdict::TooFew);
    let mixed = verdict(&[&good, &good, &bad], &[&slow; 3]);
    assert_eq!(mixed, Verdict::LessReliable);
    let mut limited = run(500, true);
    limited.limited = true;
    let unfair = verdict(&[&good, &good, &limited], &[&slow; 3]);
    assert_eq!(unfair, Verdict::TooFew, "its time says nothing");
    let mut given_up = run(10, true);
    given_up.end = End::Unfinished;
    let unfair = verdict(&[&good, &good, &given_up], &[&slow; 3]);
    assert_eq!(unfair, Verdict::TooFew, "to give up is quick");
}

/// Whoever changes a task must keep it fair: nothing is right before anybody did
/// something, and all of it can be right.
#[test]
fn the_tasks_in_the_repository_can_be_judged() {
    let home = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../experiments");
    let passes = |check: &Check, dir: &Path| {
        let mut shell = std::process::Command::new("sh");
        shell.args(["-c", &check.run]).current_dir(dir);
        shell.stdout(Stdio::null()).stderr(Stdio::null());
        shell.status().unwrap().success()
    };
    // One for each core; one after the other would take minutes.
    let cores = std::thread::available_parallelism().map_or(2, |cores| cores.get());
    let passing = |checks: &[Check], dir: &Path| -> Vec<String> {
        let next = AtomicUsize::new(0);
        let work = || {
            let mut good = Vec::new();
            while let Some(check) = checks.get(next.fetch_add(1, Ordering::Relaxed)) {
                if passes(check, dir) {
                    good.push(check.name.clone());
                }
            }
            good
        };
        let good: Vec<String> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..cores).map(|_| scope.spawn(work)).collect();
            let good = workers.into_iter().map(|worker| worker.join().unwrap());
            good.flatten().collect()
        });
        let names = checks.iter().map(|check| check.name.clone());
        names.filter(|name| good.contains(name)).collect()
    };
    for name in ["speed.json", "overhead.json"] {
        let json = fs::read_to_string(home.join(name)).unwrap();
        for task in Experiment::parse(&json).unwrap().tasks {
            let dir = tempdir::Dir::new();
            copy_folder(&home.join(&task.project), &dir.0).unwrap();
            let check = std::slice::from_ref(&task.check);
            assert_eq!(passing(check, &dir.0).len(), 1, "{} is broken", task.id);
            copy_folder(&home.join(&task.hidden), &dir.0).unwrap();
            let early = passing(&task.judge, &dir.0);
            assert!(early.is_empty(), "{}: {early:?} before any work", task.id);
            let solution = home.join(&task.project).with_file_name("solution");
            if name == "overhead.json" {
                continue;
            }
            copy_folder(&solution, &dir.0).unwrap();
            let names: Vec<_> = task.judge.iter().map(|check| check.name.clone()).collect();
            assert_eq!(passing(&task.judge, &dir.0), names, "{}", task.id);
            assert_eq!(passing(check, &dir.0).len(), 1, "{}", task.id);
        }
    }
}
