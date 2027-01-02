//! What goals take from the disk, and whether there is enough of it left.
//!
//! Every agent works in a copy of the project, so many agents fill a small disk
//! quickly. A full one breaks more than a goal: the user's other programs cannot save
//! any more. So a goal stops before that, and says why.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;

use serde::Serialize;

use super::repo::Hub;

/// Left for everything else on this computer.
pub const RESERVE: u64 = 1 << 30;

/// What the user should know before many agents start.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Room {
    /// The files that one agent gets.
    pub copy_bytes: u64,
    pub free_bytes: u64,
}

impl Room {
    pub async fn look(hub: &Hub, commit: &str, folders: &[String], at: &Path) -> Option<Self> {
        Some(Self {
            copy_bytes: hub.bytes_of(commit, folders).await.ok()?,
            free_bytes: free(at).await?,
        })
    }
}

/// Bytes on the disk. Copies that share their content with others are counted whole,
/// because no system says how much of them is shared.
pub fn size(folder: &Path) -> u64 {
    fn of(folder: &Path, seen: &mut HashSet<(u64, u64)>) -> u64 {
        let entries = fs::read_dir(folder).into_iter().flatten().flatten();
        entries
            .map(|entry| match entry.metadata() {
                Ok(it) if it.is_dir() => of(&entry.path(), seen),
                Ok(it) => of_file(&it, seen),
                Err(_) => 0,
            })
            .sum()
    }
    of(folder, &mut HashSet::new())
}

/// A file with two names is there once.
#[cfg(unix)]
fn of_file(file: &fs::Metadata, seen: &mut HashSet<(u64, u64)>) -> u64 {
    use std::os::unix::fs::MetadataExt;
    match file.nlink() < 2 || seen.insert((file.dev(), file.ino())) {
        true => file.blocks() * 512,
        false => 0,
    }
}

#[cfg(not(unix))]
fn of_file(file: &fs::Metadata, _: &mut HashSet<(u64, u64)>) -> u64 {
    file.len()
}

/// A workspace's copies live below HOME, not necessarily on the
/// project's volume (for example when the repo is on an external disk).
pub async fn workspace_free() -> Option<u64> {
    let home = crate::config::home_dir()?;
    let storage = home.join(".aixlarity").join("workspaces");
    free(if storage.is_dir() { &storage } else { &home }).await
}

/// Bytes that are left where this folder is. None: nobody can say.
pub async fn free(folder: &Path) -> Option<u64> {
    let mut command = tokio::process::Command::new("df");
    let output = command.arg("-Pk").arg(folder).output().await.ok()?;
    free_in(&String::from_utf8_lossy(&output.stdout))
}

/// `df -P` prints the same columns everywhere. The first can contain spaces, so count
/// from the one with the percent sign.
fn free_in(text: &str) -> Option<u64> {
    let words: Vec<&str> = text.lines().nth(1)?.split_whitespace().collect();
    let percent = words.iter().position(|word| {
        let number = word.strip_suffix('%');
        number.is_some_and(|number| number.parse::<u64>().is_ok())
    })?;
    let blocks: u64 = words.get(percent.checked_sub(1)?)?.parse().ok()?;
    Some(blocks * 1024)
}

/// Before another agent gets a copy.
pub async fn has_room(folder: &Path) -> io::Result<()> {
    match free(folder).await {
        Some(free) if free < RESERVE => Err(io::Error::other(format!(
            "only {} are free on the disk. Make room, then resume",
            said(free)
        ))),
        _ => Ok(()),
    }
}

/// `1.2 GB`, in powers of ten like Finder and most shops for disks.
pub fn said(bytes: u64) -> String {
    match bytes as f64 {
        bytes if bytes >= 1e9 => format!("{:.1} GB", bytes / 1e9),
        bytes => format!("{:.0} MB", (bytes / 1e6).max(1.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_df_prints() {
        let mac = "Filesystem   1024-blocks      Used Available Capacity  Mounted on\n\
                   /dev/disk3s5   971350180 700000000 250000000    74%    /System/Volumes/Data\n";
        assert_eq!(free_in(mac), Some(250_000_000 * 1024));
        let named = "Filesystem 1024-blocks Used Available Capacity Mounted on\n\
                     //me@host/My Files 100 60 40 60% /Volumes/100% mine\n";
        assert_eq!(free_in(named), Some(40 * 1024));
        assert_eq!(free_in("df: no such file\n"), None);
        assert_eq!(said(1_250_000_000), "1.2 GB");
        assert_eq!(said(4096), "1 MB");
    }

    #[tokio::test]
    async fn counts_files_once_and_finds_out_what_is_free() {
        let root = std::env::temp_dir().join(format!("aixlarity-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("a/b/large"), vec![7; 1 << 20]).unwrap();
        fs::hard_link(root.join("a/b/large"), root.join("again")).unwrap();
        let size = size(&root);
        assert!((1 << 20..3 << 19).contains(&size), "{size}");
        assert!(free(&root).await.unwrap() > 0);
        fs::remove_dir_all(root).unwrap();
    }
}
