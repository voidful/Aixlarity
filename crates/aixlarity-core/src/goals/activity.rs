//! What an agent is doing, in words that are the same for every vendor.
//!
//! One line per action, next to the agent's own output. The last one is shown on
//! the ticket while it is being worked on; all of them answer how a result came
//! about. Nothing is ever decided from them.
//!
//! A file, not a message to the engine: a second window, or one that watches a
//! goal running in another process, sees the same.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::journal::now_ms;
use super::repo::{beside, shorten};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    Read,
    Edit,
    Run,
    Say,
    /// What the user told it while it was at work.
    Hear,
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Activity {
    pub at: u64,
    pub turn: u32,
    pub act: Act,
    /// A path, a command, or the agent's own words.
    pub text: String,
}

const LONGEST: usize = 2_000;

fn file(records: &Path) -> PathBuf {
    beside(records, "activity.jsonl")
}

/// Best effort: a full disk stops the work soon enough, not this.
pub fn note(records: &Path, turn: u32, act: Act, text: &str) {
    let activity = Activity {
        at: now_ms(),
        turn,
        act,
        text: shorten(text.trim(), LONGEST),
    };
    let write = || -> io::Result<()> {
        let mut line = serde_json::to_vec(&activity)?;
        line.push(b'\n');
        if let Some(folder) = records.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut file = File::options()
            .create(true)
            .append(true)
            .open(file(records))?;
        file.write_all(&line)
    };
    let _ = write();
}

/// Everything one attempt did, oldest first.
pub fn all(records: &Path) -> Vec<Activity> {
    let text = fs::read_to_string(file(records)).unwrap_or_default();
    let parse = |line: &str| serde_json::from_str(line).ok();
    text.lines().filter_map(parse).collect()
}

/// The newest one, without reading the rest: this runs several times a second
/// for every agent at work.
pub fn last(records: &Path) -> Option<Activity> {
    // Room for the longest line even if every character had to be escaped.
    const ENOUGH: u64 = 6 * LONGEST as u64 + 1_000;
    let mut file = File::open(file(records)).ok()?;
    let length = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(ENOUGH)))
        .ok()?;
    let mut end = Vec::new();
    file.read_to_end(&mut end).ok()?;
    let lines = end.split(|byte| *byte == b'\n');
    lines
        .rev()
        .find_map(|line| serde_json::from_slice(line).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_line_is_found_behind_a_long_one() {
        let folder = std::env::temp_dir().join(format!("activity-{}", uuid::Uuid::new_v4()));
        let records = folder.join("a.b-1");
        assert_eq!(last(&records), None);
        note(&records, 1, Act::Say, &"\u{1}".repeat(50_000));
        note(&records, 2, Act::Run, " cargo test\n");
        let newest = last(&records).unwrap();
        assert_eq!(
            (newest.turn, newest.act, newest.text.as_str()),
            (2, Act::Run, "cargo test")
        );
        assert_eq!(all(&records).len(), 2);
        fs::remove_dir_all(folder).unwrap();
    }
}
