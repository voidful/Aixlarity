//! What the runs of an experiment say, and what they do not.
//!
//! With three runs each, an average says little: the same setting differs from one
//! run to the next more than many settings from each other. So this shows the middle
//! run with the best and the worst one, and calls a team faster only if its slowest
//! run beats the fastest one of the single agent, and if it got no less right.
//!
//! Only results without any mistake counted at first. Of forty parts, a cheap model
//! never gets all right, alone or in a team, and then there was nothing to compare.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::{plan_of, spent, Arm, End, Experiment, Line, Run, Task};

/// Fewer runs prove nothing, whatever they look like.
const FEW: usize = 3;

fn minutes(ms: u64) -> String {
    match ms {
        0..60_000 => format!("{} s", ms.div_ceil(1000)),
        _ => format!("{:.1} min", ms as f64 / 60_000.0),
    }
}

fn dollars(usd: f64) -> String {
    format!("${usd:.2}")
}

/// The middle one, and between which others it lies.
fn middle<T: Copy + PartialOrd>(values: impl Iterator<Item = T>, say: fn(T) -> String) -> String {
    let mut all: Vec<T> = values.collect();
    all.sort_by(|a, b| a.partial_cmp(b).expect("no NaN is measured"));
    match all[..] {
        [] => "–".to_string(),
        [one] => say(one),
        [first, .., last] => format!(
            "{} ({} to {})",
            say(all[all.len() / 2]),
            say(first),
            say(last)
        ),
    }
}

/// One run in one line.
pub fn one(run: &Run) -> String {
    let parts = run.passed.len() + run.missed.len();
    let mut text = format!(
        "  {}: {} of {parts} parts right, {}, {}{}",
        ended(run.end),
        run.passed.len(),
        minutes(run.ms),
        if run.estimated { "about " } else { "" },
        dollars(run.usd),
    );
    if run.limited {
        text.push_str(", waited for a limit of the service");
    }
    if run.peeked {
        text.push_str(", came across the hidden tests");
    }
    text
}

fn ended(end: End) -> &'static str {
    match end {
        End::Done => "done",
        End::Unfinished => "unfinished",
        End::OutOfTime => "out of time",
        End::NoPlan => "no plan",
    }
}

/// How a team did against the single agent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    TooFew,
    /// It got less of the work right. Being fast is worth nothing then.
    LessReliable,
    /// In the worst case, too. How many times, for the middle runs.
    Faster(f64),
    Slower(f64),
    NoClearDifference,
}

impl std::fmt::Display for Verdict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooFew => write!(f, "too few runs to say anything"),
            Self::LessReliable => write!(f, "right less often than alone"),
            Self::Faster(times) => write!(f, "**{times:.1} times as fast** as alone"),
            Self::Slower(times) => write!(f, "slower than alone, {times:.1} times as long"),
            Self::NoClearDifference => write!(f, "no clear difference to alone"),
        }
    }
}

pub fn verdict(team: &[&Run], alone: &[&Run]) -> Verdict {
    let share = |runs: &[&Run]| {
        let all: f64 = runs.iter().map(|run| run.share_right()).sum();
        all / runs.len().max(1) as f64
    };
    // Waiting for the service is not the team's fault, and work that was given up
    // says nothing about how long it takes.
    let times = |runs: &[&Run]| -> Vec<u64> {
        let is_fair = |run: &&&Run| run.end == End::Done && !run.limited && !run.peeked;
        let fair = runs.iter().filter(is_fair);
        let mut times: Vec<u64> = fair.map(|run| run.ms).collect();
        times.sort_unstable();
        times
    };
    if team.len() < FEW || alone.len() < FEW {
        return Verdict::TooFew;
    }
    if share(team) < share(alone) {
        return Verdict::LessReliable;
    }
    let (team, alone) = (times(team), times(alone));
    if team.len() < FEW || alone.len() < FEW {
        return Verdict::TooFew;
    }
    let middle = |times: &[u64]| times[times.len() / 2].max(1) as f64;
    if team[team.len() - 1] < alone[0] {
        Verdict::Faster(middle(&alone) / middle(&team))
    } else if team[0] > alone[alone.len() - 1] {
        Verdict::Slower(middle(&team) / middle(&alone))
    } else {
        Verdict::NoClearDifference
    }
}

/// Everything as Markdown: what came out per task, then every single run.
pub fn report(experiment: &Experiment, lines: &[Line]) -> String {
    let runs = lines.iter().filter_map(|line| match line {
        Line::Run(run) => Some(run),
        Line::Plan(_) => None,
    });
    let runs: Vec<&Run> = runs.collect();
    let planned = experiment.runs();
    let is_done = |&&(round, task, arm): &&(usize, &Task, Arm)| {
        let same = |run: &&Run| (run.round, &run.task, run.arm) == (round, &task.id, arm);
        runs.iter().any(same)
    };
    let mut text = format!(
        "# {}\n\n{} of {} runs with `{}`{}. {} in all. Every run may cost {} and take {}, whoever \
         does it, and nobody answers questions. Hidden tests judge the results.\n",
        experiment.title,
        planned.iter().filter(is_done).count(),
        planned.len(),
        experiment.executor,
        experiment
            .model
            .as_ref()
            .map_or(String::new(), |model| format!(" and `{model}`")),
        dollars(spent(lines)),
        dollars(experiment.run_usd),
        minutes((experiment.run_minutes * 60_000.0) as u64),
    );
    for task in &experiment.tasks {
        let mine: Vec<&Run> = runs.iter().filter(|r| r.task == task.id).copied().collect();
        summary(&mut text, task, &mine);
    }
    text.push_str("\n## Every run\n\n");
    text.push_str("| Task | Round | Who | End | Parts right | Time | Cost | Missing |\n");
    text.push_str("|---|---|---|---|---|---|---|---|\n");
    for run in &runs {
        let mut missing = run.missed.join(", ");
        for (is_so, what) in [
            (run.limited, "waited for a limit of the service"),
            (run.peeked, "came across the hidden tests"),
        ] {
            if is_so {
                let comma = if missing.is_empty() { "" } else { "; " };
                let _ = write!(missing, "{comma}{what}");
            }
        }
        let _ = writeln!(
            text,
            "| {} | {} | {} | {} | {} of {} | {} | {}{} | {missing} |",
            run.task,
            run.round,
            run.arm,
            ended(run.end),
            run.passed.len(),
            run.passed.len() + run.missed.len(),
            minutes(run.ms),
            if run.estimated { "≈ " } else { "" },
            dollars(run.usd),
        );
    }
    for round in 1..=experiment.rounds {
        for task in &experiment.tasks {
            if let Some(plan) = plan_of(lines, &task.id, round) {
                let _ = write!(
                    text,
                    "{}- Plan for {} in round {round}: {} tickets, {}, {}{}",
                    if round == 1 && task.id == experiment.tasks[0].id {
                        "\n"
                    } else {
                        ""
                    },
                    task.id,
                    plan.tickets.len(),
                    minutes(plan.ms),
                    dollars(plan.usd),
                    match &plan.failed {
                        Some(why) => format!(". It failed: {why}\n"),
                        None => "\n".to_string(),
                    },
                );
            }
        }
    }
    text
}

fn summary(text: &mut String, task: &Task, runs: &[&Run]) {
    let mut by: BTreeMap<Arm, Vec<&Run>> = BTreeMap::new();
    for run in runs {
        by.entry(run.arm).or_default().push(run);
    }
    let _ = write!(
        text,
        "\n## {}\n\n\
         | Who | All parts right | Parts right | Time | Cost | Cost per right part | Questions \
         refused | Lost tries |\n|---|---|---|---|---|---|---|---|\n",
        task.title
    );
    for (arm, runs) in &by {
        let sum = |of: fn(&Run) -> usize| runs.iter().map(|run| of(run)).sum::<usize>();
        let parts = sum(|run| run.passed.len());
        let usd: f64 = runs.iter().map(|run| run.usd).sum();
        let _ = writeln!(
            text,
            "| {arm} | {} of {} | {parts} of {} | {} | {} | {} | {} | {} |",
            runs.iter().filter(|run| run.is_right()).count(),
            runs.len(),
            runs.len() * task.judge.len(),
            middle(runs.iter().map(|run| run.ms), minutes),
            middle(runs.iter().map(|run| run.usd), dollars),
            match parts {
                0 => "–".to_string(),
                _ => dollars(usd / parts as f64),
            },
            sum(|run| run.questions),
            sum(|run| run.lost.values().sum()),
        );
    }
    let none = Vec::new();
    let alone = by.get(&Arm::Alone).unwrap_or(&none);
    text.push('\n');
    for (arm, team) in by.iter().filter(|(arm, _)| **arm != Arm::Alone) {
        let _ = writeln!(text, "- {arm}: {}", verdict(team, alone));
    }
}
