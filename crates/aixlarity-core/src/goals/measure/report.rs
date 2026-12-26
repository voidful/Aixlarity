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

/// The saved Markdown must be reproducible across machines. Only localize at
/// the display boundary, before inserting task names and raw diagnostics.
#[derive(Clone, Copy, PartialEq)]
enum Language {
    English,
    Taiwan,
}

use Language::{English, Taiwan};

impl Language {
    fn text(self, tw: &'static str, en: &'static str) -> &'static str {
        if self == Taiwan {
            tw
        } else {
            en
        }
    }

    fn parts(self, right: usize, all: usize) -> String {
        match self {
            Taiwan => format!("{right}/{all}"),
            English => format!("{right} of {all}"),
        }
    }

    fn duration(self, ms: u64) -> String {
        match ms {
            0..60_000 => format!("{} {}", ms.div_ceil(1000), self.text("秒", "s")),
            _ => format!("{:.1} {}", ms as f64 / 60_000.0, self.text("分鐘", "min")),
        }
    }

    fn cost(self, usd: f64) -> String {
        format!("{}${usd:.2}", self.text("US", ""))
    }

    /// Report the median and range, or the single result.
    fn middle<T: Copy + PartialOrd>(
        self,
        values: impl Iterator<Item = T>,
        say: impl Fn(T) -> String,
    ) -> String {
        let mut all: Vec<T> = values.collect();
        all.sort_by(|a, b| a.partial_cmp(b).expect("no NaN is measured"));
        match all[..] {
            [] => "–".to_string(),
            [one] => say(one),
            [first, .., last] => {
                let mid = say(all[all.len() / 2]);
                let (low, high) = (say(first), say(last));
                match self {
                    Taiwan => format!("{mid}（{low} 至 {high}）"),
                    English => format!("{mid} ({low} to {high})"),
                }
            }
        }
    }

    fn ended(self, end: End) -> &'static str {
        match end {
            End::Done => self.text("已完成", "done"),
            End::Unfinished => self.text("未完成", "unfinished"),
            End::OutOfTime => self.text("逾時", "out of time"),
            End::NoPlan => self.text("未產生計畫", "no plan"),
        }
    }

    fn caveats(self, run: &Run) -> impl Iterator<Item = &'static str> {
        [
            run.limited.then_some(self.text(
                "曾因服務用量限制而等候",
                "waited for a limit of the service",
            )),
            run.peeked
                .then_some(self.text("代理曾看到隱藏測試", "came across the hidden tests")),
        ]
        .into_iter()
        .flatten()
    }

    fn comparison(self, result: Verdict) -> String {
        if self == English {
            return result.to_string();
        }
        match result {
            Verdict::TooFew => "有效的執行次數不足，無法比較".into(),
            Verdict::LessReliable => "正確率低於單一代理".into(),
            Verdict::Faster(times) => format!("速度為單一代理的 **{times:.1} 倍**"),
            Verdict::Slower(times) => format!("耗時為單一代理的 {times:.1} 倍"),
            Verdict::NoClearDifference => "和單一代理相比，速度沒有明顯差異".into(),
        }
    }
}

pub fn one(run: &Run) -> String {
    let lang = if crate::locale::chinese() {
        Taiwan
    } else {
        English
    };
    let state = lang.ended(run.end);
    let parts = lang.parts(run.passed.len(), run.passed.len() + run.missed.len());
    let time = lang.duration(run.ms);
    let about = if run.estimated {
        lang.text("約 ", "about ")
    } else {
        lang.text(" ", "")
    };
    let cost = lang.cost(run.usd);
    let mut text = match lang {
        Taiwan => format!("  {state}，通過 {parts} 項檢查，耗時 {time}，費用{about}{cost}"),
        English => format!("  {state}: {parts} parts right, {time}, {about}{cost}"),
    };
    for note in lang.caveats(run) {
        text.push_str(lang.text("，", ", "));
        text.push_str(note);
    }
    text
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

/// Keep the original English report for published benchmarks and automation.
pub fn report(experiment: &Experiment, lines: &[Line]) -> String {
    render(experiment, lines, English)
}

/// A human-readable view of the same data, not a translated copy of a string.
/// Titles, failure diagnostics, task IDs and arm names are uninterpreted data.
pub fn report_tw(experiment: &Experiment, lines: &[Line]) -> String {
    render(experiment, lines, Taiwan)
}

fn render(experiment: &Experiment, lines: &[Line], lang: Language) -> String {
    let runs: Vec<_> = lines
        .iter()
        .filter_map(|line| match line {
            Line::Run(run) => Some(run),
            Line::Plan(_) => None,
        })
        .collect();
    let planned = experiment.runs();
    let is_done = |&&(round, task, arm): &&(usize, &Task, Arm)| {
        runs.iter()
            .any(|run| (run.round, &run.task, run.arm) == (round, &task.id, arm))
    };
    let completed = lang.parts(planned.iter().filter(is_done).count(), planned.len());
    let mut executor = format!("`{}`", experiment.executor);
    if let Some(model) = &experiment.model {
        executor.push_str(lang.text(" 和 ", " and "));
        let _ = write!(executor, "`{model}`");
    }
    let total = lang.cost(spent(lines));
    let cost = lang.cost(experiment.run_usd);
    let duration = lang.duration((experiment.run_minutes * 60_000.0) as u64);
    let mut text = format!("# {}\n\n", experiment.title);
    match lang {
        Taiwan => text.push_str(&format!("使用 {executor}，已完成 {completed} 次，共花費 {total}。每次執行的預算上限為 {cost}，時間上限為 {duration}。所有組別都不會收到人工回覆，成果一律以隱藏測試評分。\n")),
        English => text.push_str(&format!("{completed} runs with {executor}. {total} in all. Every run may cost {cost} and take {duration}, whoever does it, and nobody answers questions. Hidden tests judge the results.\n")),
    }
    for task in &experiment.tasks {
        let mine: Vec<&Run> = runs.iter().filter(|r| r.task == task.id).copied().collect();
        summary(&mut text, task, &mine, lang);
    }
    text.push_str(lang.text("\n## 各次執行結果\n\n", "\n## Every run\n\n"));
    text.push_str(lang.text(
        "| 任務 | 回合 | 組別 | 結果 | 通過項目 | 耗時 | 費用 | 未通過項目與備註 |\n",
        "| Task | Round | Who | End | Parts right | Time | Cost | Missing |\n",
    ));
    text.push_str("|---|---|---|---|---|---|---|---|\n");
    for run in &runs {
        let mut missing = run.missed.join(lang.text("、", ", "));
        for note in lang.caveats(run) {
            if !missing.is_empty() {
                missing.push_str(lang.text("。", "; "));
            }
            missing.push_str(note);
        }
        let _ = writeln!(
            text,
            "| {} | {} | {} | {} | {} | {} | {}{} | {missing} |",
            run.task,
            run.round,
            run.arm,
            lang.ended(run.end),
            lang.parts(run.passed.len(), run.passed.len() + run.missed.len()),
            lang.duration(run.ms),
            if run.estimated { "≈ " } else { "" },
            lang.cost(run.usd),
        );
    }
    for round in 1..=experiment.rounds {
        for task in &experiment.tasks {
            if let Some(plan) = plan_of(lines, &task.id, round) {
                if round == 1 && task.id == experiment.tasks[0].id {
                    text.push('\n');
                }
                let id = &task.id;
                let count = plan.tickets.len();
                let time = lang.duration(plan.ms);
                let cost = lang.cost(plan.usd);
                match lang {
                    Taiwan => text.push_str(&format!("- {id} 第 {round} 回合的規劃結果共 {count} 張工單，耗時 {time}，費用 {cost}")),
                    English => text.push_str(&format!("- Plan for {id} in round {round}: {count} tickets, {time}, {cost}")),
                }
                if let Some(why) = &plan.failed {
                    text.push_str(lang.text("。規劃失敗，原因為 ", ". It failed: "));
                    text.push_str(why);
                }
                text.push('\n');
            }
        }
    }
    text
}

fn summary(text: &mut String, task: &Task, runs: &[&Run], lang: Language) {
    let mut by: BTreeMap<Arm, Vec<&Run>> = BTreeMap::new();
    for run in runs {
        by.entry(run.arm).or_default().push(run);
    }
    let _ = write!(text, "\n## {}\n\n", task.title);
    text.push_str(lang.text(
        "| 組別 | 全數通過次數 | 通過項目 | 耗時 | 費用 | 每通過一項的成本 | 拒絕的請求數 | 未產生成果的嘗試次數 |\n",
        "| Who | All parts right | Parts right | Time | Cost | Cost per right part | Questions refused | Lost tries |\n",
    ));
    text.push_str("|---|---|---|---|---|---|---|---|\n");
    for (arm, runs) in &by {
        let sum = |of: fn(&Run) -> usize| runs.iter().map(|run| of(run)).sum::<usize>();
        let parts = sum(|run| run.passed.len());
        let usd: f64 = runs.iter().map(|run| run.usd).sum();
        let _ = writeln!(
            text,
            "| {arm} | {} | {} | {} | {} | {} | {} | {} |",
            lang.parts(runs.iter().filter(|run| run.is_right()).count(), runs.len()),
            lang.parts(parts, runs.len() * task.judge.len()),
            lang.middle(runs.iter().map(|run| run.ms), |ms| lang.duration(ms)),
            lang.middle(runs.iter().map(|run| run.usd), |usd| lang.cost(usd)),
            match parts {
                0 => "–".to_string(),
                _ => lang.cost(usd / parts as f64),
            },
            sum(|run| run.questions),
            sum(|run| run.lost.values().sum()),
        );
    }
    let none = Vec::new();
    let alone = by.get(&Arm::Alone).unwrap_or(&none);
    text.push('\n');
    for (arm, team) in by.iter().filter(|(arm, _)| **arm != Arm::Alone) {
        let _ = writeln!(
            text,
            "- {arm}{}{}",
            lang.text("：", ": "),
            lang.comparison(verdict(team, alone))
        );
    }
}
