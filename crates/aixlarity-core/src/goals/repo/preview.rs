//! Human review has a different size limit from an exported patch. Keeping
//! the start and end of a whole patch can join two unrelated files in the
//! middle of one hunk. Keep a separate, line-aligned prefix for each file.

use std::io;

use serde::Serialize;

use super::{failed, Hub};

#[derive(Default, Serialize)]
pub struct Preview {
    pub diff: String,
    pub file_index: Vec<Entry>,
    pub truncated: bool,
}

#[derive(Serialize)]
pub struct Entry {
    pub name: String,
    // Git prints two dashes for binary files. The counts describe the
    // entire change, regardless of the number of lines kept for display.
    pub added: Option<usize>,
    pub removed: Option<usize>,
    pub shown: usize,
    pub truncated: bool,
}

impl Hub {
    pub async fn preview(&self, from: &str, to: &str, limit: usize) -> io::Result<Preview> {
        // Get paths, totals and text in exactly the same order. --numstat -z
        // keeps literal tabs, quotes and non-ASCII names. Binary contents have
        // no place in the page. Hub::patch still exports them for git apply.
        let bytes = self
            .git()
            .args([
                "diff-tree",
                "-r",
                "--numstat",
                "-z",
                "--no-renames",
                "--no-color",
                "--no-ext-diff",
                "--no-textconv",
                "-p",
                from,
                to,
            ])
            .bytes()
            .await?;
        Preview::read(&bytes, limit)
    }
}

fn invalid() -> io::Error {
    failed("Could not match the changed files to the preview. Reload the result.")
}

impl Preview {
    fn read(bytes: &[u8], limit: usize) -> io::Result<Self> {
        if bytes.is_empty() {
            return Ok(Self::default());
        }
        let end = bytes
            .windows(2)
            .position(|pair| pair == [0, 0])
            .ok_or_else(invalid)?;
        let stats = std::str::from_utf8(&bytes[..end]).map_err(|_| invalid())?;
        let patch = String::from_utf8_lossy(&bytes[end + 2..]);
        let sections = sections(&patch)?;
        if stats.split('\0').count() != sections.len() {
            return Err(invalid());
        }
        let cap = share(&sections, limit);
        let mut view = Self::default();
        for (stat, part) in stats.split('\0').zip(sections) {
            let mut fields = stat.splitn(3, '\t');
            let (added, removed) = match (fields.next(), fields.next()) {
                (Some("-"), Some("-")) => (None, None),
                (Some(a), Some(r)) => (
                    Some(a.parse().map_err(|_| invalid())?),
                    Some(r.parse().map_err(|_| invalid())?),
                ),
                _ => return Err(invalid()),
            };
            let name = fields
                .next()
                .filter(|name| !name.is_empty())
                .ok_or_else(invalid)?;
            let clipped = part.len() > cap;
            let prefix = if clipped {
                // A long single line may not fit, even though its path does.
                let end = part.as_bytes()[..cap]
                    .iter()
                    .rposition(|&byte| byte == b'\n');
                &part[..end.map_or(0, |at| at + 1)]
            } else {
                part
            };
            view.diff.push_str(prefix);
            view.truncated |= clipped;
            view.file_index.push(Entry {
                name: name.to_string(),
                added,
                removed,
                shown: prefix.lines().count(),
                truncated: clipped,
            });
        }
        Ok(view)
    }
}

/// A change of file type produces a deletion and an addition under
/// identical headers. Git counts that pair as one entry in --numstat.
fn sections(patch: &str) -> io::Result<Vec<&str>> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut header = "";
    let mut offset = 0;
    for line in patch.split_inclusive('\n') {
        if line.starts_with("diff --git ") && line != header {
            if offset != 0 {
                parts.push(&patch[start..offset]);
            }
            header = line;
            start = offset;
        }
        offset += line.len();
    }
    if header.is_empty() || !patch.starts_with("diff --git ") {
        return Err(invalid());
    }
    parts.push(&patch[start..]);
    Ok(parts)
}

/// Small files can use their full length. Divide what remains among the
/// larger ones so the first long file cannot hide every file after it.
fn share(parts: &[&str], mut remaining: usize) -> usize {
    let mut sizes = parts.iter().map(|part| part.len()).collect::<Vec<_>>();
    sizes.sort_unstable();
    for (index, size) in sizes.into_iter().enumerate() {
        let cap = remaining / (parts.len() - index);
        if size > cap {
            return cap;
        }
        remaining -= size;
    }
    usize::MAX
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goals::repo::tests::{sample, user_git, write};

    #[tokio::test]
    async fn one_large_file_does_not_borrow_lines_from_the_next_file() {
        let sample = sample().await;
        let user = &sample.project.root;
        let first = user_git(user, &["write-tree"]);
        let path = "a b/第一份\t\"報告.txt";
        write(user, path, &"內容\n".repeat(20_000));
        write(user, "b.bin", "a\0b");
        write(user, "c.txt", "diff --git a/fake b/fake\n最後一份\n");
        write(user, "d.txt", &"長".repeat(30_000));
        user_git(user, &["add", "--", path, "b.bin", "c.txt", "d.txt"]);
        let second = user_git(user, &["write-tree"]);
        let hub = &sample.hub;
        assert!(hub
            .preview(&first, &first, 2)
            .await
            .unwrap()
            .file_index
            .is_empty());
        let preview = hub.preview(&first, &second, 1000).await.unwrap();
        assert!(preview.truncated && preview.diff.len() <= 1000);
        assert_eq!(preview.file_index.len(), 4);
        let a = &preview.file_index[0];
        assert_eq!(a.name, path);
        assert!(a.truncated && a.shown < 100);
        assert_eq!(a.added, Some(20_000));
        let b = &preview.file_index[1];
        assert!(!b.truncated && b.added.is_none() && b.removed.is_none());
        assert!(!preview.diff.contains("GIT binary patch"));
        let c = &preview.file_index[2];
        assert!(!c.truncated && c.added == Some(2));
        let lines = preview.diff.lines().skip(a.shown + b.shown).take(c.shown);
        assert_eq!(lines.last(), Some("+最後一份"));
        let d = &preview.file_index[3];
        assert!(d.truncated && d.added == Some(1));
        assert!(!preview.diff.contains('長'));
        let full = String::from_utf8(hub.patch(&first, &second).await.unwrap()).unwrap();
        assert!(full.contains("GIT binary patch") && full.contains('長'));
    }

    #[test]
    fn changing_a_file_type_is_one_entry_and_a_missing_header_is_a_failure() {
        let preview = "1\t1\tlink\0\0diff --git a/link b/link\ndeleted file mode 100644\n\
                       diff --git a/link b/link\nnew file mode 120000\n";
        let result = Preview::read(preview.as_bytes(), 1024).unwrap();
        assert_eq!(result.file_index.len(), 1);
        assert_eq!(result.file_index[0].shown, 4);
        assert!(Preview::read(b"1\t0\ta\x001\t0\tb\0\0diff --git a/a b/a\n", 100).is_err());
        assert!(Preview::read(b"0\t0\tx\0\0", 100).is_err());
        let tiny = Preview::read(preview.as_bytes(), 1).unwrap();
        assert!(tiny.diff.is_empty() && tiny.truncated && tiny.file_index[0].shown == 0);
    }
}
