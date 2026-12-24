use std::process::Command;

pub(crate) const SHELL_OUTPUT_LIMIT: usize = 10 * 1024;

pub(crate) fn truncate_output(raw: &[u8], limit: usize) -> String {
    let rendered = String::from_utf8_lossy(raw);
    if rendered.len() <= limit {
        rendered.to_string()
    } else {
        // Find a safe char boundary to avoid panicking on multi-byte UTF-8
        let boundary = rendered
            .char_indices()
            .take_while(|(i, _)| *i <= limit)
            .last()
            .map(|(i, _)| i)
            .unwrap_or(rendered.len());
        format!(
            "{}

... [truncated: {} bytes total, showing first {}]",
            &rendered[..boundary],
            rendered.len(),
            boundary
        )
    }
}

pub(crate) fn simple_diff(old: &str, new: &str) -> String {
    let old_lines: Vec<&str> = old.lines().collect();
    let new_lines: Vec<&str> = new.lines().collect();
    let mut diff = String::new();

    let max_len = old_lines.len().max(new_lines.len());
    for index in 0..max_len {
        let old_line = old_lines.get(index).copied().unwrap_or("");
        let new_line = new_lines.get(index).copied().unwrap_or("");

        if index >= old_lines.len() {
            diff.push_str(&format!("+{}\n", new_line));
        } else if index >= new_lines.len() {
            diff.push_str(&format!("-{}\n", old_line));
        } else if old_line != new_line {
            diff.push_str(&format!("-{}\n", old_line));
            diff.push_str(&format!("+{}\n", new_line));
        }
    }

    diff
}

pub(crate) fn which_exists(name: &str) -> bool {
    Command::new("which")
        .arg(name)
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

/// Invisible unicode characters that could be used for injection.
pub(crate) const INVISIBLE_CHARS: &[char] = &[
    '\u{200b}', '\u{200c}', '\u{200d}', '\u{2060}', '\u{feff}', '\u{202a}', '\u{202b}', '\u{202c}',
    '\u{202d}', '\u{202e}',
];

/// Scan `content` for invisible unicode and prompt-injection/exfiltration
/// keyword patterns before it is persisted into a system-prompt-injected surface.
/// `patterns` is the caller's local threat table of `(&[keywords], pattern_id)`;
/// `surface` names the surface (e.g. "Memory entries", "Skill files") for the
/// threat-match error message.
pub(crate) fn scan_for_injection(
    content: &str,
    patterns: &[(&[&str], &str)],
    surface: &str,
) -> Result<(), String> {
    for &ch in INVISIBLE_CHARS {
        if content.contains(ch) {
            return Err(format!(
                "Blocked: content contains invisible unicode character U+{:04X} (possible injection).",
                ch as u32
            ));
        }
    }

    let lower = content.to_lowercase();
    for &(keywords, pid) in patterns {
        if keywords.iter().all(|kw| lower.contains(kw)) {
            return Err(format!(
                "Blocked: content matches threat pattern '{}'. {} are injected \
                 into the system prompt and must not contain injection or exfiltration payloads.",
                pid, surface
            ));
        }
    }

    Ok(())
}
