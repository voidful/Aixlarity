//! One program behind all pages: starting it again gives another link into the first.
//!
//! A second program would not have the API key that the user gave to the first. And in
//! a codespace the editor starts it whenever somebody comes back.
//!
//! Whoever comes second leaves a code of their own making at the door, and the first
//! takes it in like those that it has handed out itself. For a moment, what lies there
//! opens the screen. So no cage lets agents see this folder, see `DOOR` in the core.

use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use aixlarity_core::goals::sandbox::{in_home, DOOR};
use tokio::time::sleep;

/// How often the first one looks.
pub const LOOK: Duration = Duration::from_millis(250);
const KNOCK: &str = "knock-";

/// What the start of this program finds.
#[derive(Debug)]
pub enum Entrance {
    First(Door),
    /// Another one runs. It has taken in `code`.
    Second {
        code: String,
        origin: String,
        busy: bool,
    },
}

/// Held by the program that serves all pages, until it ends.
#[derive(Debug)]
pub struct Door {
    folder: PathBuf,
    _lock: File,
}

pub fn random() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

impl Entrance {
    pub async fn find() -> io::Result<Self> {
        let folder = in_home(DOOR).ok_or_else(|| io::Error::other("no home folder"))?;
        Self::find_in(&folder).await
    }

    async fn find_in(folder: &Path) -> io::Result<Self> {
        // The other one may be about to end, so try more than once.
        for _ in 0..5 {
            if let Some(door) = Door::take(folder)? {
                return Ok(Self::First(door));
            }
            let code = random();
            let knock = folder.join(format!("{KNOCK}{code}"));
            File::create(&knock)?;
            for _ in 0..20 {
                sleep(LOOK / 2).await;
                if !knock.exists() {
                    let answer = fs::read_to_string(answer(folder))?;
                    let (origin, busy) = answer.split_once('\n').unwrap_or((&answer, ""));
                    return Ok(Self::Second {
                        code,
                        origin: origin.to_string(),
                        busy: busy == "busy",
                    });
                }
            }
            let _ = fs::remove_file(knock);
        }
        Err(io::Error::other(
            "Aixlarity is running already but does not answer. End it, or start this one apart: \
             aixlarity ui --port 4768",
        ))
    }
}

fn answer(folder: &Path) -> PathBuf {
    folder.join("answer")
}

impl Door {
    fn take(folder: &Path) -> io::Result<Option<Self>> {
        make_private(folder)?;
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(folder.join("lock"))?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(Self {
                folder: folder.to_path_buf(),
                _lock: lock,
            })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(error),
        }
    }

    /// The codes that were left since the last look. Those who left them learn where
    /// the pages are, and whether agents are at work.
    pub fn answer(&self, origin: &str, busy: bool) -> Vec<String> {
        let names = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let mut codes: Vec<String> = names
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                name.strip_prefix(KNOCK).map(str::to_string)
            })
            .filter(|code| uuid::Uuid::try_parse(code).is_ok())
            .collect();
        let text = format!("{origin}\n{}", if busy { "busy" } else { "" });
        if codes.is_empty() || fs::write(answer(&self.folder), text).is_err() {
            return Vec::new();
        }
        codes.retain(|code| fs::remove_file(self.folder.join(format!("{KNOCK}{code}"))).is_ok());
        codes
    }
}

/// Other people on this computer may not look into it either.
fn make_private(folder: &Path) -> io::Result<()> {
    if folder.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(folder.parent().expect("it is inside a folder"))?;
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    match builder.create(folder) {
        // Two at the same time.
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_second_start_gets_a_link_into_the_first() {
        let folder = std::env::temp_dir().join(format!("aixlarity-door-{}", random()));
        let door = folder.join("door");
        let Entrance::First(first) = Entrance::find_in(&door).await.unwrap() else {
            panic!("nobody was here")
        };
        let origin = "http://127.0.0.1:4767";
        assert!(first.answer(origin, true).is_empty());
        // Nothing that anybody else has left opens the screen.
        fs::write(door.join(KNOCK), "").unwrap();
        fs::write(door.join("knock-knock"), "").unwrap();

        let second = tokio::spawn({
            let door = door.clone();
            async move { Entrance::find_in(&door).await.unwrap() }
        });
        let mut codes = Vec::new();
        while codes.is_empty() {
            sleep(Duration::from_millis(5)).await;
            codes = first.answer(origin, true);
        }
        let Entrance::Second {
            code,
            origin: told,
            busy,
        } = second.await.unwrap()
        else {
            panic!("the first one is still here")
        };
        assert_eq!((codes, told.as_str(), busy), (vec![code], origin, true));
        assert!(first.answer(origin, true).is_empty(), "a code counts once");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&door).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        drop(first);
        let next = Entrance::find_in(&door).await.unwrap();
        assert!(matches!(next, Entrance::First(_)), "it is free again");
        fs::remove_dir_all(folder).unwrap();
    }
}
