//! What an agent has to hear while it is at work: words of the user, and news about
//! what it relies on.
//!
//! The engine leaves the words where the agent cannot reach them. Whoever stands
//! between the agent and its tools hands them over with the next tool call: for
//! Claude Code that is our gate, whose answer may carry text that the agent reads
//! next to the tool's result. So the agent hears it in the middle of its work, and
//! nothing has to be stopped for it.
//!
//! A message is a file, `7.json`. Taking it means renaming it to `7.heard`: agents
//! call several tools at once, and only one of the gates gets to do that.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::repo::{beside, shorten};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Letter {
    /// From the system. Otherwise it is from the user, whose word counts more.
    pub news: bool,
    pub text: String,
}

fn folder(records: &Path) -> PathBuf {
    beside(records, "mail")
}

pub fn put(records: &Path, id: u64, letter: &Letter) -> io::Result<()> {
    let folder = folder(records);
    fs::create_dir_all(&folder)?;
    let draft = folder.join(format!("{id}.draft"));
    fs::write(&draft, serde_json::to_vec(letter)?)?;
    fs::rename(draft, folder.join(format!("{id}.json")))
}

/// Everything that was not taken yet, oldest first, as long as it fits into
/// `room` characters. The rest comes with the next call.
pub fn take(records: &Path, mut room: usize) -> Vec<Letter> {
    let folder = folder(records);
    let mut letters = Vec::new();
    for id in ids(&folder, "json") {
        let file = folder.join(format!("{id}.json"));
        let bytes = fs::read(&file).unwrap_or_default();
        let mut letter: Letter = serde_json::from_slice(&bytes).unwrap_or_default();
        let length = letter.text.chars().count();
        if length > room && !letters.is_empty() {
            break;
        }
        if fs::rename(&file, file.with_extension("heard")).is_ok() {
            if length > room {
                letter.text = shorten(&letter.text, room);
            }
            letters.push(letter);
            room = room.saturating_sub(length);
        }
    }
    letters
}

/// Take a message away again. Returns whether that was in time: `false` if the
/// agent has it.
pub fn withdraw(records: &Path, id: u64) -> bool {
    let file = folder(records).join(format!("{id}.json"));
    fs::remove_file(&file).is_ok() || !file.with_extension("heard").exists()
}

/// Messages the agent got.
pub fn taken(records: &Path) -> Vec<u64> {
    ids(&folder(records), "heard")
}

/// Messages that were put there, taken or not.
pub fn known(records: &Path) -> Vec<u64> {
    let folder = folder(records);
    // In this order: one that is taken at this moment is seen at least once.
    [ids(&folder, "json"), ids(&folder, "heard")].concat()
}

/// Before a new turn: whatever is still unknown to the agent is part of what it
/// is told then.
pub fn clear(records: &Path) {
    let _ = fs::remove_dir_all(folder(records));
}

fn ids(folder: &Path, ending: &str) -> Vec<u64> {
    let mut ids: Vec<u64> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let (id, end) = name.split_once('.')?;
            (end == ending).then(|| id.parse().ok())?
        })
        .collect();
    ids.sort_unstable();
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_handed_over_once_and_in_order() {
        let root = std::env::temp_dir().join(format!("mail-{}", uuid::Uuid::new_v4()));
        let records = root.join("a.b-1");
        let from_user = |text: &str| Letter {
            news: false,
            text: text.to_string(),
        };
        assert!(take(&records, 100).is_empty());
        put(&records, 10, &from_user("second")).unwrap();
        put(&records, 9, &from_user("first")).unwrap();
        let first = [from_user("first")];
        assert_eq!(take(&records, 8), first, "the other has to wait");
        assert_eq!(taken(&records), [9]);
        assert_eq!(known(&records), [10, 9]);
        assert_eq!(take(&records, 100), [from_user("second")]);
        assert!(take(&records, 100).is_empty());
        put(&records, 11, &from_user(&"x".repeat(50))).unwrap();
        assert_eq!(take(&records, 20).len(), 1, "too long, but never stuck");
        put(&records, 12, &from_user("never mind")).unwrap();
        assert!(withdraw(&records, 12) && withdraw(&records, 13));
        assert!(!withdraw(&records, 11), "the agent has it");
        assert!(take(&records, 100).is_empty());
        clear(&records);
        assert!(known(&records).is_empty());
        fs::remove_dir_all(root).unwrap();
    }
}
