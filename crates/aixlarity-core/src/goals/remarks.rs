//! What an agent has to say to the others.
//!
//! Agents do not talk to each other while they work: whoever has to answer
//! questions gets nothing done (docs/research/large-scale-agents.md, section 4).
//! But some of what one of them learns would save the next one an hour. So an
//! agent may end its summary with lines of a fixed form:
//!
//! ```text
//! Found [src/store.rs]: rows are sorted by key already
//! Tried [package.json, src/a.test.js]: fake timers, but the runner ignores them
//! Promise: load(path) -> Store, and it fails if the file is missing
//! ```
//!
//! A finding is one agent's word. It counts only with files that show it, whoever
//! reads it is told where it comes from, and it is out of date as soon as somebody
//! else changes one of these files. Claude Code and Codex both let agents write
//! notes for later sessions; here the notes also have to survive a hundred others
//! who change the project meanwhile.

use std::path::{Component, Path};

use serde::{Deserialize, Serialize};

use super::board::{Board, Phase};
use super::repo::shorten;
use super::scope::Verdict;

/// Of one summary. More is a report, not a hint.
const MOST: usize = 3;
const LONGEST: usize = 400;
const LONGEST_PROMISE: usize = 4_000;
/// What a new agent is told, and how much of that may have nothing to do with
/// its own files.
const TOLD: usize = 8;
const OTHERS: usize = 3;
const PLANNER: usize = 30;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Remarks {
    /// What others may rely on now, in place of what the ticket had promised.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub promise: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<Finding>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    /// Files that show it.
    pub files: Vec<String>,
    pub text: String,
    /// Something that did not work, as opposed to something that is so.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub failed: bool,
}

/// A finding and what became of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub id: usize,
    /// Position of the ticket whose agent found it.
    pub ticket: usize,
    pub finding: Finding,
    /// Position of the ticket that has changed one of its files since.
    pub outdated: Option<usize>,
    /// The user does not want others to go by it.
    pub forgotten: bool,
}

impl Remarks {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    /// Read the lines meant for others. `dir`: where the agent worked. What names
    /// no file that is there has nothing to show for itself.
    pub fn read(summary: &str, dir: &Path) -> Self {
        let mut remarks = Self::default();
        let mut lines = summary.lines().peekable();
        while let Some(line) = lines.next() {
            let line = plain(line);
            if let Some(first) = after_word(line, "promise") {
                let mut text = vec![first.to_string()];
                while let Some(more) = lines.next_if(|line| !begins_something(line)) {
                    text.push(more.trim_end().to_string());
                }
                let text = shorten(text.join("\n").trim(), LONGEST_PROMISE);
                remarks.promise = Some(text).filter(|text| !text.is_empty());
            } else if let Some(finding) = Finding::read(line) {
                let is_there = |file: &String| is_inside(file) && dir.join(file).exists();
                if remarks.findings.len() < MOST && finding.files.iter().any(is_there) {
                    let files = finding.files.into_iter().filter(is_there).collect();
                    remarks.findings.push(Finding { files, ..finding });
                }
            }
        }
        remarks
    }
}

impl Finding {
    fn read(line: &str) -> Option<Self> {
        let (failed, rest) = match (starts(line, "found"), starts(line, "tried")) {
            (Some(rest), _) => (false, rest),
            (_, Some(rest)) => (true, rest),
            _ => return None,
        };
        let (files, text) = rest.trim_start().strip_prefix('[')?.split_once(']')?;
        let text = text.trim_start_matches(['*', ' ']).strip_prefix(':')?;
        let text = shorten(text.trim_start_matches('*').trim(), LONGEST);
        let files: Vec<String> = files
            .split(',')
            .map(|file| file.trim().trim_matches('`'))
            // A line number helps the reader, but the file is what counts.
            .map(|file| file.split(':').next().unwrap_or(file).to_string())
            .filter(|file| !file.is_empty())
            .collect();
        (!text.is_empty() && !files.is_empty()).then_some(Self {
            files,
            text,
            failed,
        })
    }
}

/// A line without the marks that agents like to put around it.
fn plain(line: &str) -> &str {
    let line = line.trim();
    let line = line.strip_prefix("- ").unwrap_or(line);
    line.strip_prefix("* ")
        .unwrap_or(line)
        .trim_start_matches('*')
}

fn starts<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    let head = line.get(..word.len())?;
    head.eq_ignore_ascii_case(word).then(|| &line[word.len()..])
}

fn after_word<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    let rest = starts(line, word)?.trim_start_matches('*');
    Some(rest.strip_prefix(':')?.trim_start_matches('*').trim())
}

/// A blank line ends a promise, and so does the next remark.
fn begins_something(line: &str) -> bool {
    let line = plain(line);
    line.is_empty() || Finding::read(line).is_some() || after_word(line, "promise").is_some()
}

pub fn is_inside(path: &str) -> bool {
    let mut parts = Path::new(path).components();
    !path.is_empty() && parts.all(|part| matches!(part, Component::Normal(_)))
}

impl Known {
    /// As a line of a list for an agent.
    pub fn describe(&self) -> String {
        let Finding {
            files,
            text,
            failed,
        } = &self.finding;
        let what = if *failed { "Did not work: " } else { "" };
        format!("- {what}{text} (see {})", files.join(", "))
    }

    /// Whether others can go by it. What an agent says about its own changes means
    /// nothing to them before they have these changes.
    pub fn holds(&self, board: &Board) -> bool {
        let source = &board.tickets[self.ticket];
        let about_itself = || {
            let changed = &source.evidence.files;
            self.finding.files.iter().any(|file| changed.contains(file))
        };
        let waits = matches!(source.phase, Phase::Claimed);
        self.outdated.is_none()
            && !self.forgotten
            && (source.is_integrated() || (!waits && !about_itself()))
    }
}

/// What the agent of a ticket should know, the most fitting first.
pub fn for_ticket(board: &Board, index: usize) -> Vec<&Known> {
    let ticket = board.ticket_spec(index);
    let fits = |known: &Known| {
        let source = &board.ticket_spec(known.ticket).id;
        ticket.after().any(|name| name == source)
            || known.finding.files.iter().any(|file| {
                board.scope(index).judge(file) == Verdict::Allowed
                    || ticket.instructions.contains(file)
            })
    };
    let holding = board
        .findings
        .iter()
        .rev()
        .filter(|known| known.holds(board));
    // What it found itself is part of its own session or hint.
    let (near, far): (Vec<&Known>, Vec<&Known>) = holding
        .filter(|known| known.ticket != index)
        .partition(|known| fits(known));
    near.into_iter()
        .chain(far.into_iter().take(OTHERS))
        .take(TOLD)
        .collect()
}

/// What a planner should know, the newest first.
pub fn for_planner(board: &Board) -> Vec<&Known> {
    let findings = board.findings.iter().rev();
    findings
        .filter(|known| known.holds(board))
        .take(PLANNER)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn only_what_names_a_file_that_is_there_counts() {
        let dir = std::env::temp_dir().join(format!("remarks-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("src/a.rs"), "").unwrap();
        fs::write(dir.join("b.txt"), "").unwrap();
        let read = |text: &str| Remarks::read(text, &dir);
        let finding = |files: &[&str], text: &str, failed| Finding {
            files: files.iter().map(|file| file.to_string()).collect(),
            text: text.into(),
            failed,
        };

        let text = "I did it.\n\n- **Found [`src/a.rs:12`, gone.rs]:** it is sorted\n\
                    Tried [b.txt]: the other way, too slow\n\
                    Found [gone.rs]: nothing shows this\nFound: nor this\n\
                    Found [../b.txt]: elsewhere\nFound a bug in b.txt: and fixed it";
        assert_eq!(
            read(text).findings,
            [
                finding(&["src/a.rs"], "it is sorted", false),
                finding(&["b.txt"], "the other way, too slow", true),
            ]
        );
        assert_eq!(read(&"Found [b.txt]: x\n".repeat(9)).findings.len(), MOST);
        assert!(read("Everything is done, as promised.").is_empty());

        let text = "Done.\n**Promise:** load(path) -> Store\n  fails without a file\nFound \
                    [b.txt]: x\n\nPromises: none";
        let remarks = read(text);
        let promise = "load(path) -> Store\n  fails without a file";
        assert_eq!(remarks.promise.as_deref(), Some(promise));
        assert_eq!(remarks.findings.len(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
