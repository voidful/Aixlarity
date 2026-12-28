//! From the goal into the user's project, and back out again.
//!
//! Until this point nothing in the project has changed. The user may have kept
//! working in the meantime, so the result is merged into the project as it is
//! now. Taking it back is the same merge in the other direction, which is why
//! it also works after further edits.

use std::fs;
use std::io;
use std::path::Path;

use super::board::Board;
use super::journal::{Event, Journal};
use super::repo::{beside, failed, Change, Hub, Merge, Pin, Project};
use super::store::{Lock, Store};

/// Local History keeps the last 500 changes of a project. A larger result would
/// push out the user's own; `undo` covers it completely anyway.
const LOCAL_HISTORY: usize = 100;

/// Called with every file right before it changes, for Local History.
pub type Remember<'a> = &'a (dyn Fn(&Path) -> io::Result<()> + Sync);

/// Write the integrated result into the project. Nothing is committed: that
/// stays the user's decision. Returns the number of files.
pub async fn accept(
    store: &Store,
    project: &Project,
    partial: bool,
    remember: Remember<'_>,
) -> io::Result<usize> {
    accept_at(store, project, partial, None, remember).await
}

pub(super) async fn accept_at(
    store: &Store,
    project: &Project,
    partial: bool,
    revision: Option<&str>,
    remember: Remember<'_>,
) -> io::Result<usize> {
    let mut desk = Desk::for_result(store, revision).await?;
    if desk.board.accepted.is_some() {
        return Err(failed("this result is already in your project"));
    }
    if !desk.board.is_done() && !partial {
        return Err(failed(
            "not every ticket is integrated yet; accept with --partial to take what is there",
        ));
    }
    let (base, head) = (desk.board.base.clone(), desk.board.head.clone());
    let step = desk.prepare(project, &base, &head).await?;
    desk.record(Event::Accepted {
        before: step.before.clone(),
        after: step.after.clone(),
        files: step.changes.len(),
    })?;
    if let Err(error) = desk.write(project, &step, remember) {
        // Half a result is worse than none.
        let undone = desk.take_back(project, remember).await;
        return Err(failed(match undone {
            Ok(_) => format!("{error}. Your project is as it was."),
            Err(second) => {
                format!("{error}. Some files were written; run 'goal undo' ({second})")
            }
        }));
    }
    Ok(step.changes.len())
}

/// Take the result back out, keeping everything the user changed since.
pub async fn undo(store: &Store, project: &Project, remember: Remember<'_>) -> io::Result<usize> {
    Desk::open(store).await?.take_back(project, remember).await
}

/// An earlier accept was cut off, so only part of the files may be there.
pub fn was_interrupted(store: &Store) -> bool {
    marker(store).exists() && !store.is_running()
}

fn marker(store: &Store) -> std::path::PathBuf {
    store.dir.join("writing")
}

/// The goal, while nobody else works on it.
pub(super) struct Desk<'a> {
    store: &'a Store,
    journal: Journal,
    pub board: Board,
    pub hub: Hub,
    _lock: Lock,
}

struct Prepared {
    before: String,
    after: String,
    changes: Vec<Change>,
}

impl<'a> Desk<'a> {
    /// A view can go out of date while waiting for the runner to give up
    /// the lock. Compare after replay, before changing files or publishing.
    pub async fn for_result(store: &'a Store, revision: Option<&str>) -> io::Result<Self> {
        let desk = Self::open(store).await?;
        if revision.is_some_and(|expected| expected != desk.board.head) {
            return Err(failed("The result changed. Nothing was applied or sent. Review the latest changes and try again."));
        }
        Ok(desk)
    }

    pub async fn open(store: &'a Store) -> io::Result<Self> {
        let lock = store
            .lock_patiently()
            .await?
            .ok_or_else(|| failed("the goal is still running; pause or stop it first"))?;
        let (journal, records) = Journal::open(&store.journal())?;
        let board = Board::replay(&records).map_err(failed)?;
        store.clear_git_locks().await?;
        Ok(Self {
            store,
            journal,
            hub: Hub::open(store.hub()),
            board,
            _lock: lock,
        })
    }

    pub fn record(&mut self, event: Event) -> io::Result<()> {
        let record = self.journal.draft(event);
        self.board.apply(&record).map_err(failed)?;
        self.journal.write(&record)
    }

    async fn take_back(&mut self, project: &Project, remember: Remember<'_>) -> io::Result<usize> {
        let Some(accepted) = self.board.accepted.clone() else {
            return Err(failed("this result is not in your project"));
        };
        let step = self
            .prepare(project, &accepted.after, &accepted.before)
            .await?;
        self.write(project, &step, remember)?;
        let files = step.changes.len();
        self.record(Event::Undone { files })?;
        Ok(files)
    }

    /// Merge `from`..`to` into the project as it is now, and lay out the files.
    async fn prepare(&self, project: &Project, from: &str, to: &str) -> io::Result<Prepared> {
        let now = self.hub.snapshot(project).await?;
        let parent = now.parent.as_deref();
        let before = self
            .hub
            .commit(&now.tree, parent, "Project before\n")
            .await?;
        let tree = match self.hub.merge(from, &before, to).await? {
            Merge::Clean { tree } => tree,
            Merge::Conflict { files } => {
                return Err(failed(format!(
                    "you changed the same places in these files, so nothing was written:\n{}",
                    files.join("\n")
                )))
            }
        };
        let changes = self.hub.changes(&before, &tree).await?;
        refuse_obstacles(&project.root, &changes)?;
        let after = self
            .hub
            .commit(&tree, Some(&before), "Project after\n")
            .await?;
        // `before` builds on the user's current commit, which must outlive a
        // rebase and git's cleanup for as long as "undo" is on offer.
        if let Some(parent) = parent {
            let goal = &self.board.goal;
            self.hub.pin(project, goal, Pin::Accept, parent).await?;
        }

        let staging = self.staging();
        if staging.exists() {
            fs::remove_dir_all(&staging)?;
        }
        let written: Vec<String> = changes
            .iter()
            .filter(|change| !change.is_deleted())
            .map(|change| change.path.clone())
            .collect();
        self.hub.export(&tree, &written, &staging).await?;
        refuse_pointers(&staging, &written)?;

        // Laying out thousands of files takes a moment, and someone may be typing.
        if self.hub.snapshot(project).await?.tree != now.tree {
            return Err(failed(
                "your project changed just now, so nothing was written; try again",
            ));
        }
        Ok(Prepared {
            before,
            after,
            changes,
        })
    }

    fn staging(&self) -> std::path::PathBuf {
        self.store.dir.join("accept")
    }

    fn write(&self, project: &Project, step: &Prepared, remember: Remember<'_>) -> io::Result<()> {
        let few = step.changes.len() <= LOCAL_HISTORY;
        for change in step.changes.iter().filter(|_| few) {
            remember(&project.root.join(&change.path))?;
        }
        fs::write(marker(self.store), "")?;
        // Deletions first: a file may have made room for a folder of its name.
        for change in step.changes.iter().filter(|change| change.is_deleted()) {
            remove(&project.root, &change.path)?;
        }
        let staging = self.staging();
        for change in step.changes.iter().filter(|change| !change.is_deleted()) {
            let same_mode = change.old_mode == change.new_mode;
            let target = project.root.join(&change.path);
            place(&staging.join(&change.path), &target, same_mode)
                .map_err(|error| failed(format!("{}: {error}", change.path)))?;
        }
        let _ = fs::remove_dir_all(staging);
        fs::remove_file(marker(self.store))
    }
}

/// Files that are there but that git does not know about, such as an ignored
/// `.env`, would be lost without a trace.
fn refuse_obstacles(root: &Path, changes: &[Change]) -> io::Result<()> {
    let removed: Vec<&str> = changes
        .iter()
        .filter(|change| change.is_deleted())
        .map(|change| change.path.as_str())
        .collect();
    let mut problems = Vec::new();
    for change in changes {
        let path = &change.path;
        if change.old_mode == "160000" || change.new_mode == "160000" {
            problems.push(format!("{path} is a submodule"));
            continue;
        }
        if change.is_added() && fs::symlink_metadata(root.join(path)).is_ok() {
            problems.push(format!(
                "{path} exists already, but is ignored or was left out"
            ));
        }
        let folders = path.match_indices('/').map(|(end, _)| &path[..end]);
        for folder in folders.filter(|folder| !removed.contains(folder)) {
            match fs::symlink_metadata(root.join(folder)) {
                Ok(kind) if !kind.is_dir() => {
                    problems.push(format!("{folder} is not a normal folder"));
                    break;
                }
                _ => {}
            }
        }
    }
    problems.dedup();
    if problems.is_empty() {
        return Ok(());
    }
    Err(failed(format!(
        "nothing was written, because:\n{}",
        problems.join("\n")
    )))
}

/// Agents work with Git LFS pointers. Writing one over the real file would look
/// like data loss.
fn refuse_pointers(staging: &Path, files: &[String]) -> io::Result<()> {
    for file in files {
        let path = staging.join(file);
        let small =
            fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file() && meta.len() < 1024);
        if small && fs::read(&path)?.starts_with(b"version https://git-lfs") {
            return Err(failed(format!(
                "{file} is stored with Git LFS and cannot be written; nothing was changed"
            )));
        }
    }
    Ok(())
}

fn place(staged: &Path, target: &Path, keep_permissions: bool) -> io::Result<()> {
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder)?;
    }
    let is_file = fs::symlink_metadata(staged)?.is_file();
    if keep_permissions && is_file {
        if let Ok(old) = fs::metadata(target) {
            fs::set_permissions(staged, old.permissions())?;
        }
    }
    // Moving needs no extra space and never leaves half a file.
    match fs::rename(staged, target) {
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices && is_file => {
            let temporary = beside(target, "aixlarity-new");
            fs::copy(staged, &temporary)?;
            fs::rename(temporary, target)
        }
        result => result,
    }
}

fn remove(root: &Path, path: &str) -> io::Result<()> {
    let target = root.join(path);
    match fs::remove_file(&target) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            return Err(failed(format!("{path}: {error}")))
        }
        _ => {}
    }
    // Like git, leave no empty folders behind. Stops at the first with content.
    let mut folder = target.parent();
    while let Some(empty) = folder.filter(|folder| *folder != root) {
        if fs::remove_dir(empty).is_err() {
            break;
        }
        folder = empty.parent();
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::goals::commands::Command;
    use crate::goals::engine::create;
    use crate::goals::repo::tests::{sample, user_git, Sample};
    use crate::goals::spec::GoalSpec;
    use std::sync::Mutex;

    pub async fn finished(instructions: &str) -> (Sample, Store) {
        use crate::goals::{engine, fake::FakeExecutor, journal::Mode, sandbox::Sandbox};
        let goal = serde_json::json!({
            "title": "Goal", "executor": "fake",
            "tickets": [{
                "id": "a", "title": "A", "instructions": instructions,
                "mandate": {"write": ["**"], "unlock": ["tests/**"]},
                "checks": [{"name": "ok", "run": "true"}],
            }],
        });
        let sample = sample().await;
        let spec = GoalSpec::parse(&goal.to_string()).unwrap();
        let store = create(&sample.root.join("state"), &sample.project, spec)
            .await
            .unwrap();
        let mode = Mode::Running;
        store.send(&Command::Mode { mode }).unwrap();
        let agent = std::sync::Arc::new(FakeExecutor);
        let mut engine = engine::Engine::open(store.clone(), agent, Sandbox::Off)
            .await
            .unwrap();
        assert_eq!(engine.run().await.unwrap(), engine::Outcome::Done);
        (sample, store)
    }

    fn nothing(_: &Path) -> io::Result<()> {
        Ok(())
    }

    fn read(sample: &Sample, path: &str) -> String {
        fs::read_to_string(sample.project.root.join(path)).unwrap_or_else(|_| "missing".into())
    }

    #[tokio::test]
    async fn accept_and_undo_leave_the_users_later_work_alone() {
        let script = "write new/deep/file.txt hi\nremove tests/t.txt\nappend src/a.txt four";
        let (sample, store) = finished(script).await;
        let root = &sample.project.root;
        let status = user_git(root, &["status", "--porcelain"]);
        // The user went on working while the goal ran.
        fs::write(root.join("src/a.txt"), "ONE\nTWO\nthree\n").unwrap();
        fs::write(root.join("later.txt"), "mine").unwrap();

        let seen = Mutex::new(Vec::new());
        let remember = |path: &Path| {
            let name = path.strip_prefix(&sample.project.root).unwrap();
            seen.lock().unwrap().push(name.to_path_buf());
            Ok(())
        };
        assert_eq!(
            accept(&store, &sample.project, false, &remember)
                .await
                .unwrap(),
            3
        );
        assert_eq!(seen.lock().unwrap().len(), 3);
        assert_eq!(read(&sample, "src/a.txt"), "ONE\nTWO\nthree\nfour\n");
        assert_eq!(read(&sample, "new/deep/file.txt"), "hi\n");
        assert_eq!(read(&sample, "tests/t.txt"), "missing");
        assert_eq!(user_git(root, &["log", "--oneline"]).lines().count(), 1);
        assert_eq!(user_git(root, &["diff", "--cached", "--name-only"]), "");
        let twice = accept(&store, &sample.project, false, &nothing).await;
        assert!(twice.unwrap_err().to_string().contains("already"));

        fs::write(root.join("new/deep/mine.txt"), "also mine").unwrap();
        assert_eq!(undo(&store, &sample.project, &nothing).await.unwrap(), 3);
        assert_eq!(read(&sample, "src/a.txt"), "ONE\nTWO\nthree\n");
        assert_eq!(read(&sample, "tests/t.txt"), "expect two\n");
        assert_eq!(read(&sample, "new/deep/file.txt"), "missing");
        assert_eq!(read(&sample, "new/deep/mine.txt"), "also mine");
        assert_eq!(read(&sample, "later.txt"), "mine");
        assert_eq!(read(&sample, ".env"), "TOKEN=x\n");
        assert!(!was_interrupted(&store));
        // Back to where it was, apart from the user's own new files.
        fs::remove_file(root.join("later.txt")).unwrap();
        fs::remove_dir_all(root.join("new")).unwrap();
        assert_eq!(user_git(root, &["status", "--porcelain"]), status);
        // And it can go in again.
        assert_eq!(
            accept(&store, &sample.project, false, &nothing)
                .await
                .unwrap(),
            3
        );
    }

    #[tokio::test]
    async fn writes_nothing_when_something_is_in_the_way() {
        let (sample, store) = finished("write src/a.txt all new\nwrite build2/x 1").await;
        let root = &sample.project.root;
        fs::write(root.join("src/a.txt"), "completely different\n").unwrap();
        let error = accept(&store, &sample.project, false, &nothing).await;
        let error = error.unwrap_err().to_string();
        assert!(
            error.contains("same places") && error.contains("src/a.txt"),
            "{error}"
        );
        assert!(!root.join("build2").exists());

        // An ignored file has no other copy anywhere.
        fs::write(root.join("src/a.txt"), "one\nTWO\nthree\n").unwrap();
        fs::write(root.join(".gitignore"), "build/\nbuild2\n").unwrap();
        fs::create_dir(root.join("build2")).unwrap();
        fs::write(root.join("build2/x"), "precious").unwrap();
        let error = accept(&store, &sample.project, false, &nothing).await;
        assert!(error.unwrap_err().to_string().contains("build2/x exists"));
        assert_eq!(read(&sample, "build2/x"), "precious");
        assert_eq!(read(&sample, "src/a.txt"), "one\nTWO\nthree\n");

        #[cfg(unix)]
        {
            fs::remove_dir_all(root.join("build2")).unwrap();
            let elsewhere = sample.root.join("elsewhere");
            fs::create_dir(&elsewhere).unwrap();
            std::os::unix::fs::symlink(&elsewhere, root.join("build2")).unwrap();
            let error = accept(&store, &sample.project, false, &nothing).await;
            assert!(error
                .unwrap_err()
                .to_string()
                .contains("not a normal folder"));
            assert_eq!(fs::read_dir(elsewhere).unwrap().count(), 0);
        }
    }

    #[tokio::test]
    async fn a_failure_half_way_puts_everything_back() {
        let (sample, store) = finished("write a/one 1\nwrite z/two 2\nwrite src/a.txt x").await;
        let root = sample.project.root.clone();
        // Local History is asked first; use the last question to block a folder
        // after all checks have passed.
        let block = |path: &Path| {
            if path.ends_with("z/two") {
                fs::write(path.parent().unwrap(), "a file where a folder should be")?;
            }
            Ok(())
        };
        let error = accept(&store, &sample.project, false, &block).await;
        let error = error.unwrap_err().to_string();
        assert!(error.contains("Your project is as it was"), "{error}");
        assert_eq!(read(&sample, "src/a.txt"), "one\nTWO\nthree\n");
        assert_eq!(read(&sample, "a/one"), "missing");
        fs::remove_file(root.join("z")).unwrap();
        assert_eq!(
            accept(&store, &sample.project, false, &nothing)
                .await
                .unwrap(),
            3
        );
    }
}
