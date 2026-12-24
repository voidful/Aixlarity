//! Which project to work on: those opened before, and any folder of this computer.
//!
//! A program that was started from an icon has no current folder that means
//! anything, so the main screen has to ask. And a web page gets no paths out of the
//! system's own file dialog, which is why folders are listed here.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::config::home_dir;

/// More than anybody looks through.
const REMEMBERED: usize = 30;
const LONGEST_LISTING: usize = 2_000;
/// macOS guards these with a question. Looking into them only to draw a mark would
/// ask the user for something that nobody needs yet.
const GUARDED: &[&str] = &[
    "Desktop",
    "Documents",
    "Downloads",
    "Library",
    "Movies",
    "Music",
    "Pictures",
];

/// Projects that the user opened, newest first. One path per line, like the list of
/// trusted folders, so that people can read and change it by hand.
#[derive(Clone, Debug)]
pub struct Recent {
    file: PathBuf,
}

impl Recent {
    pub fn new(config_home: &Path) -> Self {
        Self {
            file: config_home.join("recent-projects.txt"),
        }
    }

    /// Only those that are still there.
    pub fn list(&self) -> Vec<PathBuf> {
        let mut paths = self.read();
        paths.retain(|path| path.is_dir());
        paths
    }

    pub fn add(&self, project: &Path) -> io::Result<()> {
        let mut paths = self.read();
        if paths.first().is_some_and(|first| first == project) {
            return Ok(());
        }
        paths.retain(|path| path != project);
        paths.insert(0, project.to_path_buf());
        self.write(&paths)
    }

    /// The project itself and its goals stay where they are.
    pub fn remove(&self, project: &Path) -> io::Result<()> {
        let mut paths = self.read();
        paths.retain(|path| path != project);
        self.write(&paths)
    }

    fn read(&self) -> Vec<PathBuf> {
        let text = fs::read_to_string(&self.file).unwrap_or_default();
        let lines = text.lines().filter(|line| !line.is_empty());
        lines.map(PathBuf::from).collect()
    }

    fn write(&self, paths: &[PathBuf]) -> io::Result<()> {
        let lines = paths.iter().filter_map(|path| path.to_str());
        // A name can contain a line break. Such a folder has to be looked for again.
        let lines = lines.filter(|line| !line.contains(['\n', '\r']));
        let text: String = lines
            .take(REMEMBERED)
            .map(|line| format!("{line}\n"))
            .collect();
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder)?;
        }
        // Another window may read it at this moment.
        let draft = self.file.with_extension("new");
        fs::write(&draft, text)?;
        fs::rename(draft, &self.file)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Folder {
    pub name: String,
    pub path: PathBuf,
    /// Has a git repository of its own.
    pub repository: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Listing {
    pub path: PathBuf,
    /// The folder around it, unless there is none.
    pub above: Option<PathBuf>,
    pub repository: bool,
    pub folders: Vec<Folder>,
}

/// The folders in `path`, without the hidden ones. `None`: in the user's home.
pub fn browse(path: Option<&Path>) -> io::Result<Listing> {
    let home = home_dir();
    let path = match path {
        Some(path) => std::path::absolute(path)?,
        None => home.clone().unwrap_or_else(|| PathBuf::from("/")),
    };
    let at_home = home.is_some_and(|home| home == path);
    let mut folders = Vec::new();
    for entry in fs::read_dir(&path)?.flatten() {
        // What is no text cannot be sent to a page and back.
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let path = entry.path();
        if name.starts_with('.') || !path.is_dir() {
            continue;
        }
        let guarded = at_home && GUARDED.contains(&name.as_str());
        folders.push(Folder {
            repository: !guarded && is_repository(&path),
            name,
            path,
        });
        if folders.len() == LONGEST_LISTING {
            break;
        }
    }
    folders.sort_by_key(|folder| folder.name.to_lowercase());
    Ok(Listing {
        above: path.parent().map(Path::to_path_buf),
        repository: is_repository(&path),
        path,
        folders,
    })
}

/// A file instead of a folder is how git marks linked worktrees and submodules.
fn is_repository(path: &Path) -> bool {
    path.join(".git").exists()
}

pub fn name(project: &Path) -> String {
    let name = project.file_name().unwrap_or(project.as_os_str());
    name.to_string_lossy().into_owned()
}

/// Where new projects go if the user does not say.
pub fn shelf() -> PathBuf {
    // In a GitHub Codespace only this folder outlives a rebuild of the machine.
    let codespace = Path::new("/workspaces");
    if std::env::var_os("CODESPACES").is_some() && codespace.is_dir() {
        return codespace.to_path_buf();
    }
    home_dir().unwrap_or_default().join("Aixlarity")
}

/// Begin a git repository in a folder that has none.
pub async fn begin(folder: &Path) -> io::Result<()> {
    let mut git = tokio::process::Command::from(crate::programs::command("git"));
    git.args(["init", "--quiet"]).current_dir(folder);
    let output = git.output().await?;
    if output.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&output.stderr);
    Err(io::Error::other(why.trim().to_string()))
}

/// Something to try things in, for whoever has no project at hand. Returns whether
/// it was made just now, and so contains nothing but what is written here.
pub async fn example() -> io::Result<(PathBuf, bool)> {
    let folder = shelf().join("example");
    if folder.join(".git").exists() {
        return Ok((folder, false));
    }
    if folder.exists() {
        let taken = format!("{} exists and is something else", folder.display());
        return Err(io::Error::other(taken));
    }
    fs::create_dir_all(&folder)?;
    fs::write(
        folder.join("README.md"),
        "# Example\n\nA project to try Aixlarity in. Delete it whenever you like.\n",
    )?;
    begin(&folder).await?;
    Ok((folder, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Room(PathBuf);

    impl Room {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!("aixlarity-{}", uuid::Uuid::new_v4()));
            fs::create_dir_all(&root).unwrap();
            Self(root)
        }

        fn folder(&self, path: &str) -> PathBuf {
            let folder = self.0.join(path);
            fs::create_dir_all(&folder).unwrap();
            folder
        }
    }

    impl Drop for Room {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn remembers_what_was_opened_last() {
        let room = Room::new();
        let recent = Recent::new(&room.0.join("config"));
        assert!(recent.list().is_empty());
        let [a, b, gone] = ["a", "b", "gone"].map(|name| room.folder(name));
        for project in [&a, &gone, &b, &a, &a] {
            recent.add(project).unwrap();
        }
        fs::remove_dir(&gone).unwrap();
        assert_eq!(recent.list(), [a.clone(), b.clone()]);
        recent.remove(&a).unwrap();
        assert_eq!(recent.list(), [b]);
        for i in 0..REMEMBERED + 5 {
            recent.add(&room.folder(&format!("p{i}"))).unwrap();
        }
        assert_eq!(recent.list().len(), REMEMBERED);
    }

    #[test]
    fn lists_folders_and_marks_repositories() {
        let room = Room::new();
        room.folder("zebra/.git");
        room.folder("Apple");
        room.folder(".hidden");
        fs::write(room.0.join("a file"), "").unwrap();
        let listing = browse(Some(&room.0)).unwrap();
        let found: Vec<(&str, bool)> = listing
            .folders
            .iter()
            .map(|folder| (folder.name.as_str(), folder.repository))
            .collect();
        assert_eq!(found, [("Apple", false), ("zebra", true)]);
        assert_eq!(listing.above.as_deref(), room.0.parent());
        assert!(!listing.repository);
        assert!(browse(Some(&room.0.join("zebra"))).unwrap().repository);
        assert!(browse(Some(&room.0.join("nothing"))).is_err());
        assert!(browse(None).is_ok());
    }

    #[tokio::test]
    async fn begins_a_repository() {
        let room = Room::new();
        begin(&room.0).await.unwrap();
        assert!(browse(Some(&room.0)).unwrap().repository);
    }
}
