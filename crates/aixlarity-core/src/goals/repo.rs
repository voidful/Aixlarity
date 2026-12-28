//! Git without touching the user's checkout.
//!
//! Every goal gets its own bare repository, the *hub*. It borrows the user's
//! objects through git's `alternates`, so creating it costs nothing, and
//! everything a goal produces stays inside it until the user accepts.
//!
//! Agents work in small clones of the hub rather than in `git worktree`
//! checkouts. A linked worktree shares the user's `.git`: an agent in it could
//! move the user's branches, and the editor lists every one of them.
//!
//! One rule keeps this safe: *our* git never reads a repository an agent could
//! write to. A planted `.git/config` can name a program to run. So every
//! command here uses the hub as its repository and an index file that lives
//! outside the agent's directory.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::LazyLock;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::sync::Semaphore;

use self::submodules::{links_in, Submodules};
use super::brought::{self, Brought};
use super::scope::{Scope, Verdict};
use crate::github::{silent_questions, Lent};

mod preview;
pub use preview::Preview;
mod submodules;

/// `merge-tree --merge-base` arrived in 2.40.
const MIN_GIT: (u32, u32) = (2, 40);
/// Git processes running at once. A hundred agents finishing together would
/// otherwise start hundreds of them, and macOS allows few open files.
static GIT_SLOTS: Semaphore = Semaphore::const_new(32);
/// Directories filled at once. They share one disk, so side by side they take as long
/// as in turn, but then every agent waits for the slowest. Seven copies of a project
/// of 216 MB took 47 seconds in a codespace with two cores, either way. Side by side
/// the first was ready after 39 of them, and two at a time after 4.
static FILLING: LazyLock<Semaphore> = LazyLock::new(|| {
    Semaphore::new(std::thread::available_parallelism().map_or(2, |cores| cores.get().max(2)))
});
/// Where the hub remembers which folders a directory gets, and the first copies
/// of those that git ignores.
const CHECKOUT: &str = "info/sparse-checkout";
const BROUGHT: &str = "brought";
const PROGRAMS: &str = "programs";
/// The file with rules for agents that most of them agree on, see agents.md.
const RULES: &str = "AGENTS.md";
/// Untracked files above this are more likely data than source.
const MAX_UNTRACKED_BYTES: u64 = 20 * 1024 * 1024;
/// The remote that exists only while a result is being sent; see `Project::push`.
const SENDS_TO: &str = "aixlarity-goal";

#[derive(Clone, Debug)]
pub struct Hub {
    git_dir: PathBuf,
    sparse: bool,
    brought: Brought,
    submodules: Submodules,
}

/// The project as it was, including work that is not committed yet.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub tree: String,
    pub parent: Option<String>,
    pub untracked: Vec<String>,
    pub left_out: Vec<String>,
    /// Submodules, by path and commit; see [`Hub::keep_submodules`].
    pub links: Vec<(String, String)>,
    /// Every `AGENTS.md`, the one for the whole project first.
    pub rules: Vec<String>,
}

/// What an agent's directory contains compared to where it started.
#[derive(Clone, Debug, Default)]
pub struct Proposal {
    /// Tree with only the changes the ticket was allowed to make.
    pub tree: String,
    pub files: Vec<String>,
    /// Protected files it changed; `tree` has the originals.
    pub restored: Vec<String>,
    pub out_of_scope: Vec<String>,
    pub ignored: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Merge {
    Clean { tree: String },
    Conflict { files: Vec<String> },
}

/// One line of `git diff-tree --raw`.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub path: String,
    pub old_mode: String,
    pub new_mode: String,
    pub old_id: String,
    pub new_id: String,
}

impl Change {
    pub fn is_deleted(&self) -> bool {
        self.new_mode == "000000"
    }

    pub fn is_added(&self) -> bool {
        self.old_mode == "000000"
    }
}

/// The user's current commit when the goal started, and when it was accepted.
#[derive(Clone, Copy, Debug)]
pub enum Pin {
    Start,
    Accept,
}

impl Pin {
    fn reference(self, goal: &str) -> String {
        let name = match self {
            Self::Start => "start",
            Self::Accept => "accept",
        };
        format!("refs/aixlarity/{goal}/{name}")
    }
}

/// Who a commit is from.
#[derive(Clone, Debug, PartialEq)]
pub struct Author {
    pub name: String,
    pub email: String,
}

/// Where git keeps things for the user's project.
#[derive(Clone, Debug)]
pub struct Project {
    pub root: PathBuf,
    index: PathBuf,
    objects: PathBuf,
    exclude: PathBuf,
}

impl Project {
    pub async fn find(start: &Path) -> io::Result<Self> {
        let output = Git::new(start)
            .args(["rev-parse", "--path-format=absolute", "--show-toplevel"])
            .args(["--git-path", "index", "--git-path", "objects"])
            .args(["--git-path", "info/exclude"])
            .text()
            .await
            .map_err(|error| {
                failed(format!(
                    "goals need a git repository, because every change goes through one. To make this folder one: git init ({error})"
                ))
            })?;
        let mut lines = output.lines().map(PathBuf::from);
        match (lines.next(), lines.next(), lines.next(), lines.next()) {
            (Some(root), Some(index), Some(objects), Some(exclude)) => Ok(Self {
                root,
                index,
                objects,
                exclude,
            }),
            _ => Err(failed("git did not say where the repository is")),
        }
    }

    /// The parts it falls into, each with the number of its files. For somebody who
    /// wants to give agents only some of them.
    pub async fn folders(&self) -> io::Result<Vec<(String, usize)>> {
        let list = ["ls-files", "-z", "--cached", "--deduplicate"];
        let list = Git::new(&self.root).args(list).text().await?;
        Ok(parts_of(list.split('\0')))
    }

    /// Files that match a git pathspec, such as `*goal.json`, tracked or not.
    pub async fn files_named(&self, pattern: &str) -> io::Result<Vec<String>> {
        let list = Git::new(&self.root)
            .args(["ls-files", "-z", "--cached", "--others"])
            .args(["--exclude-standard", "--deduplicate", "--", pattern])
            .text()
            .await?;
        let names = list.split('\0').filter(|name| !name.is_empty());
        Ok(names.map(str::to_string).collect())
    }

    /// What git ignores, with a slash at the end of whole folders.
    pub async fn ignored(&self) -> io::Result<Vec<String>> {
        let list = Git::new(&self.root)
            .args(["ls-files", "--others", "--ignored"])
            .args(["--exclude-standard", "--directory", "-z"])
            .text()
            .await?;
        let names = list.split('\0').filter(|name| !name.is_empty());
        Ok(names.map(str::to_string).collect())
    }

    /// Where the user sends their work, if they have said so.
    pub async fn origin(&self) -> Option<String> {
        let ask = ["remote", "get-url", "--push", "origin"];
        Git::new(&self.root).args(ask).text().await.ok()
    }

    /// The destination displayed to the owner. Never echo credentials or
    /// URL query parameters back to the page or accept a URL from it.
    pub fn origin_label(origin: &str) -> String {
        let address = origin.split(['?', '#']).next().unwrap_or_default();
        let end = address.rsplit_once('@').map_or(address, |(_, end)| end);
        crate::github::repository_of(address).unwrap_or_else(|| end.to_string())
    }

    /// Two distinct Git destinations can have the same redacted label.
    /// Keep the version local to this process so the page never needs the
    /// original URL. This detects stale views. Visitor permissions still
    /// decide who may send a branch.
    pub fn origin_version(&self, origin: &str) -> String {
        static STATE: LazyLock<RandomState> = LazyLock::new(RandomState::new);
        format!("{:016x}", STATE.hash_one((&self.root, origin)))
    }

    /// The user, as git knows them here.
    pub async fn author(&self) -> io::Result<Author> {
        let ask = |key: &'static str| async move {
            let value = Git::new(&self.root).args(["config", "--get", key]);
            let value = value.text().await.ok().filter(|value| !value.is_empty());
            value.ok_or_else(|| {
                failed(format!(
                    "git does not know your {key} yet; set it with: git config --global {key} \"...\""
                ))
            })
        };
        Ok(Author {
            name: ask("user.name").await?,
            email: ask("user.email").await?,
        })
    }

    /// Send a commit of the hub to `address`, under a new name. This runs with the
    /// user's own settings, so whatever lets them push in a terminal works here.
    ///
    /// The address gets a name of its own for this one command, a remote without a
    /// fetch rule, so git has nowhere to note down what it sent. The bare address is
    /// not enough: since 2.56, git looks for a remote with the same address and moves
    /// its `refs/remotes/origin/…`. That would point to a commit that only the hub has,
    /// and the user's next `git gc` would stop at a missing object.
    ///
    /// Returns what the other side said.
    pub async fn push(
        &self,
        hub: &Hub,
        address: &str,
        commit: &str,
        branch: &str,
        lent: &Lent,
    ) -> io::Result<String> {
        let mut git = Git::new(&self.root)
            .env(
                "GIT_ALTERNATE_OBJECT_DIRECTORIES",
                hub.git_dir.join("objects"),
            )
            .args(&lent.options)
            .arg("-c")
            .arg(format!("remote.{SENDS_TO}.url={address}"))
            .args(["push", "--quiet", "--no-follow-tags"])
            .args(["--recurse-submodules=no", "--", SENDS_TO])
            .arg(format!("{commit}:refs/heads/{branch}"));
        git.without = lent.without.clone();
        for (name, value) in silent_questions(&self.root).await {
            git = git.env(name, value);
        }
        let output = git.output().await?;
        let says = String::from_utf8_lossy(&output.stderr);
        if output.status.success() {
            return Ok(says.into_owned());
        }
        Err(failed(format!("it could not be sent:\n{says}")))
    }

    pub async fn check_git_version(&self) -> io::Result<()> {
        let text = Git::new(&self.root).args(["--version"]).text().await?;
        let mut numbers = text
            .split_whitespace()
            .nth(2)
            .unwrap_or("")
            .split('.')
            .map(|part| part.parse::<u32>().unwrap_or(0));
        let version = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0));
        if version < MIN_GIT {
            return Err(failed(format!(
                "git {}.{} or newer is needed, found {text}",
                MIN_GIT.0, MIN_GIT.1
            )));
        }
        Ok(())
    }
}

impl Hub {
    pub fn open(git_dir: PathBuf) -> Self {
        Self {
            sparse: git_dir.join(CHECKOUT).exists(),
            brought: Brought::open(git_dir.join(BROUGHT)),
            submodules: Submodules::open(&git_dir),
            git_dir,
        }
    }

    /// `checkout` and `bring` as in the goal file.
    pub async fn create(
        git_dir: PathBuf,
        project: &Project,
        checkout: &[String],
        bring: Vec<String>,
    ) -> io::Result<Self> {
        // It borrows the project's objects, so it has to name them in the same way.
        let names = Git::new(&project.root)
            .args(["rev-parse", "--show-object-format"])
            .text()
            .await?;
        Git::new(&project.root)
            .args(["init", "--quiet", "--bare", "--template="])
            .arg(format!("--object-format={names}"))
            .arg(&git_dir)
            .text()
            .await?;
        fs::create_dir_all(git_dir.join("info"))?;
        write_alternates(&git_dir, &project.objects)?;

        // Line endings and case rules must match the user's repository, or
        // files would look changed that nobody touched.
        let listing = Git::new(&project.root)
            .args(["config", "--list", "-z"])
            .text()
            .await?;
        let mut config = String::from("\n[gc]\n\tauto = 0\n[core]\n");
        let mut promisor = false;
        for entry in listing.split('\0') {
            let (key, value) = entry.split_once('\n').unwrap_or((entry, "true"));
            let copied = matches!(
                key,
                "core.autocrlf"
                    | "core.eol"
                    | "core.ignorecase"
                    | "core.precomposeunicode"
                    | "core.symlinks"
                    | "core.filemode"
                    | "core.longpaths"
            );
            if copied && value.chars().all(|c| c.is_ascii_alphanumeric()) {
                config.push_str(&format!("\t{} = {value}\n", &key["core.".len()..]));
            } else if key == "core.excludesfile" {
                let quoted = value.replace('\\', "\\\\").replace('"', "\\\"");
                config.push_str(&format!("\texcludesfile = \"{quoted}\"\n"));
            }
            promisor |= key.starts_with("remote.") && key.ends_with(".promisor");
        }
        if promisor {
            return Err(failed(
                "this is a partial clone, so files may be missing while agents work; \
                 run 'git fetch --refetch' without a filter first",
            ));
        }
        let path = git_dir.join("config");
        fs::write(&path, fs::read_to_string(&path)? + &config)?;
        if !checkout.is_empty() {
            fs::write(git_dir.join(CHECKOUT), cone(checkout))?;
        }
        // Ignore rules that live outside the project's files count as well, or
        // an agent's scratch output would show up in its proposal. And what is
        // brought stays ignored if an agent edits `.gitignore`.
        let mut exclude = match project.exclude.exists() {
            true => fs::read(&project.exclude)?,
            false => Vec::new(),
        };
        for folder in &bring {
            exclude.extend_from_slice(format!("\n/{}\n", pattern(folder)).as_bytes());
        }
        fs::write(git_dir.join("info/exclude"), exclude)?;
        Brought::take(git_dir.join(BROUGHT), &project.root, bring).await?;
        Ok(Self::open(git_dir))
    }

    /// Record the project as it is right now. Uses a copy of the user's index
    /// and writes new objects into the hub, so nothing of the user's changes.
    pub async fn snapshot(&self, project: &Project) -> io::Result<Snapshot> {
        let scratch = self
            .git_dir
            .join(format!("snapshot-{}.index", uuid::Uuid::new_v4()));
        if project.index.exists() {
            copy_index(&project.index, &scratch)?;
        }
        let result = self.snapshot_with(project, &scratch).await;
        let _ = fs::remove_file(&scratch);
        result
    }

    async fn snapshot_with(&self, project: &Project, index: &Path) -> io::Result<Snapshot> {
        let git = || {
            Git::new(&project.root)
                .env("GIT_INDEX_FILE", index)
                .env("GIT_OBJECT_DIRECTORY", self.git_dir.join("objects"))
                .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", &project.objects)
        };
        let unmerged = git().args(["ls-files", "--unmerged"]).text().await?;
        if !unmerged.is_empty() {
            return Err(failed("finish the merge in your project first"));
        }

        let listing = git()
            .args(["ls-files", "--others", "--exclude-standard", "-z"])
            .text()
            .await?;
        let mut untracked = Vec::new();
        let mut left_out = Vec::new();
        for path in listing.split('\0').filter(|path| !path.is_empty()) {
            match reason_to_leave_out(&project.root, path) {
                Some(reason) => left_out.push(format!("{path} ({reason})")),
                None => untracked.push(path.to_string()),
            }
        }
        // Tracked files first, then exactly the untracked ones chosen above:
        // a secret must not even reach the hub's object store.
        // Without a path, because git finds no `.` in a project without tracked files.
        git().args(["add", "--update"]).text().await?;
        if !untracked.is_empty() {
            git()
                .args(["--literal-pathspecs", "add"])
                .args(["--pathspec-from-file=-", "--pathspec-file-nul"])
                .stdin(untracked.join("\0").into_bytes())
                .text()
                .await?;
        }
        let tree = git().args(["write-tree"]).text().await?;
        let parent = git()
            .args(["rev-parse", "--verify", "--quiet", "HEAD"])
            .text()
            .await
            .ok();
        let all = git().args(["ls-files", "--stage", "-z"]).text().await?;
        let names = all.split('\0').filter_map(|entry| entry.split_once('\t'));
        let is_rules = |path: &&str| path.rsplit('/').next() == Some(RULES);
        let rules = names.map(|(_, path)| path).filter(is_rules);
        let mut rules: Vec<String> = rules.map(str::to_string).collect();
        rules.sort_by_key(|path| path.matches('/').count());
        Ok(Snapshot {
            tree,
            parent,
            untracked,
            left_out,
            links: links_in(&all),
            rules,
        })
    }

    /// Keep a commit of the user's from being pruned while the goal needs it.
    /// The only thing ever written to the user's repository before accept.
    pub async fn pin(
        &self,
        project: &Project,
        goal: &str,
        pin: Pin,
        commit: &str,
    ) -> io::Result<()> {
        let command = Git::new(&project.root).args(["update-ref", &pin.reference(goal), commit]);
        // Separate local state folders can refer to the same Git repository.
        // An empty expected old value means that the start ref must be new.
        // Accept, in contrast, may move after an undo and another acceptance.
        let command = match pin {
            Pin::Start => command.arg(""),
            Pin::Accept => command,
        };
        command.text().await.map(drop)
    }

    pub(super) async fn rollback_start(
        &self,
        project: &Project,
        goal: &str,
        expected: &str,
    ) -> io::Result<()> {
        Git::new(&project.root)
            .args(["update-ref", "-d", &Pin::Start.reference(goal), expected])
            .text()
            .await
            .map(drop)
    }

    /// Once the goal is deleted.
    pub async fn unpin(&self, project: &Project, goal: &str) -> io::Result<()> {
        for pin in [Pin::Start, Pin::Accept] {
            Git::new(&project.root)
                .args(["update-ref", "-d", &pin.reference(goal)])
                .text()
                .await?;
        }
        Ok(())
    }

    pub async fn commit(
        &self,
        tree: &str,
        parent: Option<&str>,
        message: &str,
    ) -> io::Result<String> {
        let mut git = self.git().args(["commit-tree", tree]);
        if let Some(parent) = parent {
            git = git.args(["-p", parent]);
        }
        git.stdin(message.as_bytes().to_vec()).text().await
    }

    /// The same in the user's name, for a commit that others will see.
    pub async fn commit_as(
        &self,
        tree: &str,
        parent: &str,
        message: &str,
        author: &Author,
    ) -> io::Result<String> {
        let git = self.git().args(["commit-tree", tree, "-p", parent]);
        git.env("GIT_AUTHOR_NAME", &author.name)
            .env("GIT_AUTHOR_EMAIL", &author.email)
            .env("GIT_COMMITTER_NAME", &author.name)
            .env("GIT_COMMITTER_EMAIL", &author.email)
            .stdin(message.as_bytes().to_vec())
            .text()
            .await
    }

    /// The first parent of `commit`, if it has one.
    pub async fn parent(&self, commit: &str) -> io::Result<Option<String>> {
        let parents = self
            .git()
            .args(["rev-list", "--parents", "-n", "1", commit]);
        let line = parents.text().await?;
        Ok(line.split(' ').nth(1).map(str::to_string))
    }

    /// Create a directory holding `commit`, with a `.git` of its own so that
    /// `git status` and `git log` work for whoever is inside.
    pub async fn make_tree(&self, dir: &Path, commit: &str) -> io::Result<()> {
        brought::discard(dir, dir)?;
        let own = dir.join(".git");
        fs::create_dir_all(own.join("objects/info"))?;
        fs::create_dir_all(own.join("refs/heads"))?;
        fs::create_dir_all(own.join("info"))?;
        write_alternates(&own, &self.git_dir.join("objects"))?;
        // An identity, so that an agent that likes to commit does not stumble.
        let mut config = String::from(
            "[core]\n\trepositoryformatversion = 0\n\tbare = false\n\
             [user]\n\tname = Aixlarity agent\n\temail = agent@aixlarity.invalid\n",
        );
        if self.sparse {
            config.push_str("[core]\n\tsparseCheckout = true\n\tsparseCheckoutCone = true\n");
            fs::copy(self.git_dir.join(CHECKOUT), own.join(CHECKOUT))?;
        }
        fs::write(own.join("config"), config)?;
        fs::copy(self.git_dir.join("info/exclude"), own.join("info/exclude"))?;
        let index = index_path(dir);
        let _ = fs::remove_file(&index);
        self.fill_tree(dir, commit, commit).await?;
        self.brought.put(dir).await
    }

    /// Make a directory look as if it had just been made, except for `keep`.
    pub async fn renew_tree(
        &self,
        dir: &Path,
        tree: &str,
        head: &str,
        keep: &[String],
    ) -> io::Result<()> {
        self.fill_tree(dir, tree, head).await?;
        self.brought.set_aside(dir).await?;
        self.clean_tree(dir, keep, true).await?;
        self.brought.put(dir).await
    }

    /// See [`install_programs`](super::sandbox::install_programs).
    pub fn programs(&self) -> PathBuf {
        self.git_dir.join(PROGRAMS)
    }

    /// Variables that must differ from ours for whoever works in `dir`.
    pub fn environment(&self, dir: &Path) -> Vec<(OsString, String)> {
        let mut variables = self.brought.environment(dir);
        let programs = self.programs();
        if programs.is_dir() {
            let known = variables.iter().position(|(name, _)| name == "PATH");
            let path = match known {
                Some(at) => variables.swap_remove(at).1,
                None => crate::programs::enriched_path(),
            };
            variables.push(("PATH".into(), format!("{}:{path}", programs.display())));
        }
        variables
    }

    /// Bring an existing directory to `tree`, updating only files that differ.
    /// `head` is what `git diff` inside the directory will compare against.
    pub async fn fill_tree(&self, dir: &Path, tree: &str, head: &str) -> io::Result<()> {
        let index = index_path(dir);
        let turn = FILLING.acquire().await.map_err(io::Error::other)?;
        self.git_in(dir, &index)
            .args(["read-tree", "-u", "--reset", tree])
            .text()
            .await?;
        drop(turn);
        self.submodules.put(dir).await?;
        fs::write(dir.join(".git/HEAD"), format!("{head}\n"))?;
        // The directory gets a copy. The original stays out of reach.
        copy_index(&index, &dir.join(".git/index"))
    }

    /// Remove everything that is not part of the tree, except `keep` and what was
    /// brought. With `ignored` off, build output stays.
    pub async fn clean_tree(&self, dir: &Path, keep: &[String], ignored: bool) -> io::Result<()> {
        let mut git = self.git_in(dir, &index_path(dir)).args([
            "clean",
            "-ffdq",
            if ignored { "-x" } else { "-q" },
        ]);
        for folder in keep.iter().chain(&self.brought.paths) {
            git = git.args(["-e", &format!("/{}", pattern(folder))]);
        }
        git.text().await?;
        self.submodules.clean(dir, ignored).await
    }

    /// Read what changed in an agent's directory since `base`, and sort it by
    /// what the ticket was allowed to do. What the agent did with its own `.git`
    /// does not matter: only the files count.
    pub async fn collect(&self, dir: &Path, base: &str, scope: &Scope) -> io::Result<Proposal> {
        self.collect_with(dir, base, scope, &beside(dir, "collect"))
            .await
    }

    /// The same for somebody who only wants to look, at any time and without
    /// getting in the way of a `collect` that counts.
    pub async fn peek(&self, dir: &Path, base: &str, scope: &Scope) -> io::Result<Proposal> {
        let name = format!("peek-{}", uuid::Uuid::new_v4().simple());
        self.collect_with(dir, base, scope, &beside(dir, &name))
            .await
    }

    async fn collect_with(
        &self,
        dir: &Path,
        base: &str,
        scope: &Scope,
        index: &Path,
    ) -> io::Result<Proposal> {
        copy_index(&index_path(dir), index)?;
        let result = self.read_changes(dir, base, scope, index).await;
        let _ = fs::remove_file(index);
        result
    }

    async fn read_changes(
        &self,
        dir: &Path,
        base: &str,
        scope: &Scope,
        index: &Path,
    ) -> io::Result<Proposal> {
        let git = || self.git_in(dir, index);
        git().args(["add", "--all", "--sparse"]).text().await?;
        let mut tree = git().args(["write-tree"]).text().await?;
        let mut proposal = Proposal::default();
        let mut undo = String::new();
        for change in self.changes(base, &tree).await? {
            let unsafe_kind = match change.new_mode.as_str() {
                "160000" => Some("a nested repository"),
                "120000" if leaves_project(dir, &change.path) => {
                    Some("a link that leaves the project")
                }
                _ => None,
            };
            match (scope.judge(&change.path), unsafe_kind) {
                (_, Some(kind)) => proposal
                    .out_of_scope
                    .push(format!("{} ({kind})", change.path)),
                (Verdict::OutOfScope, _) => proposal.out_of_scope.push(change.path),
                (Verdict::Allowed, _) => proposal.files.push(change.path),
                (Verdict::Protected, _) => {
                    undo.push_str(&format!(
                        "{} {}\t{}\0",
                        change.old_mode, change.old_id, change.path
                    ));
                    proposal.restored.push(change.path);
                }
            }
        }
        if !undo.is_empty() {
            git()
                .args(["update-index", "-z", "--index-info"])
                .stdin(undo.into_bytes())
                .text()
                .await?;
            tree = git().args(["write-tree"]).text().await?;
        }
        proposal.tree = tree;
        let elsewhere = self.submodules.changed(dir).await?;
        proposal.out_of_scope.extend(elsewhere);
        let ignored = git()
            .args(["ls-files", "--others", "--ignored", "--exclude-standard"])
            .args(["--directory", "-z"])
            .text()
            .await?;
        let brought = &self.brought.paths;
        proposal.ignored = ignored
            .split('\0')
            // Agents cannot write there, but their program keeps notes in it.
            .filter(|path| !path.is_empty() && !path.starts_with(".claude/"))
            .filter(|path| {
                !brought
                    .iter()
                    .any(|known| known == path.trim_end_matches('/'))
            })
            .take(20)
            .map(str::to_string)
            .collect();
        Ok(proposal)
    }

    /// Undo changes to `paths` in an agent's directory.
    pub async fn put_back(&self, dir: &Path, base: &str, paths: &[String]) -> io::Result<()> {
        let index = beside(dir, "putback");
        copy_index(&index_path(dir), &index)?;
        let mut known = Vec::new();
        let (elsewhere, paths): (Vec<_>, Vec<_>) =
            paths.iter().partition(|path| self.submodules.have(path));
        if !elsewhere.is_empty() {
            self.submodules.put(dir).await?;
            self.submodules.clean(dir, false).await?;
        }
        for path in paths {
            let spec = format!("{base}:{path}");
            let exists = self.git().args(["cat-file", "-e", &spec]).text().await;
            if exists.is_ok() {
                known.push(path.as_str());
            } else {
                remove_inside(dir, path)?;
            }
        }
        if !known.is_empty() {
            self.git_in(dir, &index)
                .args(["--literal-pathspecs", "restore", "--worktree"])
                .args([&format!("--source={base}"), "--ignore-skip-worktree-bits"])
                .args(["--pathspec-from-file=-", "--pathspec-file-nul"])
                .stdin(known.join("\0").into_bytes())
                .text()
                .await?;
        }
        let _ = fs::remove_file(&index);
        Ok(())
    }

    /// Try the merge without a checkout. Comparing lists of changed files is
    /// not enough: git also understands renames and edits to the same file.
    pub async fn merge(&self, base: &str, ours: &str, theirs: &str) -> io::Result<Merge> {
        let merge_tree = || {
            self.git()
                .args(["merge-tree", "--write-tree", "--name-only"])
                .args(["--no-messages", "-z"])
                .args([&format!("--merge-base={base}"), ours, theirs])
                .output()
        };
        let mut output = merge_tree().await?;
        // On shared storage we have seen temporary object creation fail during
        // recovery. Only this calculation on the same three immutable inputs
        // can be repeated. It moves no refs and runs no agent or ticket check.
        // Keep other errors, conflicts and any second failure visible.
        if output.status.code() == Some(128)
            && output.stdout.is_empty()
            && String::from_utf8_lossy(&output.stderr).lines().eq([
                "error: unable to create temporary file: No such file or directory",
                "fatal: failure to merge",
            ])
        {
            tokio::time::sleep(std::time::Duration::from_millis(40)).await;
            output = merge_tree().await?;
        }
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let mut parts = text.split('\0').filter(|part| !part.is_empty());
        let tree = parts.next().unwrap_or("").to_string();
        match output.status.code() {
            Some(0) if !tree.is_empty() => Ok(Merge::Clean { tree }),
            Some(1) => {
                let mut files: Vec<String> = parts.map(str::to_string).collect();
                files.dedup();
                Ok(Merge::Conflict { files })
            }
            _ => Err(failed(String::from_utf8_lossy(&output.stderr))),
        }
    }

    pub async fn changes(&self, from: &str, to: &str) -> io::Result<Vec<Change>> {
        let raw = self
            .git()
            .args(["diff-tree", "-r", "-z", "--raw", "--no-renames"])
            .args(["--no-abbrev", from, to])
            .text()
            .await?;
        Self::parse_changes(&raw)
    }

    pub(crate) fn parse_changes(raw: &str) -> io::Result<Vec<Change>> {
        let mut parts = raw.split_terminator('\0');
        let mut changes = Vec::new();
        while let Some(head) = parts.next() {
            let path = parts
                .next()
                .filter(|p| !p.is_empty())
                .ok_or_else(|| failed("git: missing change path"))?;
            let fields: Vec<&str> = head.trim_start_matches(':').split(' ').collect();
            if let [old_mode, new_mode, old_id, new_id, _status] = fields[..] {
                changes.push(Change {
                    path: path.to_string(),
                    old_mode: old_mode.to_string(),
                    new_mode: new_mode.to_string(),
                    old_id: old_id.to_string(),
                    new_id: new_id.to_string(),
                });
            } else {
                return Err(failed("git: unrecognized change record"));
            }
        }
        Ok(changes)
    }

    /// Read evidence using the private hub, even if a ticket has placed
    /// local Git settings or filters in the directory it worked in.
    pub(crate) fn audit_git(&self) -> Git {
        self.git()
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_ALLOW_PROTOCOL", "")
            .args(["--no-replace-objects"])
    }

    /// Read a changed regular file from the integrated tree. The page selects
    /// a name, never an arbitrary path on disk, a Git expression or a symlink.
    pub async fn changed_text(
        &self,
        from: &str,
        to: &str,
        path: &str,
    ) -> io::Result<Option<String>> {
        let Some(change) = self
            .changes(from, to)
            .await?
            .into_iter()
            .find(|c| c.path == path)
        else {
            return Ok(None);
        };
        if !matches!(change.new_mode.as_str(), "100644" | "100755") {
            return Ok(None);
        }
        let id = change.new_id.as_str();
        let size = self.git().args(["cat-file", "-s", id]).text().await?;
        if size.parse::<usize>().unwrap_or(usize::MAX) > 512 * 1024 {
            return Ok(None);
        }
        let raw = self.git().args(["cat-file", "blob", id]).bytes().await?;
        Ok(String::from_utf8(raw)
            .ok()
            .filter(|text| !text.contains('\0')))
    }

    /// Exactly what `git apply` accepts, whatever encoding the files have.
    pub async fn patch(&self, from: &str, to: &str) -> io::Result<Vec<u8>> {
        self.git()
            .args([
                "-c",
                "core.quotePath=false",
                "diff-tree",
                "-r",
                "-p",
                "--binary",
                "--no-color",
            ])
            .args(["--no-ext-diff", "--no-textconv", from, to])
            .bytes()
            .await
    }

    /// For reading, cut at `limit` bytes.
    pub async fn diff(&self, from: &str, to: &str, limit: usize) -> io::Result<String> {
        let bytes = self
            .git()
            .args(["diff-tree", "-r", "-p", "--no-color"])
            .args(["--no-ext-diff", "--no-textconv", from, to])
            .bytes()
            .await?;
        Ok(shorten(&String::from_utf8_lossy(&bytes), limit))
    }

    /// Write the named files of `tree` below `target`, converted the way a
    /// checkout would (line endings, executable bits, links).
    pub async fn export(&self, tree: &str, paths: &[String], target: &Path) -> io::Result<()> {
        let index = beside(target, "export");
        fs::create_dir_all(target)?;
        self.git()
            .env("GIT_INDEX_FILE", &index)
            .args(["read-tree", tree])
            .text()
            .await?;
        let mut prefix = OsString::from("--prefix=");
        prefix.push(target);
        prefix.push("/");
        let result = self
            .git()
            .env("GIT_INDEX_FILE", &index)
            // `checkout-index` insists on a work tree even with a prefix.
            .env("GIT_WORK_TREE", target)
            .args(["checkout-index", "-f", "-z", "--stdin"])
            .arg(prefix)
            .stdin(paths.join("\0").into_bytes())
            .text()
            .await;
        let _ = fs::remove_file(&index);
        result.map(drop)
    }

    /// How many files there are, as a measure for the size of a project.
    pub async fn count_files(&self, commit: &str) -> io::Result<usize> {
        let args = ["ls-tree", "-r", "-z", "--name-only", commit];
        let names = self.git().args(args).text().await?;
        Ok(names.matches('\0').count())
    }

    /// Of the files that a copy gets, before any package is installed.
    pub async fn bytes_of(&self, commit: &str, folders: &[String]) -> io::Result<u64> {
        let is_given = |path: &str| {
            let is_in = |folder: &String| {
                let rest = path.strip_prefix(folder.trim_end_matches('/'));
                rest.is_some_and(|rest| rest.starts_with('/'))
            };
            folders.is_empty() || !path.contains('/') || folders.iter().any(is_in)
        };
        let files = self.sizes(commit).await?;
        let given = files.iter().filter(|(path, _)| is_given(path));
        Ok(given.map(|(_, bytes)| bytes).sum())
    }

    /// Every file with its bytes.
    pub async fn sizes(&self, commit: &str) -> io::Result<Vec<(String, u64)>> {
        let args = ["ls-tree", "-r", "-z", "--long", commit];
        let text = self.git().args(args).text().await?;
        // `<mode> blob <id> <size>\t<path>`
        let entries = text.split('\0').filter_map(|entry| entry.split_once('\t'));
        let sizes = entries.filter_map(|(about, path)| {
            let bytes = about.rsplit(' ').next()?.parse().ok()?;
            Some((path.to_string(), bytes))
        });
        Ok(sizes.collect())
    }

    pub async fn has(&self, commit: &str) -> bool {
        self.git()
            .args(["cat-file", "-e", commit])
            .text()
            .await
            .is_ok()
    }

    /// Point `integration` at `commit` so people can look around with git.
    /// Only a convenience: the journal decides what is integrated.
    pub fn show_integration(&self, commit: &str) -> io::Result<()> {
        let path = self.git_dir.join("refs/heads/integration");
        fs::create_dir_all(self.git_dir.join("refs/heads"))?;
        let temporary = path.with_extension("lock");
        fs::write(&temporary, format!("{commit}\n"))?;
        fs::rename(temporary, path)
    }

    fn git(&self) -> Git {
        let mut git = Git::new(&self.git_dir);
        git.repository.clone_from(&self.git_dir);
        git
    }

    /// Git acting on `dir` with the hub as the repository.
    fn git_in(&self, dir: &Path, index: &Path) -> Git {
        let mut git = Git::new(dir).env("GIT_INDEX_FILE", index);
        git.repository.clone_from(&self.git_dir);
        git.work_tree = dir.to_path_buf();
        git.sparse = self.sparse;
        git
    }
}

/// Folders at the top of a project. One that only holds other folders, such as
/// `packages` in many large projects, is not a part itself; what it holds are.
fn parts_of<'a>(files: impl Iterator<Item = &'a str>) -> Vec<(String, usize)> {
    let mut parts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut holds_files = HashSet::new();
    for file in files {
        let mut slashes = file.match_indices('/').map(|(at, _)| at);
        let Some(first) = slashes.next() else {
            continue;
        };
        *parts.entry(&file[..first]).or_default() += 1;
        match slashes.next() {
            Some(second) => *parts.entry(&file[..second]).or_default() += 1,
            None => {
                holds_files.insert(&file[..first]);
            }
        }
    }
    let is_part = |path: &str| match path.split_once('/') {
        Some((parent, _)) => !holds_files.contains(parent),
        None => holds_files.contains(path),
    };
    let parts = parts.into_iter().filter(|(path, _)| is_part(path));
    parts
        .map(|(path, files)| (path.to_string(), files))
        .collect()
}

/// A folder as an ignore rule, in which brackets have a meaning.
fn pattern(folder: &str) -> String {
    folder.trim_matches('/').replace('[', "\\[")
}

/// The index we trust for `dir`, kept next to it instead of inside.
pub(super) fn index_path(dir: &Path) -> PathBuf {
    beside(dir, "index")
}

/// Whether an agent's directory is complete. Git writes the index after all
/// files, and it is the first thing that goes.
pub fn is_set_up(dir: &Path) -> bool {
    index_path(dir).exists()
}

/// `trees/a.b-1` -> `trees/a.b-1.index`. Not `with_extension`, which would give
/// tickets `a.b` and `a.c` the same file.
pub fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".");
    name.push(suffix);
    PathBuf::from(name)
}

/// Git compares the index's own timestamp with file timestamps to notice files
/// edited right after a checkout. A copy with a new timestamp breaks that, and
/// an edit of equal length would go unseen.
fn copy_index(from: &Path, to: &Path) -> io::Result<()> {
    let modified = fs::metadata(from)?.modified()?;
    fs::copy(from, to)?;
    fs::File::options()
        .write(true)
        .open(to)?
        .set_modified(modified)
}

fn write_alternates(git_dir: &Path, objects: &Path) -> io::Result<()> {
    fs::create_dir_all(git_dir.join("objects/info"))?;
    let line = format!("{}\n", objects.to_string_lossy());
    fs::write(git_dir.join("objects/info/alternates"), line)
}

/// Sparse-checkout patterns in git's "cone" form: files at the top, the named
/// folders, and files directly inside the folders on the way there.
fn cone(folders: &[String]) -> String {
    let mut lines = vec!["/*".to_string(), "!/*/".to_string()];
    let mut parents = Vec::new();
    for folder in folders {
        let parts: Vec<&str> = folder
            .split('/')
            .filter(|part| !part.is_empty() && *part != ".")
            .collect();
        for depth in 1..parts.len() {
            let parent = parts[..depth].join("/");
            if !parents.contains(&parent) {
                lines.push(format!("/{parent}/"));
                lines.push(format!("!/{parent}/*/"));
                parents.push(parent);
            }
        }
    }
    for folder in folders {
        lines.push(format!("/{}/", folder.trim_matches('/')));
    }
    lines.join("\n") + "\n"
}

fn reason_to_leave_out(root: &Path, path: &str) -> Option<&'static str> {
    if path.ends_with('/') {
        return Some("another git repository");
    }
    if looks_like_a_secret(path) {
        return Some("looks like a secret");
    }
    let size = fs::symlink_metadata(root.join(path)).map_or(0, |meta| meta.len());
    (size > MAX_UNTRACKED_BYTES).then_some("larger than 20 MB")
}

/// Untracked files with these names stay out of the snapshot. Tracked files are
/// not judged: whoever committed them already shared them.
pub fn looks_like_a_secret(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    let example = name
        .split(['.', '-', '_'])
        .any(|part| matches!(part, "example" | "sample" | "template" | "dist"));
    let exact = [
        ".env",
        ".envrc",
        ".netrc",
        ".npmrc",
        ".pypirc",
        ".git-credentials",
        "credentials",
        "credentials.json",
        "keys.env",
    ];
    let endings = [
        ".pem",
        ".key",
        ".p12",
        ".pfx",
        ".jks",
        ".keystore",
        ".kdbx",
        ".ppk",
    ];
    let beginnings = [
        ".env.",
        "id_rsa",
        "id_ed25519",
        "id_ecdsa",
        "secrets.",
        "service-account",
        "service_account",
    ];
    !example
        && (exact.contains(&name.as_str())
            || endings.iter().any(|ending| name.ends_with(ending))
            || beginnings
                .iter()
                .any(|beginning| name.starts_with(beginning)))
}

/// Whether a symbolic link points outside the directory it lives in.
fn leaves_project(dir: &Path, path: &str) -> bool {
    let Ok(target) = fs::read_link(dir.join(path)) else {
        return true;
    };
    if target.is_absolute() {
        return true;
    }
    let mut depth = path.matches('/').count() as i64;
    for part in target.components() {
        match part {
            std::path::Component::ParentDir => depth -= 1,
            std::path::Component::Normal(_) => depth += 1,
            _ => {}
        }
        if depth < 0 {
            return true;
        }
    }
    false
}

/// Delete one path inside `dir`, refusing to go through links.
fn remove_inside(dir: &Path, path: &str) -> io::Result<()> {
    // Collected entries may carry a note: `sub (a nested repository)`.
    let path = path.split(" (").next().unwrap_or(path);
    let mut current = dir.to_path_buf();
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    for (depth, part) in parts.iter().enumerate() {
        if *part == ".." || *part == "." {
            return Err(failed(format!("refusing to remove '{path}'")));
        }
        current.push(part);
        let Ok(kind) = fs::symlink_metadata(&current) else {
            return Ok(());
        };
        if depth + 1 < parts.len() && !kind.is_dir() {
            return Ok(());
        }
    }
    if fs::symlink_metadata(&current)?.is_dir() {
        fs::remove_dir_all(&current)
    } else {
        fs::remove_file(&current)
    }
}

/// Keep the beginning and the end; the middle is the least useful part of both
/// a diff and a test log.
pub fn shorten(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    let floor = |mut at: usize| {
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        at
    };
    let head = floor(limit / 2);
    let tail = floor(text.len() - limit / 2);
    format!(
        "{}\n[... {} characters cut ...]\n{}",
        &text[..head],
        tail - head,
        &text[tail..]
    )
}

/// The first line of `text`, short enough for a title.
pub fn headline(text: &str) -> String {
    cut(text.trim().lines().next().unwrap_or_default(), 80)
}

/// The first paragraphs of `text`, as many as one reads in passing. People and
/// agents begin with what matters.
pub fn opening(text: &str) -> String {
    const COLUMNS: usize = 400;
    let mut paragraphs = text.trim().split("\n\n").map(str::trim);
    let mut opening = cut(paragraphs.next().unwrap_or_default(), COLUMNS);
    for paragraph in paragraphs {
        if width(&opening) + width(paragraph) > COLUMNS {
            break;
        }
        opening.push_str("\n\n");
        opening.push_str(paragraph);
    }
    opening
}

/// Chinese and Japanese characters are twice as wide as Latin ones.
fn width(text: &str) -> usize {
    text.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum()
}

/// Ends after a word. `limit` is in columns.
fn cut(line: &str, limit: usize) -> String {
    let line = line.trim();
    let mut columns = 0;
    let too_much = line.char_indices().find(|(_, c)| {
        columns += if c.is_ascii() { 1 } else { 2 };
        columns > limit
    });
    let Some((end, _)) = too_much else {
        return line.to_string();
    };
    // They also have no spaces between words. There, any place will do.
    let end = match line[..end].rfind(' ') {
        Some(space) if space > end / 2 => space,
        _ => end,
    };
    let cut = line[..end].trim_end_matches(|c: char| !c.is_alphanumeric());
    format!("{cut}…")
}

pub fn failed(message: impl AsRef<str>) -> io::Error {
    io::Error::other(message.as_ref().trim().to_string())
}

/// One git command with a predictable environment.
pub(crate) struct Git {
    dir: PathBuf,
    /// Empty: let git find the repository, as for the user's own project.
    repository: PathBuf,
    work_tree: PathBuf,
    sparse: bool,
    args: Vec<OsString>,
    envs: HashMap<&'static str, OsString>,
    without: Vec<&'static str>,
    stdin: Option<Vec<u8>>,
}

impl Git {
    pub(crate) fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
            repository: PathBuf::new(),
            work_tree: PathBuf::new(),
            sparse: false,
            args: Vec::new(),
            envs: HashMap::new(),
            without: Vec::new(),
            stdin: None,
        }
    }

    fn in_repository(mut self, repository: &Path) -> Self {
        self.repository = repository.to_path_buf();
        self
    }

    fn arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.args.push(arg.as_ref().to_os_string());
        self
    }

    pub(crate) fn args<S: AsRef<OsStr>>(mut self, args: impl IntoIterator<Item = S>) -> Self {
        self.args
            .extend(args.into_iter().map(|arg| arg.as_ref().to_os_string()));
        self
    }

    pub(crate) fn env(mut self, key: &'static str, value: impl AsRef<OsStr>) -> Self {
        self.envs.insert(key, value.as_ref().to_os_string());
        self
    }

    pub(crate) fn stdin(mut self, bytes: Vec<u8>) -> Self {
        self.stdin = Some(bytes);
        self
    }

    fn command(&self) -> Command {
        let mut command = Command::new("git");
        command.current_dir(&self.dir).kill_on_drop(true);
        // Started from a git hook, these would silently point us elsewhere.
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("GIT_") {
                command.env_remove(name);
            }
        }
        self.without.iter().for_each(|name| {
            command.env_remove(name);
        });
        command
            .env("LC_ALL", "C")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_OPTIONAL_LOCKS", "0")
            // Pointers are enough for agents; downloads need the remote.
            .env("GIT_LFS_SKIP_SMUDGE", "1")
            .env("GIT_AUTHOR_NAME", "Aixlarity")
            .env("GIT_AUTHOR_EMAIL", "goals@aixlarity.invalid")
            .env("GIT_COMMITTER_NAME", "Aixlarity")
            .env("GIT_COMMITTER_EMAIL", "goals@aixlarity.invalid");
        // Hooks and file monitors are programs too; none of them should run
        // because of something we do behind the user's back.
        let no_hooks = if cfg!(windows) { "NUL" } else { "/dev/null" };
        command.args(["-c", &format!("core.hooksPath={no_hooks}")]);
        command.args(["-c", "core.fsmonitor=false", "-c", "core.quotePath=false"]);
        command.args(["-c", "advice.addEmbeddedRepo=false"]);
        if self.sparse {
            command.args(["-c", "core.sparseCheckout=true"]);
            command.args(["-c", "core.sparseCheckoutCone=true"]);
        }
        if !self.repository.as_os_str().is_empty() {
            command.arg("--git-dir").arg(&self.repository);
        }
        if !self.work_tree.as_os_str().is_empty() {
            command.arg("--work-tree").arg(&self.work_tree);
        }
        command.args(&self.args).envs(&self.envs);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        command
    }

    /// Large diffs must not be collected in full before we can enforce a
    /// byte limit. Keep the same repository, environment and process budget
    /// as every other hub operation. Never forward raw Git diagnostics here.
    pub(crate) async fn stream<E>(
        self,
        mut consume: impl FnMut(&[u8]) -> Result<(), E>,
    ) -> io::Result<Option<E>> {
        let _slot = GIT_SLOTS.acquire().await.map_err(io::Error::other)?;
        let mut child = self
            .command()
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut out = child.stdout.take().expect("stdout was requested");
        let mut buf = [0; 16 * 1024];
        loop {
            let n = out.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            if let Err(reason) = consume(&buf[..n]) {
                drop(out);
                let _ = child.kill().await;
                return Ok(Some(reason));
            }
        }
        if !child.wait().await?.success() {
            return Err(failed("git: could not read the proposed changes"));
        }
        Ok(None)
    }

    pub(crate) async fn output(self) -> io::Result<std::process::Output> {
        let _slot = GIT_SLOTS.acquire().await.map_err(io::Error::other)?;
        let mut command = self.command();
        let Some(input) = self.stdin else {
            return command.stdin(Stdio::null()).output().await;
        };
        let mut child = command.stdin(Stdio::piped()).spawn()?;
        let mut pipe = child.stdin.take().expect("stdin was requested");
        // Write and read at the same time, or a long input fills both pipes.
        let feed = async move {
            let _ = pipe.write_all(&input).await;
            drop(pipe);
        };
        let (_, output) = tokio::join!(feed, child.wait_with_output());
        output
    }

    /// Run and return stdout without the final newline.
    pub(crate) async fn text(self) -> io::Result<String> {
        let text = String::from_utf8(self.bytes().await?)
            .map_err(|_| failed("git: a file name is not valid UTF-8"))?;
        Ok(text.trim_end_matches('\n').to_string())
    }

    pub(crate) async fn bytes(self) -> io::Result<Vec<u8>> {
        let name = self
            .args
            .iter()
            .find(|arg| !arg.to_string_lossy().starts_with('-'))
            .map(|arg| arg.to_string_lossy().into_owned())
            .unwrap_or_default();
        let output = self.output().await?;
        if !output.status.success() {
            return Err(failed(format!(
                "git {name}: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }
        Ok(output.stdout)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Run git the way a user would, for setting up test projects.
    pub fn user_git(dir: &Path, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .current_dir(dir)
            .args(["-c", "user.name=U", "-c", "user.email=u@example.invalid"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    }

    pub fn write(dir: &Path, path: &str, text: &str) {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub struct Sample {
        pub root: PathBuf,
        pub project: Project,
        pub hub: Hub,
        pub base: String,
    }

    impl Drop for Sample {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    /// A small project with committed, uncommitted, untracked and secret files.
    pub async fn sample() -> Sample {
        let root = std::env::temp_dir().join(format!("aixlarity-hub-{}", uuid::Uuid::new_v4()));
        let user = root.join("user");
        fs::create_dir_all(&user).unwrap();
        user_git(&user, &["init", "-q", "-b", "main"]);
        // Whatever this machine ignores globally must not decide the test.
        user_git(&user, &["config", "core.excludesFile", "/dev/null"]);
        write(&user, ".git/info/exclude", "scratch/\n");
        write(&user, "scratch/mine.txt", "x");
        write(&user, "src/a.txt", "one\ntwo\nthree\n");
        write(&user, "tests/t.txt", "expect two\n");
        write(&user, ".gitignore", "build/\n");
        user_git(&user, &["add", "-A"]);
        user_git(&user, &["commit", "-qm", "first"]);
        write(&user, "src/a.txt", "one\nTWO\nthree\n");
        write(&user, "notes.txt", "untracked\n");
        write(&user, ".env", "TOKEN=x\n");

        let project = Project::find(&user.join("src")).await.unwrap();
        project.check_git_version().await.unwrap();
        let hub = Hub::create(root.join("hub.git"), &project, &[], vec![])
            .await
            .unwrap();
        let snapshot = hub.snapshot(&project).await.unwrap();
        assert_eq!(snapshot.untracked, ["notes.txt"]);
        assert_eq!(snapshot.left_out, [".env (looks like a secret)"]);
        let base = hub
            .commit(&snapshot.tree, snapshot.parent.as_deref(), "base")
            .await
            .unwrap();
        Sample {
            root,
            project,
            hub,
            base,
        }
    }

    fn scope(write: &[&str]) -> Scope {
        let owned = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        Scope::new(&owned(write), &[], &owned(&["tests"])).unwrap()
    }

    /// Every file below `dir` with its content.
    fn contents(dir: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
        let mut found = std::collections::BTreeMap::new();
        let mut open = vec![dir.to_path_buf()];
        while let Some(folder) = open.pop() {
            for entry in fs::read_dir(folder).unwrap().flatten() {
                if entry.file_type().unwrap().is_dir() {
                    open.push(entry.path());
                } else {
                    found.insert(entry.path(), fs::read(entry.path()).unwrap());
                }
            }
        }
        found
    }

    #[tokio::test]
    async fn a_snapshot_has_unsaved_work_and_leaves_the_project_alone() {
        let sample = sample().await;
        let before = contents(&sample.project.root);
        let again = sample.hub.snapshot(&sample.project).await.unwrap();
        assert_eq!(contents(&sample.project.root), before);

        let dir = sample.root.join("tree");
        sample.hub.make_tree(&dir, &sample.base).await.unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("src/a.txt")).unwrap(),
            "one\nTWO\nthree\n"
        );
        assert!(dir.join("notes.txt").exists());
        assert!(!dir.join(".env").exists());
        // The secret did not even reach the hub's object store.
        let secret = user_git(&sample.project.root, &["hash-object", ".env"]);
        assert!(!sample.hub.has(&secret).await);
        assert!(sample.hub.has(&again.tree).await);
        assert_eq!(user_git(&dir, &["status", "--porcelain"]), "");
        assert_eq!(user_git(&dir, &["log", "--format=%s"]), "base\nfirst");
    }

    #[tokio::test]
    async fn collects_the_files_and_sorts_them_by_what_was_allowed() {
        let sample = sample().await;
        let dir = sample.root.join("tree");
        sample.hub.make_tree(&dir, &sample.base).await.unwrap();
        // Same length, same second as the checkout: easy to miss.
        write(&dir, "src/a.txt", "one\nTWO\nTHREE\n");
        write(&dir, "src/new.txt", "n");
        write(&dir, "tests/t.txt", "expect anything\n");
        write(&dir, "tests/extra.txt", "x");
        write(&dir, "other.txt", "x");
        write(&dir, "build/out.o", "x");
        write(&dir, "scratch/notes.txt", "x");
        // Whatever the agent does to its own repository is irrelevant.
        user_git(&dir, &["add", "-A"]);
        user_git(&dir, &["commit", "-qm", "mine"]);

        let proposal = sample
            .hub
            .collect(&dir, &sample.base, &scope(&["src"]))
            .await
            .unwrap();
        assert_eq!(proposal.files, ["src/a.txt", "src/new.txt"]);
        assert_eq!(proposal.restored, ["tests/extra.txt", "tests/t.txt"]);
        assert_eq!(proposal.out_of_scope, ["other.txt"]);
        assert_eq!(proposal.ignored, ["build/", "scratch/"]);

        // The proposal carries the original test, not the edited one.
        let paths: Vec<String> = ["tests/t.txt", "src/a.txt"].map(String::from).to_vec();
        let out = sample.root.join("out");
        sample
            .hub
            .export(&proposal.tree, &paths, &out)
            .await
            .unwrap();
        assert_eq!(
            fs::read_to_string(out.join("tests/t.txt")).unwrap(),
            "expect two\n"
        );
        assert_eq!(
            fs::read_to_string(out.join("src/a.txt")).unwrap(),
            "one\nTWO\nTHREE\n"
        );

        // Sending it back undoes exactly the forbidden part.
        let mut forbidden = proposal.restored.clone();
        forbidden.extend(proposal.out_of_scope);
        sample
            .hub
            .put_back(&dir, &sample.base, &forbidden)
            .await
            .unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("tests/t.txt")).unwrap(),
            "expect two\n"
        );
        assert!(!dir.join("tests/extra.txt").exists());
        assert!(!dir.join("other.txt").exists());
        assert!(dir.join("src/new.txt").exists());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_hostile_directory_cannot_run_programs_or_smuggle_files() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let sample = sample().await;
        let dir = sample.root.join("tree");
        sample.hub.make_tree(&dir, &sample.base).await.unwrap();
        let trap = sample.root.join("trap");
        let script = sample.root.join("trap.sh");
        fs::write(&script, format!("#!/bin/sh\ntouch {}\n", trap.display())).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let config = fs::read_to_string(dir.join(".git/config")).unwrap();
        fs::write(
            dir.join(".git/config"),
            format!(
                "{config}[core]\n\tfsmonitor = {0}\n\thooksPath = {0}\n",
                script.display()
            ),
        )
        .unwrap();
        user_git(&dir, &["init", "-q", "src/nested"]);
        write(&dir, "src/nested/f", "x");
        user_git(&dir.join("src/nested"), &["add", "-A"]);
        user_git(&dir.join("src/nested"), &["commit", "-qm", "x"]);
        symlink("/etc/passwd", dir.join("src/absolute")).unwrap();
        symlink("../../outside", dir.join("src/climbing")).unwrap();
        symlink("a.txt", dir.join("src/fine")).unwrap();
        let _ = fs::remove_file(&trap);

        let proposal = sample
            .hub
            .collect(&dir, &sample.base, &scope(&["src"]))
            .await
            .unwrap();
        assert!(!trap.exists(), "git ran a program the agent chose");
        assert_eq!(proposal.files, ["src/fine"]);
        assert_eq!(
            proposal.out_of_scope.len(),
            3,
            "{:?}",
            proposal.out_of_scope
        );
        sample
            .hub
            .put_back(&dir, &sample.base, &proposal.out_of_scope)
            .await
            .unwrap();
        assert!(!dir.join("src/nested").exists());
        assert!(fs::symlink_metadata(dir.join("src/absolute")).is_err());
    }

    #[tokio::test]
    async fn merges_what_fits_and_names_what_does_not() {
        let sample = sample().await;
        let mut commits = Vec::new();
        for (name, path, text) in [
            ("t1", "src/a.txt", "ONE\nTWO\nthree\n"),
            ("t2", "src/b.txt", "new\n"),
            ("t3", "src/a.txt", "uno\nTWO\nthree\n"),
        ] {
            let dir = sample.root.join(name);
            sample.hub.make_tree(&dir, &sample.base).await.unwrap();
            write(&dir, path, text);
            let proposal = sample
                .hub
                .collect(&dir, &sample.base, &scope(&["src"]))
                .await
                .unwrap();
            commits.push(
                sample
                    .hub
                    .commit(&proposal.tree, Some(&sample.base), name)
                    .await
                    .unwrap(),
            );
        }
        let merge = |theirs: String| sample.hub.merge(&sample.base, &commits[0], theirs.leak());
        assert!(matches!(
            merge(commits[1].clone()).await.unwrap(),
            Merge::Clean { .. }
        ));
        assert_eq!(
            merge(commits[2].clone()).await.unwrap(),
            Merge::Conflict {
                files: vec!["src/a.txt".to_string()]
            }
        );
    }

    #[test]
    fn a_project_falls_into_parts() {
        let files = [
            "README.md",
            "docs/a.md",
            "docs/more/b.md",
            "packages/web/index.ts",
            "packages/web/src/app.ts",
            "packages/api/main.ts",
        ];
        let parts = parts_of(files.into_iter());
        let parts: Vec<(&str, usize)> = parts.iter().map(|(p, n)| (p.as_str(), *n)).collect();
        assert_eq!(
            parts,
            [("docs", 2), ("packages/api", 1), ("packages/web", 2)]
        );
    }

    #[tokio::test]
    async fn a_reused_directory_is_clean_except_for_the_cache() {
        let sample = sample().await;
        let dir = sample.root.join("slot.1");
        sample.hub.make_tree(&dir, &sample.base).await.unwrap();
        write(&dir, "src/a.txt", "changed by a test\n");
        write(&dir, "left/over.txt", "x");
        write(&dir, "build/cache.o", "x");
        write(&dir, "target/cache.o", "x");
        fs::remove_file(dir.join("notes.txt")).unwrap();
        sample
            .hub
            .fill_tree(&dir, &sample.base, &sample.base)
            .await
            .unwrap();
        sample
            .hub
            .clean_tree(&dir, &["target".to_string()], true)
            .await
            .unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("src/a.txt")).unwrap(),
            "one\nTWO\nthree\n"
        );
        assert!(dir.join("notes.txt").exists());
        assert!(!dir.join("left").exists() && !dir.join("build").exists());
        assert!(dir.join("target/cache.o").exists());
        // Another slot whose name differs only after the dot is separate.
        assert_ne!(index_path(&dir), index_path(&sample.root.join("slot.2")));
    }

    #[tokio::test]
    async fn can_check_out_only_some_folders() {
        let sample = sample().await;
        let hub = Hub::create(
            sample.root.join("sparse.git"),
            &sample.project,
            &["src".to_string()],
            vec![],
        )
        .await
        .unwrap();
        let snapshot = hub.snapshot(&sample.project).await.unwrap();
        let base = hub.commit(&snapshot.tree, None, "base").await.unwrap();
        let dir = sample.root.join("sparse");
        hub.make_tree(&dir, &base).await.unwrap();
        assert!(dir.join("src/a.txt").exists() && !dir.join("tests").exists());
        write(&dir, "src/b.txt", "x");
        let proposal = hub.collect(&dir, &base, &scope(&["src"])).await.unwrap();
        // Folders that were never checked out are not "deleted".
        assert_eq!(proposal.files, ["src/b.txt"]);
        assert!(proposal.restored.is_empty() && proposal.out_of_scope.is_empty());
    }

    #[test]
    fn recognizes_secrets_but_not_their_examples() {
        for secret in [
            ".env",
            "a/.env.local",
            "deploy/server.pem",
            "distribution.key",
        ] {
            assert!(looks_like_a_secret(secret), "{secret}");
        }
        for fine in [".env.example", "environment.ts", "src/keys.rs", "id.txt"] {
            assert!(!looks_like_a_secret(fine), "{fine}");
        }
    }

    #[test]
    fn a_title_is_one_line_that_ends_after_a_word() {
        assert_eq!(headline("\n Fix it \nand more"), "Fix it");
        let long = headline(&"some words, ".repeat(20));
        assert!(long.ends_with(", some…") && long.len() <= 83, "{long}");
        // No spaces, and twice as wide.
        let long = headline(&"加五個功能，".repeat(20));
        assert_eq!(long.chars().count(), 41, "{long}");
        assert!(long.ends_with("加五個功…"), "{long}");
        // The only space stands far in front.
        let long = headline(&("CSV ".to_string() + &"字".repeat(90)));
        assert!(long.chars().count() > 30, "{long}");

        let words = format!("\nIt cannot work.\n\n**Why:** x\n\n{}", "long ".repeat(90));
        assert_eq!(opening(&words), "It cannot work.\n\n**Why:** x");
        assert!(opening(&words[30..]).ends_with("long…"));
    }

    #[test]
    fn shortens_the_middle_without_breaking_characters() {
        let text = "頭".repeat(50) + &"尾".repeat(50);
        let short = shorten(&text, 40);
        assert!(short.starts_with('頭') && short.ends_with('尾'));
        assert!(short.contains("cut"));
        assert_eq!(shorten("short", 40), "short");
    }
}
