//! A large review should not start two Git processes per file. Ask for sizes
//! first, then fetch only bounded blobs. This also avoids loading a large
//! binary just to report that it was not inspected. Input comes exclusively
//! from Git's object lists, never from filenames or pasted patches.

use super::{error, supported, Change, Git};
use crate::oversight::audit::{FILE_LIMIT, TOTAL_LIMIT};
use std::collections::{BTreeSet, HashMap};
use std::io;

pub(super) const BATCH: usize = 32;
pub(super) type Texts = HashMap<String, String>;

pub(super) fn ids(change: &Change) -> impl Iterator<Item = &str> {
    [
        (!change.is_added()).then_some(change.old_id.as_str()),
        (!change.is_deleted()).then_some(change.new_id.as_str()),
    ]
    .into_iter()
    .flatten()
    .filter(|_| supported(change))
}

fn input<'a>(ids: impl IntoIterator<Item = &'a str>) -> Vec<u8> {
    let mut input = Vec::new();
    for id in ids {
        input.extend_from_slice(id.as_bytes());
        input.push(b'\n');
    }
    input
}

pub(super) async fn read<'a>(
    source: impl Fn() -> Git,
    ids: impl IntoIterator<Item = &'a str>,
) -> io::Result<Texts> {
    let ids = ids.into_iter().collect::<BTreeSet<_>>();
    let bad = || error("Cannot match Git file contents to the original object IDs.");
    if ids.is_empty() {
        return Ok(Texts::new());
    }
    if ids
        .iter()
        .any(|id| !matches!(id.len(), 40 | 64) || !id.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(bad());
    }
    let sizes = source()
        .args(["cat-file", "--batch-check"])
        .stdin(input(ids.iter().copied()))
        .text()
        .await?;
    if sizes.lines().count() != ids.len() {
        return Err(bad());
    }
    let mut remaining = TOTAL_LIMIT;
    let mut selected = Vec::new();
    for (row, expected) in sizes.lines().zip(ids) {
        let mut info = row.split_ascii_whitespace();
        if info.next() != Some(expected) {
            return Err(bad());
        }
        if info.next() != Some("blob") {
            continue;
        }
        let size = info
            .next()
            .and_then(|n| n.parse::<usize>().ok())
            .ok_or_else(bad)?;
        if size <= FILE_LIMIT && size <= remaining {
            selected.push((expected, size));
            remaining -= size;
        }
    }
    let mut texts = Texts::new();
    if selected.is_empty() {
        return Ok(texts);
    }
    let bytes = source()
        .args(["cat-file", "--batch"])
        .stdin(input(selected.iter().map(|entry| entry.0)))
        .bytes()
        .await?;
    // A blob can contain newlines or an apparent header. Split it by the
    // verified byte count, never by searching its contents for a delimiter.
    let mut rest = bytes.as_slice();
    for (id, size) in selected {
        let header = format!("{id} blob {size}\n");
        let body = rest.strip_prefix(header.as_bytes()).ok_or_else(bad)?;
        if body.get(size) != Some(&b'\n') {
            return Err(bad());
        }
        if let Ok(text) = std::str::from_utf8(&body[..size]) {
            if !text.contains('\0') {
                texts.insert(id.to_owned(), text.to_owned());
            }
        }
        rest = &body[size + 1..];
    }
    if !rest.is_empty() {
        return Err(bad());
    }
    Ok(texts)
}
