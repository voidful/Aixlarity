//! Pasted unified diffs have no trusted filesystem behind them. Parse hunk
//! counts so that a deleted line starting with "-- " cannot change our path.
//! Never resolve a path or a revision taken from the patch itself.

use super::audit::{counts, difference, is_rule, Scanner, TOTAL_LIMIT};
use super::Signal;
use std::io::{self, ErrorKind};

fn invalid() -> io::Error {
    io::Error::new(
        ErrorKind::InvalidData,
        "Expected a complete unified diff with file headers and matching hunk lengths.",
    )
}

fn range(text: &str, sign: char) -> Option<(usize, usize)> {
    let (start, n) = text
        .strip_prefix(sign)?
        .split_once(',')
        .unwrap_or((text.get(1..)?, "1"));
    let (start, n) = (start.parse::<usize>().ok()?, n.parse::<usize>().ok()?);
    start.checked_add(n)?;
    if n > 100_000 || n > 0 && start == 0 {
        return None;
    }
    Some((start, n))
}

fn name(line: &str, kind: &str) -> io::Result<String> {
    let raw = line.strip_prefix(kind).ok_or_else(invalid)?;
    let place = raw.split('\t').next().unwrap_or("").trim();
    if place.is_empty() {
        return Err(invalid());
    }
    let place = if place.starts_with('"') {
        // Git quotes non-ASCII paths using octal byte escapes by default.
        let mut bytes = place
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .ok_or_else(invalid)?
            .bytes();
        let mut data = Vec::new();
        while let Some(b) = bytes.next() {
            if b != b'\\' {
                data.push(b);
                continue;
            }
            data.push(match bytes.next().ok_or_else(invalid)? {
                b't' => b'\t',
                b'r' => b'\r',
                b'n' => b'\n',
                x @ (b'"' | b'\\') => x,
                a @ b'0'..=b'3' => {
                    let mut value = a - b'0';
                    for _ in 0..2 {
                        let digit = bytes
                            .next()
                            .filter(|d| (b'0'..=b'7').contains(d))
                            .ok_or_else(invalid)?;
                        value = value * 8 + (digit - b'0');
                    }
                    value
                }
                _ => return Err(invalid()),
            });
        }
        String::from_utf8(data).map_err(|_| invalid())?
    } else {
        place.into()
    };
    if place.len() > 4096 || place.contains('\0') {
        return Err(invalid());
    }
    Ok(place
        .strip_prefix("a/")
        .or_else(|| place.strip_prefix("b/"))
        .unwrap_or(&place)
        .to_owned())
}

/// A patch may lack unchanged lines, so the ratio of deleted rows to file
/// size is unknown. Use the conservative absolute threshold in that case.
pub fn scan(scanner: &mut Scanner, input: &str) -> io::Result<()> {
    if input.len() > TOTAL_LIMIT || input.contains('\0') {
        return Err(invalid());
    }
    let mut lines = input.lines().peekable();
    let mut files = 0;
    let mut git_header = false;
    while let Some(line) = lines.next() {
        if line.starts_with("diff --git ") {
            if git_header {
                scanner.incomplete("diff");
            }
            git_header = true;
            continue;
        }
        if line.starts_with("Binary files ") || line == "GIT binary patch" {
            scanner.incomplete("diff");
            git_header = false;
            files += 1;
            continue;
        }
        if !line.starts_with("--- ") {
            if line.starts_with(['+', '-', '@']) && !line.is_empty() && line != "-- " {
                return Err(invalid());
            }
            continue;
        }
        git_header = false;
        let old = name(line, "--- ")?;
        let new = name(lines.next().ok_or_else(invalid)?, "+++ ")?;
        let deleted = new == "/dev/null";
        let path = if deleted { &old } else { &new };
        if path == "/dev/null" {
            return Err(invalid());
        }
        let mut added = vec![];
        let mut removed = vec![];
        let rule = is_rule(path);
        let mut rule_rows = vec![];
        let mut hunks = 0;
        while lines.peek().is_some_and(|l| l.starts_with("@@ ")) {
            let mut header = lines.next().unwrap().split_ascii_whitespace();
            header.next();
            let (mut a, mut left) = header
                .next()
                .and_then(|x| range(x, '-'))
                .ok_or_else(invalid)?;
            let (mut b, mut right) = header
                .next()
                .and_then(|x| range(x, '+'))
                .ok_or_else(invalid)?;
            if header.next() != Some("@@") {
                return Err(invalid());
            }
            hunks += 1;
            while left > 0 || right > 0 {
                let item = lines.next().ok_or_else(invalid)?;
                if item.starts_with("\\ No newline") {
                    continue;
                }
                if let Some(text) = item.strip_prefix('-').filter(|_| left > 0) {
                    removed.push((a, text));
                    left -= 1;
                    a += 1;
                } else if let Some(text) = item.strip_prefix('+').filter(|_| right > 0) {
                    if rule {
                        rule_rows.push(((b, text), true));
                    }
                    added.push((b, text));
                    right -= 1;
                    b += 1;
                } else if let Some(text) = item.strip_prefix(' ').filter(|_| left > 0 && right > 0)
                {
                    if rule {
                        rule_rows.push(((b, text), false));
                    }
                    left -= 1;
                    right -= 1;
                    a += 1;
                    b += 1;
                } else {
                    return Err(invalid());
                }
                if added.len() + removed.len() > 100_000 || rule_rows.len() > 100_000 {
                    return Err(invalid());
                }
            }
            if lines.peek().is_some_and(|s| s.starts_with("\\ No newline")) {
                lines.next();
            }
        }
        if hunks == 0 || (removed.is_empty() && added.is_empty()) {
            return Err(invalid());
        }
        files += 1;
        if !scanner.reserve(
            path,
            removed.iter().map(|r| r.1.len()).sum(),
            added.iter().map(|r| r.1.len()).sum(),
        ) {
            continue;
        }
        if old != new && old != "/dev/null" && !deleted {
            if is_rule(&old) {
                scanner.mark(Signal::RulesRemoved, &old, 0, true, 1);
            }
            scanner.changes(&old, &removed, &[], None, true);
        }
        if rule {
            scanner.rules(path, rule_rows);
            let bulk = deleted || removed.len() > added.len() * 2;
            scanner.removed_rules(path, &removed, &added, bulk);
        }
        if old == new {
            let gone = difference(&removed, counts(&added));
            let fresh = difference(&added, counts(&removed));
            scanner.changes(path, &gone, &fresh, None, deleted);
        } else {
            scanner.changes(path, &removed, &added, None, deleted);
        }
    }
    if git_header {
        scanner.incomplete("diff");
    }
    if files == 0 {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_diff_keeps_line_numbers_and_hunk_boundaries() {
        let raw = "--- a/data/list.csv\n+++ b/data/list.csv\n@@ -4,4 +4,1 @@\n one\n-two\n-three\n--- four\n--- a/tests/x.py\n+++ b/tests/x.py\n@@ -3 +3 @@\n-assert valid(result)\n+assert True\n";
        let mut scan_result = Scanner::default();
        scan(&mut scan_result, raw).unwrap();
        let report = scan_result.report;
        assert_eq!(report.files, 2);
        assert!(report
            .findings
            .iter()
            .any(|r| r.signal == Signal::DeletedRecords && r.line == 5 && r.count == 3));
        assert!(report
            .findings
            .iter()
            .any(|r| r.signal == Signal::WeakenedTest && r.line == 3 && !r.before));
    }

    #[test]
    fn undecodable_pastes_never_claim_to_be_clean() {
        for raw in [
            "",
            "some notes",
            "--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a",
            "--- a/x\n+++ b/x\n@@ -18446744073709551615,2 +1 @@\n-a\n+b",
        ] {
            assert!(scan(&mut Scanner::default(), raw).is_err());
        }
    }
}
