//! Submodules: other repositories that a project keeps inside of itself.
//!
//! An agent whose `vendor/parser` is an empty folder can neither build the project
//! nor read what it calls. So every directory gets the files of the commit that the
//! project names, taken from the user's own copy, without a network.
//!
//! They are there to be read and built. A change inside belongs to another repository,
//! with its own history and often its own owners, so it cannot become part of a ticket:
//! it is refused with that reason instead of getting lost.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{beside, copy_index, Git, Hub, Project};

const LIST: &str = "info/submodules.json";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Submodules(Vec<Submodule>);

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Submodule {
    /// From the top of the project, also for one inside of another.
    path: String,
    /// The user's own copy. Only read.
    repository: PathBuf,
    commit: String,
}

/// What became of the submodules of a new goal.
#[derive(Debug, Default)]
pub struct Kept {
    pub paths: Vec<String>,
    /// With what the user can do about it.
    pub missing: Vec<String>,
}

impl Hub {
    /// Remember where the submodules of `links` (path and commit) have their files.
    /// `belongs` says which places a directory has at all.
    pub async fn keep_submodules(
        &mut self,
        project: &Project,
        links: &[(String, String)],
        belongs: impl Fn(&str) -> bool,
    ) -> io::Result<Kept> {
        let mut kept = Kept::default();
        let mut found = Vec::new();
        let mut open: Vec<(String, String)> = links.iter().rev().cloned().collect();
        while let Some((path, commit)) = open.pop() {
            if !belongs(&path) {
                continue;
            }
            let Some(repository) = repository_of(&project.root.join(&path)).await else {
                kept.missing.push(format!(
                    "{path} (a submodule that is not here yet; to get it: git submodule update --init --recursive)"
                ));
                continue;
            };
            let inner = Git::new(&project.root)
                .in_repository(&repository)
                .args(["ls-tree", "-r", "-z", &commit]);
            let Ok(listing) = inner.text().await else {
                kept.missing.push(format!(
                    "{path} (a submodule without the commit that the project names; to get it: git submodule update --recursive)"
                ));
                continue;
            };
            for (inside, commit) in links_in(&listing).into_iter().rev() {
                open.push((format!("{path}/{inside}"), commit));
            }
            kept.paths.push(path.clone());
            found.push(Submodule {
                path,
                repository,
                commit,
            });
        }
        if !found.is_empty() {
            let list = serde_json::to_vec(&found)?;
            fs::write(self.git_dir.join(LIST), list)?;
        }
        self.submodules = Submodules(found);
        Ok(kept)
    }
}

/// `160000 commit <id>\t<path>` in what `ls-tree` and `ls-files --stage` print.
pub(super) fn links_in(listing: &str) -> Vec<(String, String)> {
    let links = listing.split('\0').filter_map(|entry| {
        let (about, path) = entry.strip_prefix("160000 ")?.split_once('\t')?;
        let id = about.split(' ').find(|word| word.len() >= 40)?;
        Some((path.to_string(), id.to_string()))
    });
    links.collect()
}

/// A folder that was never filled lies in the project's own repository, and git
/// would answer with that one.
async fn repository_of(folder: &Path) -> Option<PathBuf> {
    if !folder.join(".git").exists() {
        return None;
    }
    let ask = ["rev-parse", "--absolute-git-dir"];
    let answer = Git::new(folder).args(ask).text().await.ok()?;
    Some(PathBuf::from(answer))
}

impl Submodules {
    pub fn open(git_dir: &Path) -> Self {
        let list = fs::read(git_dir.join(LIST)).unwrap_or_default();
        serde_json::from_slice(&list).unwrap_or_default()
    }

    /// Bring them in `dir` to the commits that the project names.
    pub async fn put(&self, dir: &Path) -> io::Result<()> {
        for (number, submodule) in self.0.iter().enumerate() {
            let folder = dir.join(&submodule.path);
            fs::create_dir_all(&folder)?;
            submodule
                .git(&folder, &index_of(dir, number))
                .args(["read-tree", "-u", "--reset", &submodule.commit])
                .text()
                .await?;
        }
        Ok(())
    }

    /// Remove what does not belong to them. With `ignored` off, build output stays.
    pub async fn clean(&self, dir: &Path, ignored: bool) -> io::Result<()> {
        for (number, submodule) in self.0.iter().enumerate() {
            let rest = if ignored { "-x" } else { "-q" };
            submodule
                .git(&dir.join(&submodule.path), &index_of(dir, number))
                .args(["clean", "-ffdq", rest])
                .text()
                .await?;
        }
        Ok(())
    }

    /// Files in them that are different in `dir`, each with the reason why that
    /// cannot be part of a ticket.
    pub async fn changed(&self, dir: &Path) -> io::Result<Vec<String>> {
        let mut changed = Vec::new();
        for (number, submodule) in self.0.iter().enumerate() {
            let folder = dir.join(&submodule.path);
            // Somebody may look at the same time.
            let name = format!("sub{number}-{}", uuid::Uuid::new_v4().simple());
            let index = beside(dir, &name);
            copy_index(&index_of(dir, number), &index)?;
            let git = || submodule.git(&folder, &index);
            let result = async {
                // An agent may have removed the folder. Then all of it is different.
                fs::create_dir_all(&folder)?;
                let different = ["diff", "--name-only", "-z", "--no-ext-diff"];
                let different = git().args(different).args(["--ignore-submodules=all"]);
                let new = ["ls-files", "--others", "--exclude-standard", "-z"];
                Ok::<_, io::Error>(different.text().await? + "\0" + &git().args(new).text().await?)
            };
            let result = result.await;
            let _ = fs::remove_file(&index);
            let path = &submodule.path;
            for file in result?.split('\0').filter(|file| !file.is_empty()) {
                changed.push(format!(
                    "{path}/{file} (in the submodule {path}, which is another repository)"
                ));
            }
        }
        Ok(changed)
    }

    /// Whether `path` lies in one of them.
    pub fn have(&self, path: &str) -> bool {
        let inside = |known: &Submodule| {
            let rest = path.strip_prefix(known.path.as_str());
            rest.is_some_and(|rest| rest.starts_with('/'))
        };
        self.0.iter().any(inside)
    }
}

/// Next to the directory, where its agent cannot reach it.
fn index_of(dir: &Path, number: usize) -> PathBuf {
    beside(dir, &format!("sub{number}.index"))
}

impl Submodule {
    fn git(&self, folder: &Path, index: &Path) -> Git {
        let mut git = Git::new(folder)
            .in_repository(&self.repository)
            .env("GIT_INDEX_FILE", index);
        git.work_tree = folder.to_path_buf();
        git
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{user_git, write, Sample};
    use super::super::{Hub, Project};
    use super::*;
    use crate::goals::scope::Scope;

    /// A project with `vendor/parser`, which has a `deep` one of its own, and
    /// `vendor/gone`, which was never fetched.
    async fn sample() -> (Sample, Kept) {
        let root = std::env::temp_dir().join(format!("aixlarity-sub-{}", uuid::Uuid::new_v4()));
        let make = |name: &str| {
            let dir = root.join(name);
            fs::create_dir_all(&dir).unwrap();
            user_git(&dir, &["init", "-q", "-b", "main"]);
            write(&dir, "lib.txt", &format!("{name}\n"));
            write(&dir, ".gitignore", "built/\n");
            user_git(&dir, &["add", "-A"]);
            user_git(&dir, &["commit", "-qm", "first"]);
            dir
        };
        let add = |to: &Path, from: &Path, path: &str| {
            let from = from.to_str().unwrap();
            let allow = "protocol.file.allow=always";
            user_git(to, &["-c", allow, "submodule", "add", "-q", from, path]);
            let update = ["submodule", "update", "-q", "--init", "--recursive"];
            user_git(to, &[&["-c", allow][..], &update].concat());
            user_git(to, &["commit", "-qam", "a submodule"]);
        };
        let (deep, parser, gone, user) = (make("deep"), make("parser"), make("gone"), make("user"));
        add(&parser, &deep, "deep");
        add(&user, &parser, "vendor/parser");
        add(&user, &gone, "vendor/gone");
        user_git(
            &user,
            &["submodule", "deinit", "-q", "-f", "--", "vendor/gone"],
        );

        let project = Project::find(&user).await.unwrap();
        let mut hub = Hub::create(root.join("hub.git"), &project, &[], Vec::new())
            .await
            .unwrap();
        let snapshot = hub.snapshot(&project).await.unwrap();
        let kept = hub.keep_submodules(&project, &snapshot.links, |_| true);
        let kept = kept.await.unwrap();
        let base = hub.commit(&snapshot.tree, None, "base").await.unwrap();
        // As a later run of the program finds it.
        let hub = Hub::open(root.join("hub.git"));
        let sample = Sample {
            root,
            project,
            hub,
            base,
        };
        (sample, kept)
    }

    #[tokio::test]
    async fn agents_get_the_files_of_submodules() {
        let (sample, kept) = sample().await;
        assert_eq!(kept.paths, ["vendor/parser", "vendor/parser/deep"]);
        assert_eq!(kept.missing.len(), 1);
        assert!(kept.missing[0].starts_with("vendor/gone (a submodule that is not here yet"));

        let dir = sample.root.join("tree");
        sample.hub.make_tree(&dir, &sample.base).await.unwrap();
        let read = |path: &str| fs::read_to_string(dir.join(path)).unwrap_or_default();
        assert_eq!(read("vendor/parser/lib.txt"), "parser\n");
        assert_eq!(read("vendor/parser/deep/lib.txt"), "deep\n");
        assert!(!dir.join("vendor/parser/.git").exists());

        // Nothing of the user's changes, and nothing here looks changed.
        let user = &sample.project.root;
        assert_eq!(user_git(user, &["status", "--porcelain"]), "");
        let all = Scope::new(&["**".into()], &[], &[]).unwrap();
        let proposal = sample.hub.collect(&dir, &sample.base, &all).await.unwrap();
        assert!(proposal.files.is_empty() && proposal.out_of_scope.is_empty());
    }

    #[tokio::test]
    async fn a_change_in_a_submodule_is_refused_and_not_lost() {
        let (sample, _) = sample().await;
        let dir = sample.root.join("tree");
        sample.hub.make_tree(&dir, &sample.base).await.unwrap();
        write(&dir, "lib.txt", "mine\n");
        write(&dir, "vendor/parser/lib.txt", "PARSER\n");
        write(&dir, "vendor/parser/deep/new.txt", "new\n");
        write(&dir, "vendor/parser/built/x.o", "output\n");
        let all = Scope::new(&["**".into()], &[], &[]).unwrap();
        let hub = &sample.hub;
        let proposal = hub.collect(&dir, &sample.base, &all).await.unwrap();
        assert_eq!(proposal.files, ["lib.txt"]);
        let refused: Vec<&str> = proposal
            .out_of_scope
            .iter()
            .map(|path| path.split(" (").next().unwrap())
            .collect();
        assert_eq!(
            refused,
            ["vendor/parser/lib.txt", "vendor/parser/deep/new.txt"]
        );

        hub.put_back(&dir, &sample.base, &proposal.out_of_scope)
            .await
            .unwrap();
        let read = |path: &str| fs::read_to_string(dir.join(path)).ok();
        assert_eq!(read("vendor/parser/lib.txt").unwrap(), "parser\n");
        assert_eq!(read("vendor/parser/deep/new.txt"), None);
        assert_eq!(read("vendor/parser/built/x.o").unwrap(), "output\n");
        assert_eq!(read("lib.txt").unwrap(), "mine\n");

        // As new for the next check.
        hub.renew_tree(&dir, &sample.base, &sample.base, &[])
            .await
            .unwrap();
        assert_eq!(read("vendor/parser/built/x.o"), None);
        assert_eq!(read("vendor/parser/deep/lib.txt").unwrap(), "deep\n");
    }
}
