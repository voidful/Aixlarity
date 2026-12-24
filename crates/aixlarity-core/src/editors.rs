//! The user's own editor, for reading what agents have made.
//!
//! People read code best where they always do. An editor that knows git shows the
//! changes, too, without anything from us. Only programs of this list are started, and
//! only with folders and files that belong to a goal: a page must not be a way to run
//! something else.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::Serialize;

use crate::config::home_dir;
use crate::programs;

/// Name, command in a terminal, and app on macOS.
const KNOWN: &[(&str, &str, &str)] = &[
    ("VS Code", "code", "Visual Studio Code"),
    ("Cursor", "cursor", "Cursor"),
    ("Zed", "zed", "Zed"),
    ("Windsurf", "windsurf", "Windsurf"),
    ("Antigravity", "antigravity", "Antigravity"),
    ("VSCodium", "codium", "VSCodium"),
    ("Sublime Text", "subl", "Sublime Text"),
    ("IntelliJ IDEA", "idea", "IntelliJ IDEA"),
    ("PyCharm", "pycharm", "PyCharm"),
    ("WebStorm", "webstorm", "WebStorm"),
    ("GoLand", "goland", "GoLand"),
    ("RustRover", "rustrover", "RustRover"),
];

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Editor {
    pub name: &'static str,
    #[serde(skip)]
    start: Start,
}

#[derive(Clone, Debug, PartialEq)]
enum Start {
    Program(PathBuf),
    /// On macOS most people never install the command for the terminal.
    App(PathBuf),
}

/// Those that are installed, in the order of [`KNOWN`].
pub fn found() -> Vec<Editor> {
    let path = std::env::split_paths(&programs::enriched_path()).collect::<Vec<_>>();
    let mut apps = Vec::new();
    if cfg!(target_os = "macos") {
        apps.push(PathBuf::from("/Applications"));
        apps.extend(home_dir().map(|home| home.join("Applications")));
    }
    found_in(&path, &apps)
}

fn found_in(path: &[PathBuf], apps: &[PathBuf]) -> Vec<Editor> {
    let find = |(name, command, app): &(&'static str, &str, &str)| {
        let app = apps.iter().map(|folder| folder.join(format!("{app}.app")));
        let app = app.clone().find(|app| app.is_dir()).map(|app| {
            // VS Code and its relatives bring their command along. It shows the file
            // in the window of the folder, and `open` does not promise that.
            let own = app.join("Contents/Resources/app/bin").join(command);
            match own.is_file() {
                true => Start::Program(own),
                false => Start::App(app),
            }
        });
        let program = path.iter().map(|folder| folder.join(command));
        let program = || program.clone().find(|it| it.is_file()).map(Start::Program);
        Some(Editor {
            name,
            start: app.or_else(program)?,
        })
    };
    KNOWN.iter().filter_map(find).collect()
}

/// Show a folder, and in it a file. Does not wait for the editor.
pub fn open(name: &str, folder: &Path, file: Option<&Path>) -> io::Result<()> {
    let editor = found().into_iter().find(|editor| editor.name == name);
    let editor = editor.ok_or_else(|| io::Error::other(format!("{name} is not installed here")))?;
    let mut command = editor.command(folder, file);
    command.stdin(Stdio::null()).stdout(Stdio::null());
    let mut child = command.stderr(Stdio::null()).spawn()?;
    // Whoever is not waited for stays in the list of processes.
    std::thread::spawn(move || child.wait());
    Ok(())
}

impl Editor {
    fn command(&self, folder: &Path, file: Option<&Path>) -> std::process::Command {
        let mut command = match &self.start {
            Start::Program(program) => std::process::Command::new(program),
            Start::App(app) => {
                let mut command = std::process::Command::new("/usr/bin/open");
                command.arg("-a").arg(app);
                command
            }
        };
        command.arg(folder).args(file);
        command
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn finds_what_is_installed_and_starts_nothing_else() {
        let root = std::env::temp_dir().join(format!("aixlarity-{}", uuid::Uuid::new_v4()));
        let (bin, apps) = (root.join("bin"), root.join("Applications"));
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(apps.join("Zed.app")).unwrap();
        let cursor = apps.join("Cursor.app/Contents/Resources/app/bin");
        fs::create_dir_all(&cursor).unwrap();
        fs::write(cursor.join("cursor"), "").unwrap();
        for program in ["code", "zed", "rm"] {
            fs::write(bin.join(program), "").unwrap();
        }
        let editors = found_in(std::slice::from_ref(&bin), std::slice::from_ref(&apps));
        let names: Vec<&str> = editors.iter().map(|editor| editor.name).collect();
        assert_eq!(names, ["VS Code", "Cursor", "Zed"]);

        let words = |editor: &Editor| -> Vec<String> {
            let command = editor.command(Path::new("/a b"), Some(Path::new("/a b/c.rs")));
            let words = std::iter::once(command.get_program()).chain(command.get_args());
            words.map(|it| it.to_string_lossy().into_owned()).collect()
        };
        let code = bin.join("code").to_string_lossy().into_owned();
        assert_eq!(words(&editors[0]), [&code, "/a b", "/a b/c.rs"]);
        let cursor = cursor.join("cursor").to_string_lossy().into_owned();
        assert_eq!(words(&editors[1]), [&cursor, "/a b", "/a b/c.rs"]);
        let zed = apps.join("Zed.app").to_string_lossy().into_owned();
        assert_eq!(
            words(&editors[2]),
            ["/usr/bin/open", "-a", &zed, "/a b", "/a b/c.rs"]
        );
        assert!(open("rm", &root, None).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
