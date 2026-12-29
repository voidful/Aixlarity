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
const END: &str = "end";
/// Agents save what they have before they stop, and that takes a moment.
const ENDS_WITHIN: Duration = Duration::from_secs(40);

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
    lock: File,
}

impl Drop for Door {
    fn drop(&mut self) {
        // Closing this handle alone can leave the lock in a child between
        // fork and exec. A new launcher must see that the server has ended.
        let _ = self.lock.unlock();
    }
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

/// Whether somebody is behind the door.
pub fn is_taken() -> io::Result<bool> {
    let folder = in_home(DOOR).ok_or_else(|| io::Error::other("no home folder"))?;
    Ok(Door::take(&folder)?.is_none())
}

/// Ask the program behind the door to end, and wait until it has. False: nobody was
/// there.
pub async fn end() -> io::Result<bool> {
    let folder = in_home(DOOR).ok_or_else(|| io::Error::other("no home folder"))?;
    end_in(&folder, ENDS_WITHIN).await
}

async fn end_in(folder: &Path, patience: Duration) -> io::Result<bool> {
    if Door::take(folder)?.is_some() {
        return Ok(false);
    }
    File::create(folder.join(END))?;
    let begun = std::time::Instant::now();
    while begun.elapsed() < patience {
        sleep(LOOK).await;
        if Door::take(folder)?.is_some() {
            return Ok(true);
        }
    }
    let _ = fs::remove_file(folder.join(END));
    Err(io::Error::other("Aixlarity runs, but it does not end"))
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
            Ok(()) => {
                // Meant for somebody who is gone.
                let _ = fs::remove_file(folder.join(END));
                Ok(Some(Self {
                    folder: folder.to_path_buf(),
                    lock,
                }))
            }
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(error),
        }
    }

    pub fn should_end(&self) -> bool {
        self.folder.join(END).exists()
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
pub fn make_private(folder: &Path) -> io::Result<()> {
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

    #[cfg(unix)]
    #[test]
    fn a_child_inheriting_the_file_does_not_keep_the_door_locked() {
        let folder = std::env::temp_dir().join(format!("aixlarity-door-{}", random()));
        let first = Door::take(&folder).unwrap().unwrap();
        // Simulate the shared file description between fork and exec in a
        // concurrent launcher, without forking a multithreaded test process.
        let inherited = first.lock.try_clone().unwrap();
        drop(first);
        let next = Door::take(&folder).unwrap();
        drop(inherited);
        assert!(next.is_some());
        drop(next);
        fs::remove_dir_all(folder).unwrap();
    }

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
        assert!(!first.should_end());
        let ends = tokio::spawn({
            let door = door.clone();
            async move { end_in(&door, Duration::from_secs(60)).await.unwrap() }
        });
        while !first.should_end() {
            sleep(Duration::from_millis(5)).await;
        }
        drop(first);
        assert!(ends.await.unwrap(), "it was here, and it has ended");
        assert!(
            !end_in(&door, LOOK).await.unwrap(),
            "nobody is here any more"
        );
        let next = Entrance::find_in(&door).await.unwrap();
        assert!(matches!(next, Entrance::First(_)), "it is free again");
        // NFS keeps an unlinked lock file in the directory until it is closed.
        drop(next);
        fs::remove_dir_all(folder).unwrap();
    }
}
