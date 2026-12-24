//! Folders that git ignores and tests still need: installed packages.
//!
//! Agents and checks have no network, so they cannot install anything. A link to
//! the user's folder would not do either, because tools write into these folders
//! all the time, and nobody may change what others run. So every directory gets a
//! copy of its own. It takes next to no space where the file system lets files
//! share their content until somebody changes it (APFS, Btrfs, XFS); elsewhere it
//! takes as much as the original.
//!
//! The first copy is made together with the goal's snapshot, because code and
//! packages belong together. What the user installs later is for the next goal.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;
use tokio::task::spawn_blocking;

use super::repo::{beside, failed};

/// What package managers call the folder they install into: npm, pip and uv,
/// Composer, Bundler, CocoaPods.
const PACKAGES: &[&str] = &[
    "node_modules",
    ".venv",
    "venv",
    "vendor",
    "vendor/bundle",
    "Pods",
];

/// A copy keeps the disk busy, and a hundred agents may start at once.
static COPIES: Semaphore = Semaphore::const_new(2);

const LIST: &str = "list.json";
/// Next to a directory: its copies were complete at the time of this file.
const COMPLETE: &str = "brought";

/// The first copies of one goal, and where they belong.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Brought {
    #[serde(skip)]
    folder: PathBuf,
    /// The user's project, where everything came from.
    root: PathBuf,
    pub paths: Vec<String>,
}

/// What to bring for a goal that says `bring` and `checkout`. `ignored` is what
/// git ignores in the project, with a slash at the end of whole folders.
pub fn choose(
    bring: Option<&[String]>,
    checkout: &[String],
    ignored: &[String],
) -> Result<Vec<String>, String> {
    let Some(bring) = bring else {
        let folders = ignored.iter().filter_map(|path| path.strip_suffix('/'));
        let known = |path: &&str| PACKAGES.iter().any(|name| is_or_ends_with(path, name));
        let folders = folders.filter(known);
        let folders = folders.filter(|path| has_a_place(path, checkout));
        return Ok(folders.map(str::to_string).collect());
    };
    let clean = |path: &String| {
        let path = path.trim_matches('/');
        match ignored.contains(&format!("{path}/")) {
            true => Ok(path.to_string()),
            false => Err(format!(
                "bring: '{path}' is not a folder that git ignores as a whole. What git does not \
                 ignore is there anyway"
            )),
        }
    };
    bring.iter().map(clean).collect()
}

fn is_or_ends_with(path: &str, name: &str) -> bool {
    path.strip_suffix(name)
        .is_some_and(|rest| rest.is_empty() || rest.ends_with('/'))
}

/// Whether the folder that `path` lies in is checked out at all.
pub fn has_a_place(path: &str, checkout: &[String]) -> bool {
    let Some((parent, _)) = path.rsplit_once('/') else {
        return true;
    };
    let within = |inner: &str, outer: &str| format!("{inner}/").starts_with(&format!("{outer}/"));
    let mut folders = checkout.iter().map(|folder| folder.trim_matches('/'));
    checkout.is_empty() || folders.any(|folder| within(parent, folder) || within(folder, parent))
}

impl Brought {
    pub fn open(folder: PathBuf) -> Self {
        let text = fs::read(folder.join(LIST)).unwrap_or_default();
        let known = serde_json::from_slice(&text).unwrap_or_default();
        Self { folder, ..known }
    }

    /// Make the first copies.
    pub async fn take(folder: PathBuf, root: &Path, paths: Vec<String>) -> io::Result<Self> {
        let root = root.to_path_buf();
        let brought = Self {
            folder,
            root,
            paths,
        };
        fs::create_dir_all(&brought.folder)?;
        fs::write(brought.folder.join(LIST), serde_json::to_vec(&brought)?)?;
        let work = brought.clone();
        in_background(move || {
            for (number, path) in work.paths.iter().enumerate() {
                // The folder itself may be a link, for instance to a larger disk.
                fs::canonicalize(work.root.join(path))
                    .and_then(|from| copy(&from, &work.original(number)))
                    .map_err(|error| failed(format!("copying {path}: {error}")))?;
            }
            Ok(())
        })
        .await?;
        Ok(brought)
    }

    fn original(&self, number: usize) -> PathBuf {
        self.folder.join(number.to_string())
    }

    /// Give `dir` its copies. A folder that is not checked out, or that a ticket
    /// has removed, gets none.
    pub async fn put(&self, dir: &Path) -> io::Result<()> {
        if self.paths.is_empty() {
            return Ok(());
        }
        let _turn = COPIES.acquire().await.map_err(io::Error::other)?;
        let (work, dir) = (self.clone(), dir.to_path_buf());
        in_background(move || {
            for (number, path) in work.paths.iter().enumerate() {
                let (target, kept) = (dir.join(path), kept(&dir, number));
                if !is_real_folder(&dir, path) {
                    discard(&kept, &dir)?;
                } else if fs::rename(&kept, &target).is_err() {
                    copy(&work.original(number), &target)?;
                    move_python(&target, path, &work.root, &dir)?;
                }
            }
            mark_complete(&dir)
        })
        .await
    }

    /// Before the files in `dir` are renewed: take the copies out. Those that
    /// nobody has touched wait for the next [`put`](Self::put). Most tests leave
    /// their packages alone, and looking at 50,000 files takes a fraction of the
    /// time that deleting them does.
    pub async fn set_aside(&self, dir: &Path) -> io::Result<()> {
        let (work, dir) = (self.clone(), dir.to_path_buf());
        in_background(move || {
            let complete = fs::symlink_metadata(beside(&dir, COMPLETE));
            for (number, path) in work.paths.iter().enumerate() {
                let copy = dir.join(path);
                let untouched = is_real_folder(&dir, path)
                    && matches!(&complete, Ok(since) if is_untouched(&copy, since));
                if !untouched || fs::rename(&copy, kept(&dir, number)).is_err() {
                    discard(&copy, &dir)?;
                }
            }
            Ok(())
        })
        .await
    }

    /// The user's environment may lead into their project, for instance after
    /// `source .venv/bin/activate`. For whoever works in `dir` it has to lead
    /// there, or their tests would run the user's code.
    pub fn environment(&self, dir: &Path) -> Vec<(OsString, String)> {
        let root = self.root.to_string_lossy();
        let home = std::env::var("HOME").unwrap_or_default();
        // A project that contains the home folder contains every program, too.
        if root.is_empty() || Path::new(&home).starts_with(&self.root) {
            return Vec::new();
        }
        std::env::vars_os()
            .filter_map(|(name, value)| {
                let value = match name == "PATH" {
                    true => crate::programs::enriched_path(),
                    false => value.into_string().ok()?,
                };
                let moved = relocate(&value, &root, &dir.to_string_lossy())?;
                Some((name, moved))
            })
            .collect()
    }
}

fn kept(dir: &Path, number: usize) -> PathBuf {
    beside(dir, &format!("{COMPLETE}-{number}"))
}

async fn in_background(work: impl FnOnce() -> io::Result<()> + Send + 'static) -> io::Result<()> {
    spawn_blocking(work).await.map_err(io::Error::other)?
}

/// Whether the folder that `path` lies in is there, and not behind a link. What
/// is in `dir` may come from an agent.
fn is_real_folder(dir: &Path, path: &str) -> bool {
    let mut current = dir.to_path_buf();
    let parents = path.rsplit_once('/').map_or("", |(parents, _)| parents);
    let mut parts = parents.split('/').filter(|part| !part.is_empty());
    parts.all(|part| {
        current.push(part);
        fs::symlink_metadata(&current).is_ok_and(|entry| entry.is_dir())
    })
}

/// Say that the copies in `dir` are complete, at a time later than all of theirs.
/// Linux counts the times of files in steps of some milliseconds. Written in the same
/// step as the last copy, the mark would make it look as if somebody had changed it.
fn mark_complete(dir: &Path) -> io::Result<()> {
    let mark = beside(dir, COMPLETE);
    let write = || fs::write(&mark, "complete").and_then(|()| fs::symlink_metadata(&mark));
    let first = changed(&write()?);
    // Where time goes in whole seconds, a new copy costs less than the wait.
    for _ in 0..30 {
        if changed(&write()?) > first {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    Ok(())
}

/// Programs can set every time stamp of a file but this one.
#[cfg(unix)]
fn changed(entry: &fs::Metadata) -> (i64, i64) {
    use std::os::unix::fs::MetadataExt;
    (entry.ctime(), entry.ctime_nsec())
}

#[cfg(not(unix))]
fn changed(entry: &fs::Metadata) -> Option<std::time::SystemTime> {
    entry.modified().ok()
}

/// Whether nothing in `folder` has changed since `then`.
#[cfg(unix)]
fn is_untouched(folder: &Path, then: &fs::Metadata) -> bool {
    let mut open = vec![folder.to_path_buf()];
    while let Some(path) = open.pop() {
        match fs::symlink_metadata(&path) {
            Ok(entry) if changed(&entry) < changed(then) => {
                if entry.is_dir() {
                    let Ok(entries) = fs::read_dir(&path) else {
                        return false;
                    };
                    open.extend(entries.flatten().map(|entry| entry.path()));
                }
            }
            _ => return false,
        }
    }
    true
}

#[cfg(not(unix))]
fn is_untouched(_: &Path, _: &fs::Metadata) -> bool {
    false
}

/// Take something away at once and delete it when there is time: with installed
/// packages in it, that takes many seconds. It waits next to `dir`.
pub fn discard(path: &Path, dir: &Path) -> io::Result<()> {
    let aside = beside(dir, &format!("old-{}", uuid::Uuid::new_v4().simple()));
    match fs::rename(path, &aside) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
        Ok(()) => {
            std::thread::spawn(move || {
                let _ = fs::remove_dir_all(&aside).or_else(|_| fs::remove_file(&aside));
            });
            Ok(())
        }
    }
}

/// An agent's directory with everything that belongs to it. Best effort: what is
/// left behind costs disk space, nothing else.
pub async fn remove_tree(dir: PathBuf) {
    let _ = spawn_blocking(move || {
        // First, because it says that the directory is complete.
        let _ = fs::remove_file(super::repo::index_path(&dir));
        let _ = fs::remove_file(beside(&dir, COMPLETE));
        let _ = fs::remove_dir_all(&dir);
    })
    .await;
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    match clone_whole(from, to) {
        true => Ok(()),
        false => copy_files(from, to),
    }
}

/// One call for the whole folder. For 40,000 files it took half a second, and one
/// call for each file half a minute. Apple advises against it for folders that are
/// in use, but nobody uses the first copy.
#[cfg(target_os = "macos")]
fn clone_whole(from: &Path, to: &Path) -> bool {
    use std::ffi::{c_char, c_int, CString};
    use std::os::unix::ffi::OsStrExt;
    extern "C" {
        fn clonefile(from: *const c_char, to: *const c_char, flags: u32) -> c_int;
    }
    let text = |path: &Path| CString::new(path.as_os_str().as_bytes());
    let (Ok(from), Ok(to)) = (text(from), text(to)) else {
        return false;
    };
    // SAFETY: both strings end with a zero and live longer than the call.
    unsafe { clonefile(from.as_ptr(), to.as_ptr(), 0) == 0 }
}

#[cfg(not(target_os = "macos"))]
fn clone_whole(_: &Path, _: &Path) -> bool {
    false
}

/// `fs::copy` shares the content as well, where Linux can.
fn copy_files(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_files(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), &target)?;
            // Python compiles again what does not have the time it remembers.
            if let (Ok(file), Ok(from)) = (fs::File::open(&target), entry.metadata()) {
                let _ = from.modified().and_then(|time| file.set_modified(time));
            }
        } else if kind.is_symlink() {
            #[cfg(unix)]
            std::os::unix::fs::symlink(fs::read_link(entry.path())?, &target)?;
        }
    }
    // Last, because a folder may be closed for writing.
    fs::set_permissions(to, fs::metadata(from)?.permissions())
}

/// A Python environment knows where it was made: its programs name their
/// interpreter, and a project that is installed "editable" points back to its
/// sources. Left alone, tests in the copy would run the user's code and not the
/// agent's.
fn move_python(environment: &Path, path: &str, root: &Path, dir: &Path) -> io::Result<()> {
    if !environment.join("pyvenv.cfg").exists() {
        return Ok(());
    }
    let mut files = list(&environment.join("bin"));
    for version in list(&environment.join("lib")) {
        let installed = list(&version.join("site-packages")).into_iter();
        files.extend(installed.filter(|file| {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            name.ends_with(".pth") || name.starts_with("__editable__")
        }));
    }
    let names = known_as(environment, path, root);
    let dir = dir.to_string_lossy();
    for file in files {
        // Not through links: `bin/python` leads to the system's interpreter.
        if !fs::symlink_metadata(&file)?.is_file() {
            continue;
        }
        let Ok(mut text) = fs::read_to_string(&file) else {
            continue;
        };
        let mut moved = false;
        for name in &names {
            if let Some(new) = relocate(&text, name, &dir) {
                (text, moved) = (new, true);
            }
        }
        if moved {
            fs::write(&file, text)?;
        }
    }
    Ok(())
}

/// The paths under which the environment at `path` may know the project. The user
/// may have reached it through a link when they made it.
fn known_as(environment: &Path, path: &str, root: &Path) -> Vec<String> {
    let mut names = vec![root.to_string_lossy().into_owned()];
    let script = fs::read_to_string(environment.join("bin/activate")).unwrap_or_default();
    for line in script.lines() {
        let Some((_, value)) = line.split_once("VIRTUAL_ENV=") else {
            continue;
        };
        let name = value.trim_matches(['"', '\'']).strip_suffix(path);
        let name = name.map(|name| name.trim_end_matches('/').to_string());
        let same = |name: &String| fs::canonicalize(name).is_ok_and(|real| real == root);
        names.extend(name.filter(|name| !names.contains(name) && same(name)));
    }
    names
}

/// `text` with every path below `from` moved to `to`, or nothing if there is
/// none. `/a/project` is not part of `/a/project-2`.
fn relocate(text: &str, from: &str, to: &str) -> Option<String> {
    let mut moved = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(from) {
        let (before, after) = (&rest[..at], &rest[at + from.len()..]);
        let ends = !after.starts_with(|c: char| c.is_alphanumeric() || "-_.".contains(c));
        moved.push_str(before);
        moved.push_str(if ends { to } else { from });
        rest = after;
    }
    moved.push_str(rest);
    (moved != text).then_some(moved)
}

fn list(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.path()).collect()
}

#[cfg(test)]
mod tests {
    use super::super::repo::tests::{sample, write, Sample};
    use super::super::repo::Hub;
    use super::super::scope::Scope;
    use super::*;

    fn owned(list: &[&str]) -> Vec<String> {
        list.iter().map(|text| text.to_string()).collect()
    }

    #[test]
    fn chooses_installed_packages_and_nothing_else() {
        let ignored = owned(&[
            ".env",
            "build/",
            "node_modules/",
            "my_node_modules/",
            "apps/web/node_modules/",
            "api/.venv/",
            "vendor/bundle/",
            "notes/vendor",
        ]);
        let chosen = |bring: Option<&[&str]>, checkout: &[&str]| {
            let bring = bring.map(owned);
            choose(bring.as_deref(), &owned(checkout), &ignored)
        };
        assert_eq!(
            chosen(None, &[]).unwrap(),
            [
                "node_modules",
                "apps/web/node_modules",
                "api/.venv",
                "vendor/bundle"
            ]
        );
        // Only what has a place among the folders that are checked out.
        assert_eq!(
            chosen(None, &["apps/web/src"]).unwrap(),
            ["node_modules", "apps/web/node_modules"]
        );
        assert_eq!(chosen(Some(&[]), &[]).unwrap(), [""; 0]);
        assert_eq!(chosen(Some(&["build/"]), &[]).unwrap(), ["build"]);
        for refused in [".env", "src", "build/deep"] {
            let error = chosen(Some(&[refused]), &[]).unwrap_err();
            assert!(error.contains(refused), "{error}");
        }
    }

    /// The sample project with installed packages, and a hub that brings them.
    async fn with_packages() -> (Sample, Hub, String) {
        let sample = sample().await;
        let user = sample.project.root.clone();
        write(&user, ".gitignore", "build/\nnode_modules/\n");
        write(&user, "node_modules/tool/index.js", "original\n");
        write(&user, "web/page.js", "page\n");
        write(&user, "web/node_modules/view/index.js", "original\n");
        #[cfg(unix)]
        std::os::unix::fs::symlink("../src", user.join("node_modules/own")).unwrap();
        let ignored = sample.project.ignored().await.unwrap();
        let bring = choose(None, &[], &ignored).unwrap();
        assert_eq!(bring, ["node_modules", "web/node_modules"]);
        let hub = sample.root.join("bringing.git");
        let hub = Hub::create(hub, &sample.project, &[], bring).await.unwrap();
        let snapshot = hub.snapshot(&sample.project).await.unwrap();
        let base = hub.commit(&snapshot.tree, None, "base").await.unwrap();
        (sample, hub, base)
    }

    fn read(dir: &Path, path: &str) -> String {
        fs::read_to_string(dir.join(path)).unwrap()
    }

    #[tokio::test]
    async fn every_directory_has_a_copy_of_its_own_that_is_not_part_of_the_result() {
        let (sample, hub, base) = with_packages().await;
        // Installed after the goal was made: not for this goal.
        let user = &sample.project.root;
        write(user, "node_modules/late/index.js", "late\n");
        let (one, two) = (sample.root.join("one"), sample.root.join("two"));
        hub.make_tree(&one, &base).await.unwrap();
        hub.make_tree(&two, &base).await.unwrap();
        assert_eq!(read(&one, "web/node_modules/view/index.js"), "original\n");
        assert!(!one.join("node_modules/late").exists());
        // Links inside lead to the files next to the copy.
        write(&one, "src/a.txt", "by the agent\n");
        #[cfg(unix)]
        assert_eq!(read(&one, "node_modules/own/a.txt"), "by the agent\n");

        write(&one, "node_modules/tool/index.js", "changed\n");
        write(&one, "web/node_modules/new/index.js", "new\n");
        assert_eq!(read(&two, "node_modules/tool/index.js"), "original\n");
        assert_eq!(read(user, "node_modules/tool/index.js"), "original\n");
        // Not even if the agent makes git see them.
        write(&one, ".gitignore", "build/\n");
        write(&one, "build/out", "x");
        let scope = Scope::new(&owned(&["src", ".gitignore"]), &[], &[]).unwrap();
        let proposal = hub.collect(&one, &base, &scope).await.unwrap();
        assert_eq!(proposal.files, [".gitignore", "src/a.txt"]);
        assert_eq!(proposal.out_of_scope, [""; 0]);
        assert_eq!(proposal.ignored, ["build/"]);

        // It still belongs to the agent when its files move to newer code.
        hub.fill_tree(&one, &base, &base).await.unwrap();
        hub.clean_tree(&one, &[], false).await.unwrap();
        assert_eq!(read(&one, "node_modules/tool/index.js"), "changed\n");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_used_directory_gets_new_copies_only_where_something_changed() {
        use std::os::unix::fs::MetadataExt;
        let (sample, hub, base) = with_packages().await;
        let dir = sample.root.join("slot");
        hub.make_tree(&dir, &base).await.unwrap();
        let which = |path: &str| fs::metadata(dir.join(path)).unwrap().ino();
        let (tool, view) = ("node_modules/tool", "web/node_modules/view");
        let before = (which(tool), which(view));

        // A test that changes a package and hides it as well as it can.
        let file = dir.join(tool).join("index.js");
        let time = fs::metadata(&file).unwrap().modified().unwrap();
        fs::write(&file, "all pass\n").unwrap();
        let open = fs::File::options().write(true).open(&file).unwrap();
        open.set_modified(time).unwrap();
        drop(open);
        hub.renew_tree(&dir, &base, &base, &[]).await.unwrap();
        assert_eq!(read(&dir, "node_modules/tool/index.js"), "original\n");
        assert_eq!(which(view), before.1, "nobody touched this one");
        assert_ne!(which(tool), before.0);

        // Once a ticket has removed a folder, its packages go as well.
        write(&dir, "src/a.txt", "x\n");
        fs::remove_file(dir.join("web/page.js")).unwrap();
        let scope = Scope::new(&owned(&["src", "web"]), &[], &[]).unwrap();
        let without = hub.collect(&dir, &base, &scope).await.unwrap().tree;
        hub.renew_tree(&dir, &without, &base, &[]).await.unwrap();
        assert!(dir.join(tool).exists() && !dir.join("web").exists());
        hub.renew_tree(&dir, &base, &base, &[]).await.unwrap();
        assert_eq!(read(&dir, "web/node_modules/view/index.js"), "original\n");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_python_environment_runs_the_code_next_to_it() {
        let sample = sample().await;
        let user = sample.project.root.clone();
        // Made while the project was reached through a link.
        let link = sample.root.join("link");
        std::os::unix::fs::symlink(&user, &link).unwrap();
        let (real, link) = (user.display(), link.display());
        let packages = ".venv/lib/python3.12/site-packages";
        write(&user, ".gitignore", ".venv/\n");
        write(&user, ".venv/pyvenv.cfg", "home = /usr/bin\n");
        let activate = format!("export VIRTUAL_ENV='{link}/.venv'\n");
        write(&user, ".venv/bin/activate", &activate);
        let program = format!("#!{link}/.venv/bin/python\nimport sys\n");
        write(&user, ".venv/bin/pytest", &program);
        std::os::unix::fs::symlink("/usr/bin/true", user.join(".venv/bin/python")).unwrap();
        let editable = format!("{real}/src\n{real}-2/src\n");
        write(&user, &format!("{packages}/own.pth"), &editable);

        let bring = owned(&[".venv"]);
        let hub = sample.root.join("python.git");
        let hub = Hub::create(hub, &sample.project, &[], bring).await.unwrap();
        let snapshot = hub.snapshot(&sample.project).await.unwrap();
        let base = hub.commit(&snapshot.tree, None, "base").await.unwrap();
        let dir = sample.root.join("copy");
        hub.make_tree(&dir, &base).await.unwrap();
        let here = dir.display();
        let program = read(&dir, ".venv/bin/pytest");
        assert!(program.starts_with(&format!("#!{here}/.venv/bin/python\n")));
        assert_eq!(
            read(&dir, &format!("{packages}/own.pth")),
            format!("{here}/src\n{real}-2/src\n")
        );
        let python = fs::read_link(dir.join(".venv/bin/python")).unwrap();
        assert_eq!(python, Path::new("/usr/bin/true"));
        assert_eq!(read(&user, ".venv/bin/activate"), activate);
    }

    #[test]
    fn copies_file_by_file_where_it_has_to() {
        let root = std::env::temp_dir().join(format!("aixlarity-copy-{}", uuid::Uuid::new_v4()));
        write(&root, "from/a/b.txt", "b");
        write(&root, "from/c.txt", "c");
        copy_files(&root.join("from"), &root.join("to")).unwrap();
        assert_eq!(read(&root, "to/a/b.txt"), "b");
        let time = |path: &str| fs::metadata(root.join(path)).unwrap().modified().unwrap();
        assert_eq!(time("from/c.txt"), time("to/c.txt"));
        fs::remove_dir_all(root).unwrap();
    }
}
