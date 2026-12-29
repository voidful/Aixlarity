//! Where a goal lives on disk, and how other processes talk to it.
//!
//! Everything is outside the project: agents cannot reach it, and `git status`
//! stays clean. One process runs a goal and is the only one that writes its
//! journal. Others read the journal and leave commands in the inbox.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::commands::Command;
use super::journal::{now_ms, Journal, Record};
use super::process::{signal_group, Signal};

#[derive(Clone, Debug)]
pub struct Store {
    pub dir: PathBuf,
}

/// Held by the one process that runs a goal. The system releases the file when
/// the process ends, however it ends. A copy of it can live on in a child for
/// some milliseconds, so an orderly end also removes the owner's note.
#[derive(Debug)]
pub struct Lock {
    held: Option<(Store, File)>,
}

impl Lock {
    /// Detach the directory while we still own the lock. Closing the lock
    /// first would let another window start work in a folder about to vanish.
    /// Unlinking an open lock on NFS leaves a hidden file and a non-empty
    /// directory. After the rename, neither cleanup nor Drop uses the old ID.
    pub(super) fn discard(&mut self) -> io::Result<()> {
        let Some((store, _)) = &self.held else {
            return Ok(());
        };
        let state = store
            .dir
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| io::Error::other("missing goal state directory"))?;
        let retired = state.join(format!(".removing-{}", uuid::Uuid::new_v4()));
        fs::rename(&store.dir, &retired)?;
        drop(self.held.take());
        // A live timeline may still have its journal open until it observes
        // the removal. Only retry in the detached directory, never its successor.
        for _ in 0..10 {
            match fs::remove_dir_all(&retired) {
                Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                result => return result,
            }
        }
        fs::remove_dir_all(retired)
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        if let Some((store, _)) = &self.held {
            let _ = fs::remove_file(store.owner());
        }
    }
}

impl Store {
    /// Local reading positions and personal checks are independent of the
    /// engine. Replace a complete document under a separate update lock so
    /// an unlocked reader never sees a partially written decision.
    pub(super) fn save_local(&self, name: &str, data: &impl serde::Serialize) -> io::Result<()> {
        let temp = self
            .dir
            .join(format!("{name}-{}.tmp", uuid::Uuid::new_v4()));
        let mut file = File::create_new(&temp)?;
        let replace = || -> io::Result<()> {
            writeln!(file, "{}", serde_json::to_string(data)?)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp, self.dir.join(name))?;
            #[cfg(unix)]
            File::open(&self.dir)?.sync_all()?;
            Ok(())
        };
        let result = replace();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }

    /// `state` is the project's folder for local data.
    pub fn new(state: &Path, goal: &str) -> Self {
        Self {
            dir: state.join("goals").join(goal),
        }
    }

    /// A short name is convenient to type, but two windows can choose the
    /// same one. Only creating the last directory ourselves gives us the right
    /// to write the journal (or delete the draft on failure). An unlocked goal
    /// may simply be paused, so taking its lock would not prove ownership.
    pub(super) fn reserve(
        state: &Path,
        mut next_id: impl FnMut() -> String,
    ) -> io::Result<(Self, Lock)> {
        fs::create_dir_all(state.join("goals"))?;
        for _ in 0..32 {
            let store = Self::new(state, &next_id());
            match fs::create_dir(&store.dir) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
                Ok(()) => {}
            }
            // Another process can start cleaning up interrupted drafts between
            // mkdir and lock. Give up this name rather than proceeding unlocked.
            match store.lock() {
                Ok(Some(lock)) => return Ok((store, lock)),
                Ok(None) => continue,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not reserve a fresh goal folder; please try again",
        ))
    }

    /// Goals of a project, newest first.
    pub fn list(state: &Path) -> Vec<Self> {
        let mut found: Vec<(std::time::SystemTime, Self)> = fs::read_dir(state.join("goals"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let store = Self { dir: entry.path() };
                let journal = fs::metadata(store.journal()).ok()?;
                let modified = journal.modified().ok()?;
                (journal.len() > 0).then_some((modified, store))
            })
            .collect();
        found.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
        found.into_iter().map(|(_, store)| store).collect()
    }

    /// Goals whose creation was cut off. Their journal never began, and whoever
    /// was creating them holds them no more.
    pub fn cut_off(state: &Path) -> Vec<(Self, Lock)> {
        let not_begun = |store: &Self| {
            // If the journal is unreadable, we cannot conclude it is empty.
            // Leave links and unexpected file types alone as well.
            if !fs::symlink_metadata(&store.dir).is_ok_and(|dir| dir.is_dir()) {
                return false;
            }
            match fs::symlink_metadata(store.journal()) {
                Ok(file) => file.is_file() && file.len() == 0,
                Err(error) => error.kind() == io::ErrorKind::NotFound,
            }
        };
        fs::read_dir(state.join("goals"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| Self { dir: entry.path() })
            .filter(not_begun)
            .filter_map(|store| Some((store.clone(), store.lock().ok()??)))
            // It may have begun just before we held it.
            .filter(|(store, _)| not_begun(store))
            .collect()
    }

    pub fn id(&self) -> String {
        self.dir
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn journal(&self) -> PathBuf {
        self.dir.join("journal.jsonl")
    }

    pub fn hub(&self) -> PathBuf {
        self.dir.join("hub.git")
    }

    /// Working directory of one attempt. A new attempt never reuses an old one,
    /// so an agent that was given up on cannot write into its successor's files.
    pub fn tree(&self, ticket: &str, attempt: u32) -> PathBuf {
        self.trees().join(format!("{ticket}-{attempt}"))
    }

    pub fn trees(&self) -> PathBuf {
        self.dir.join("trees")
    }

    /// Beginning of the file names that belong to one attempt.
    pub fn records(&self, ticket: &str, attempt: u32) -> PathBuf {
        self.dir
            .join("attempts")
            .join(format!("{ticket}-{attempt}"))
    }

    /// What the user shows to agents.
    pub fn pictures(&self) -> PathBuf {
        self.dir.join("pictures")
    }

    pub fn checks(&self) -> PathBuf {
        self.dir.join("checks")
    }

    pub fn running(&self) -> Running {
        Running {
            dir: self.dir.join("running"),
        }
    }

    pub fn read(&self) -> io::Result<Vec<Record>> {
        Journal::read(&self.journal())
    }

    fn try_lock(&self) -> io::Result<Option<File>> {
        let file = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.dir.join("lock"))?;
        match file.try_lock() {
            Ok(()) => {
                // A concurrent deletion may have moved the old directory
                // between open and try_lock. Never claim its replacement.
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    let held = file.metadata()?;
                    let current = fs::metadata(self.dir.join("lock"))?;
                    if (held.dev(), held.ino()) != (current.dev(), current.ino()) {
                        return Err(io::ErrorKind::NotFound.into());
                    }
                }
                Ok(Some(file))
            }
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(error)) => Err(error),
        }
    }

    fn owner(&self) -> PathBuf {
        self.dir.join("owner")
    }

    /// Become the one process that runs this goal. `None` if there is one.
    pub fn lock(&self) -> io::Result<Option<Lock>> {
        let Some(file) = self.try_lock()? else {
            return Ok(None);
        };
        fs::write(self.owner(), std::process::id().to_string())?;
        Ok(Some(Lock {
            held: Some((self.clone(), file)),
        }))
    }

    /// Like `lock`, but patient. When we start a program, the child briefly holds
    /// a copy of every open file, this one included, until it becomes the new
    /// program. A lock that was just released can look taken for that moment.
    pub async fn lock_patiently(&self) -> io::Result<Option<Lock>> {
        for _ in 0..100 {
            if let Some(lock) = self.lock()? {
                return Ok(Some(lock));
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        Ok(None)
    }

    /// Never says yes for a goal whose process has ended, so nobody waits for an
    /// engine that will not read its inbox again.
    pub fn is_running(&self) -> bool {
        // A runner publishes its owner file only after taking the lock.
        // Most goals in a cross-project overview are idle. Looking at them
        // must not create a lock or compete with a runner for a write lock.
        // A positive marker alone is never proof that a process survived.
        let owner = self.owner();
        if !owner.exists() {
            return false;
        }
        match self.try_lock() {
            Ok(None) => owner.exists(),
            Ok(Some(free)) => {
                // Left by a process that was killed.
                let _ = fs::remove_file(owner);
                // A child starting alongside this read can briefly inherit
                // the descriptor. Release the probe before returning so it
                // cannot delay the runner that is about to take over.
                let _ = free.unlock();
                false
            }
            Err(_) => false,
        }
    }

    /// Remove lock files of git commands that were cut off. Only call while
    /// holding the goal's lock.
    pub async fn clear_git_locks(&self) -> io::Result<()> {
        let folders = [self.hub(), self.dir.join("trees"), self.checks()];
        let mut locks: Vec<PathBuf> = folders
            .iter()
            .filter_map(|folder| fs::read_dir(folder).ok())
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ending| ending == "lock"))
            .collect();
        if locks.is_empty() {
            return Ok(());
        }
        // If we were killed, a git command we had started may still be busy. It
        // will be done soon; until then the lock is not stale.
        for _ in 0..100 {
            if !is_mentioned_by_git(&self.hub()).await {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        locks.retain(|lock| lock.exists());
        locks.iter().try_for_each(fs::remove_file)
    }

    pub fn send(&self, command: &Command) -> io::Result<()> {
        self.enqueue(command).map(drop)
    }

    /// No command text or surrounding events leave the journal. In
    /// particular another editor saving the same spec is not our receipt.
    pub fn change_recorded(&self, receipt: &str) -> io::Result<bool> {
        use super::journal::Event;
        for record in self.read()?.into_iter().rev() {
            match record.event {
                Event::Edited { command, .. }
                | Event::RevisedAndRestarted { command, .. }
                | Event::Retried { command, .. }
                | Event::Rechecked { command, .. }
                    if command == receipt =>
                {
                    return Ok(true)
                }
                Event::Refused { command, why } if command == receipt => {
                    return Err(io::Error::other(why));
                }
                _ => (),
            }
        }
        Ok(false)
    }

    /// Return the same ID that the engine records. Another caller arriving at
    /// the same mode is not a receipt for our own request.
    pub fn enqueue(&self, command: &Command) -> io::Result<String> {
        let inbox = self.dir.join("inbox");
        fs::create_dir_all(&inbox)?;
        // Sorted by time, and those that one process sends in the same millisecond
        // by their number. Renamed into place, so nobody reads half a command.
        static SENT: AtomicU64 = AtomicU64::new(0);
        let number = SENT.fetch_add(1, Ordering::Relaxed);
        let id = uuid::Uuid::new_v4();
        let name = format!("{:015}-{number:09}-{id}", now_ms());
        let temporary = inbox.join(format!("{name}.tmp"));
        fs::write(&temporary, serde_json::to_vec(command)?)?;
        fs::rename(&temporary, inbox.join(format!("{name}.json")))?;
        Ok(name)
    }

    /// Commands in the order they were given, each with an id that stays the
    /// same if we crash before `forget`.
    pub fn commands(&self) -> io::Result<Vec<(String, Command)>> {
        let mut names: Vec<PathBuf> = match fs::read_dir(self.dir.join("inbox")) {
            Ok(entries) => entries.flatten().map(|entry| entry.path()).collect(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        names.retain(|path| path.extension().is_some_and(|ending| ending == "json"));
        names.sort();
        let mut commands = Vec::new();
        for path in names {
            let id = path.file_stem().unwrap_or_default().to_string_lossy();
            match serde_json::from_slice(&fs::read(&path)?) {
                Ok(command) => commands.push((id.into_owned(), command)),
                Err(_) => fs::remove_file(&path)?,
            }
        }
        Ok(commands)
    }

    pub fn forget(&self, command: &str) -> io::Result<()> {
        fs::remove_file(self.dir.join("inbox").join(format!("{command}.json")))
    }
}

/// Process groups we started, one file each. If we are killed, our children
/// are not; the next run reads this and clears them away.
#[derive(Clone, Debug)]
pub struct Running {
    dir: PathBuf,
}

/// Removes the note when the program is over.
#[derive(Debug)]
pub struct Note {
    path: PathBuf,
}

impl Running {
    /// For a turn that is never run.
    pub(super) fn nowhere() -> Self {
        Self {
            dir: PathBuf::new(),
        }
    }

    pub fn note(&self, group: u32) -> Note {
        let path = self.dir.join(group.to_string());
        // Best effort: without the note an orphan merely lives longer.
        let _ = fs::create_dir_all(&self.dir);
        let _ = fs::write(&path, now_ms().to_string());
        Note { path }
    }

    /// Kill what an earlier run left behind. Process numbers are reused, so a
    /// number alone proves nothing: the start time has to match as well.
    pub async fn clear_orphans(&self) -> io::Result<usize> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Ok(0);
        };
        let mut killed = 0;
        for entry in entries.flatten() {
            let group: Option<u32> = entry.file_name().to_string_lossy().parse().ok();
            let noted: Option<u64> = fs::read_to_string(entry.path())
                .ok()
                .and_then(|text| text.parse().ok());
            if let (Some(group), Some(noted)) = (group, noted) {
                if started_at(group)
                    .await
                    .is_some_and(|started| started.abs_diff(noted) < 5_000)
                {
                    signal_group(group, Signal::Kill);
                    killed += 1;
                }
            }
            let _ = fs::remove_file(entry.path());
        }
        Ok(killed)
    }
}

impl Drop for Note {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Whether a git command that works on this repository is still running.
async fn is_mentioned_by_git(repository: &Path) -> bool {
    let output = tokio::process::Command::new("ps")
        .args(["-axww", "-o", "command="])
        .output()
        .await;
    let marker = format!("--git-dir {}", repository.display());
    output.is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains(&marker))
}

/// When a process started, in milliseconds since 1970.
async fn started_at(process: u32) -> Option<u64> {
    let output = tokio::process::Command::new("ps")
        .args(["-o", "etime=", "-p", &process.to_string()])
        .output()
        .await
        .ok()?;
    let age = parse_age(String::from_utf8_lossy(&output.stdout).trim())?;
    Some(now_ms().saturating_sub(age * 1000))
}

/// Seconds from `[[days-]hours:]minutes:seconds`.
fn parse_age(text: &str) -> Option<u64> {
    let (days, clock) = match text.split_once('-') {
        Some((days, clock)) => (days.parse::<u64>().ok()?, clock),
        None => (0, text),
    };
    let mut seconds = 0;
    for part in clock.split(':') {
        seconds = seconds * 60 + part.parse::<u64>().ok()?;
    }
    Some(days * 86_400 + seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        let state = std::env::temp_dir().join(format!("aixlarity-store-{}", uuid::Uuid::new_v4()));
        let store = Store::new(&state, "g");
        fs::create_dir_all(&store.dir).unwrap();
        store
    }

    #[cfg(unix)]
    #[test]
    fn a_retired_draft_cannot_remove_the_next_owners_note() {
        let goal = store();
        let state = goal.dir.parent().unwrap().parent().unwrap();
        let mut old = goal.lock().unwrap().unwrap();
        // Reserve the same name while the old guard is still in scope.
        old.discard().unwrap();
        let (fresh, guard) = Store::reserve(state, || "g".into()).unwrap();
        assert!(fresh.is_running());
        old.discard().unwrap();
        drop(old);
        let running = fresh.is_running();
        drop(guard);
        assert_eq!(fs::read_dir(state).unwrap().count(), 1);
        fs::remove_dir_all(state).unwrap();
        assert!(running);
    }

    #[test]
    fn an_open_timeline_can_close_after_the_goal_disappears() {
        let old = store();
        let state = old.dir.parent().unwrap().parent().unwrap();
        fs::write(old.journal(), "old journal").unwrap();
        let timeline = File::open(old.journal()).unwrap();
        let mut lock = old.lock().unwrap().unwrap();
        std::thread::scope(|scope| {
            let removing = scope.spawn(move || lock.discard());
            for _ in 0..200 {
                if !old.dir.exists() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(!old.dir.exists());
            let (fresh, guard) = Store::reserve(state, || "g".into()).unwrap();
            fs::write(fresh.journal(), "new journal").unwrap();
            drop(timeline);
            removing.join().unwrap().unwrap();
            assert!(fresh.is_running());
            assert_eq!(fs::read_to_string(fresh.journal()).unwrap(), "new journal");
            drop(guard);
        });
        assert_eq!(fs::read_dir(state).unwrap().count(), 1);
        fs::remove_dir_all(state).unwrap();
    }

    #[test]
    fn a_short_name_collision_never_reuses_a_paused_or_busy_goal() {
        let paused = store();
        let state = paused.dir.parent().unwrap().parent().unwrap();
        fs::write(paused.journal(), "existing journal").unwrap();
        let (active, owner) = Store::reserve(state, || "in-use".into()).unwrap();
        let mut choices = ["g", "in-use", "fresh"].into_iter();
        let (fresh, fresh_owner) =
            Store::reserve(state, || choices.next().unwrap().to_string()).unwrap();
        assert_eq!(fresh.id(), "fresh");
        assert!(fresh.lock().unwrap().is_none());
        assert!(active.lock().unwrap().is_none());
        assert!(Store::cut_off(state).is_empty());
        assert_eq!(
            fs::read_to_string(paused.journal()).unwrap(),
            "existing journal"
        );
        assert!(!paused.owner().exists());
        let error = Store::reserve(state, || "g".into()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(
            fs::read_to_string(paused.journal()).unwrap(),
            "existing journal"
        );
        drop((fresh_owner, owner));
        fs::remove_dir_all(state).unwrap();
    }

    #[test]
    fn concurrent_drafts_with_the_same_first_choice_get_distinct_folders() {
        const WRITERS: usize = 8;
        let state = std::env::temp_dir().join(format!("aixlarity-drafts-{}", uuid::Uuid::new_v4()));
        let start = std::sync::Barrier::new(WRITERS);
        let claims: Vec<_> = std::thread::scope(|scope| {
            let runners: Vec<_> = (0..WRITERS)
                .map(|number| {
                    let (start, state) = (&start, &state);
                    scope.spawn(move || {
                        start.wait();
                        let mut options =
                            ["goal-aaaa".to_string(), format!("goal-{number:04}")].into_iter();
                        Store::reserve(state, || options.next().unwrap()).unwrap()
                    })
                })
                .collect();
            runners.into_iter().map(|r| r.join().unwrap()).collect()
        });
        let names: std::collections::HashSet<_> = claims.iter().map(|(s, _)| s.id()).collect();
        assert_eq!(names.len(), WRITERS);
        assert!(names.contains("goal-aaaa"));
        assert!(Store::cut_off(&state).is_empty());
        drop(claims);
        fs::remove_dir_all(state).unwrap();
    }

    #[test]
    fn unexpected_journal_types_are_not_abandoned_drafts() {
        let goal = store();
        let state = goal.dir.parent().unwrap().parent().unwrap();
        fs::create_dir(goal.journal()).unwrap();
        assert!(Store::cut_off(state).is_empty());
        assert!(!goal.owner().exists());
        fs::remove_dir_all(state).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn cleanup_does_not_claim_a_link_to_another_folder() {
        let state = std::env::temp_dir().join(format!("aixlarity-links-{}", uuid::Uuid::new_v4()));
        let other = state.join("other");
        fs::create_dir_all(&other).unwrap();
        fs::create_dir_all(state.join("goals")).unwrap();
        std::os::unix::fs::symlink(&other, state.join("goals/linked")).unwrap();
        assert!(Store::cut_off(&state).is_empty());
        assert!(other.read_dir().unwrap().next().is_none());
        fs::remove_dir_all(state).unwrap();
    }

    #[test]
    fn reading_idle_goals_neither_creates_locks_nor_trusts_stale_owner_files() {
        let goal = store();
        for _ in 0..3 {
            assert!(!goal.is_running());
        }
        assert!(!goal.dir.join("lock").exists());
        fs::write(goal.owner(), "0").unwrap();
        assert!(!goal.is_running());
        assert!(!goal.owner().exists());
        let lock = goal.lock().unwrap().unwrap();
        assert!(goal.is_running());
        drop(lock);
        assert!(!goal.is_running());
        fs::remove_dir_all(goal.dir.parent().unwrap().parent().unwrap()).unwrap();
    }

    #[test]
    fn only_one_process_runs_a_goal() {
        let store = store();
        let lock = store.lock().unwrap();
        assert!(lock.is_some());
        assert!(store.is_running());
        assert!(store.lock().unwrap().is_none());
        drop(lock);
        assert!(!store.is_running());
        fs::remove_dir_all(store.dir.parent().unwrap().parent().unwrap()).unwrap();
    }

    #[test]
    fn commands_arrive_in_order_and_stay_until_forgotten() {
        use crate::goals::journal::Mode;
        let store = store();
        assert!(store.commands().unwrap().is_empty());
        for mode in [Mode::Draining, Mode::Paused] {
            store.send(&Command::Mode { mode }).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        let first = store.commands().unwrap();
        assert_eq!(first, store.commands().unwrap(), "reading takes nothing");
        assert_eq!(
            first[0].1,
            Command::Mode {
                mode: Mode::Draining
            }
        );
        store.forget(&first[0].0).unwrap();
        assert_eq!(store.commands().unwrap().len(), 1);
        fs::remove_dir_all(store.dir.parent().unwrap().parent().unwrap()).unwrap();
    }

    #[test]
    fn reads_the_age_of_a_process() {
        assert_eq!(parse_age("00:07"), Some(7));
        assert_eq!(parse_age("01:02:03"), Some(3_723));
        assert_eq!(parse_age("2-00:00:01"), Some(172_801));
        assert_eq!(parse_age(""), None);
    }

    #[tokio::test]
    async fn removes_locks_of_git_commands_that_were_cut_off() {
        let store = store();
        fs::create_dir_all(store.checks()).unwrap();
        let (stale, index) = (
            store.checks().join("merge.index.lock"),
            store.checks().join("merge.index"),
        );
        fs::write(&stale, "").unwrap();
        fs::write(&index, "").unwrap();
        store.clear_git_locks().await.unwrap();
        assert!(!stale.exists() && index.exists());
        fs::remove_dir_all(store.dir.parent().unwrap().parent().unwrap()).unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn clears_away_orphans_but_not_a_stranger_with_the_same_number() {
        use crate::goals::process::Group;
        let store = store();
        let sleeper = || {
            let mut command = std::process::Command::new("sleep");
            command.arg("300");
            Group::spawn(command).unwrap()
        };
        let mut orphan = sleeper();
        let stranger = sleeper();
        let running = store.running();
        std::mem::forget(running.note(orphan.id()));
        std::mem::forget(running.note(stranger.id()));
        // Pretend the number was noted an hour ago and has been reused since.
        let old = now_ms() - 3_600_000;
        fs::write(running.dir.join(stranger.id().to_string()), old.to_string()).unwrap();

        assert_eq!(running.clear_orphans().await.unwrap(), 1);
        assert!(!orphan.child.wait().await.unwrap().success());
        assert!(started_at(stranger.id()).await.is_some());
        assert_eq!(running.clear_orphans().await.unwrap(), 0);
        fs::remove_dir_all(store.dir.parent().unwrap().parent().unwrap()).unwrap();
    }
}
