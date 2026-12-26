//! Finding programs the user installed.
//!
//! Shared by everything that starts a vendor CLI or a project's own tools.

/// A command that starts an installed program, however it was installed.
///
/// Node-based CLIs begin with `#!/usr/bin/env node`. Started from a desktop app,
/// the system looks for `node` in a PATH without nvm or Homebrew and fails, so
/// `node` is started directly.
pub(crate) fn command(name: &str) -> std::process::Command {
    let binary = resolve_binary(name);
    let path = enriched_path();
    let mut command = if is_node_script(&binary) {
        let mut command = std::process::Command::new(resolve_node_binary(&path));
        command.arg(&binary);
        command
    } else {
        std::process::Command::new(&binary)
    };
    command.env("PATH", path);
    command
}

/// Writes a script that may be started at once.
///
/// Linux starts no file that somebody still has open for writing ("Text file busy"). That
/// can be us: whatever another thread starts in this very moment gets a copy of all that
/// we have open. So a process of its own writes the script and is gone afterwards. The
/// file appears whole, and one that is being run stays as it was.
#[cfg(unix)]
pub(crate) fn write_program(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::{Error, Write};
    const WRITE: &str = r#"cat >"$1.$$" && chmod 755 "$1.$$" && mv -f "$1.$$" "$1""#;
    let mut writer = std::process::Command::new("/bin/sh")
        .args(["-c", WRITE, "sh"])
        .arg(path)
        .stdin(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    let sent = writer.stdin.take().unwrap().write_all(text.as_bytes());
    let output = writer.wait_with_output()?;
    if !output.status.success() {
        let why = String::from_utf8_lossy(&output.stderr);
        return Err(Error::other(why.trim().to_string()));
    }
    sent
}

/// A word as a shell takes it, for commands that people copy from what we print.
pub(crate) fn quoted(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+=:@%,".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        return word.to_string();
    }
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// Resolve the actual binary path for each CLI engine.
///
/// Desktop apps and GUI-spawned processes often lack shell-initialized PATH
/// (e.g. nvm, homebrew). This function probes well-known install locations
/// so the daemon can find binaries regardless of how it was launched.
pub(crate) fn resolve_binary(name: &str) -> String {
    use std::fs;
    use std::path::Path;

    let home = std::env::var("HOME").unwrap_or_default();

    let mut candidates: Vec<String> = Vec::new();

    match name {
        "claude" => {
            if !home.is_empty() {
                candidates.push(format!("{}/.local/bin/claude", home));
            }
            candidates.push("/usr/local/bin/claude".to_string());
        }
        "agy" if !home.is_empty() => {
            candidates.push(format!("{home}/.local/bin/agy"));
        }
        "codex" => {
            candidates.push("/Applications/Codex.app/Contents/Resources/codex".to_string());
            candidates.push("/usr/local/bin/codex".to_string());
        }
        "gemini" => {
            candidates.push("/usr/local/bin/gemini".to_string());
        }
        _ => {}
    }

    // Automatically scan nvm versions without hardcoding a specific node version.
    // This is critical because GUI-launched processes don't source ~/.zshrc / nvm.sh.
    if !home.is_empty() {
        let nvm_dir = format!("{}/.nvm/versions/node", home);
        if let Ok(entries) = fs::read_dir(&nvm_dir) {
            let mut paths: Vec<_> = entries
                .flatten()
                .filter(|e| e.file_type().map(|ft| ft.is_dir()).unwrap_or(false))
                .map(|e| e.path().join("bin").join(name))
                .filter(|p| p.exists())
                .collect();
            // Reverse-sort so newer versions (e.g. v22 > v18) are preferred
            paths.sort();
            paths.reverse();
            for path in paths {
                candidates.push(path.to_string_lossy().into_owned());
            }
        }
    }

    // Try absolute path candidates first
    for c in &candidates {
        if Path::new(c).exists() {
            return c.to_string();
        }
    }

    // Fallback: trust PATH
    name.to_string()
}

/// Build an enriched PATH that includes nvm node directories.
///
/// Node-based CLIs (gemini, codex) use `#!/usr/bin/env node` shebangs.
/// When the Aixlarity daemon is spawned from a GUI (Electron IDE), the inherited
/// PATH typically does NOT include nvm directories, causing `env: node: No
/// such file or directory`. This function prepends discovered nvm bin dirs
/// so child processes can resolve `node`.
pub(crate) fn enriched_path() -> String {
    use std::fs;

    let current_path = std::env::var("PATH").unwrap_or_default();
    let home = std::env::var("HOME").unwrap_or_default();

    let mut extra_dirs: Vec<String> = Vec::new();

    // Add homebrew paths (macOS)
    for dir in &["/opt/homebrew/bin", "/usr/local/bin"] {
        if std::path::Path::new(dir).is_dir() && !current_path.contains(dir) {
            extra_dirs.push(dir.to_string());
        }
    }

    // Add nvm node bin directories
    if !home.is_empty() {
        let nvm_dir = format!("{}/.nvm/versions/node", home);
        if let Ok(entries) = fs::read_dir(&nvm_dir) {
            let mut dirs: Vec<_> = entries
                .flatten()
                .filter(|e| e.file_type().map(|ft| ft.is_dir()).unwrap_or(false))
                .map(|e| e.path().join("bin"))
                .filter(|p| p.is_dir())
                .collect();
            dirs.sort();
            dirs.reverse(); // Newest first
            for d in dirs {
                let s = d.to_string_lossy().into_owned();
                if !current_path.contains(&s) {
                    extra_dirs.push(s);
                }
            }
        }
    }

    if extra_dirs.is_empty() {
        current_path
    } else {
        format!("{}:{}", extra_dirs.join(":"), current_path)
    }
}

/// Check if a binary file has a `#!/usr/bin/env node` shebang.
/// Used to decide whether to bypass kernel shebang resolution.
fn is_node_script(path: &str) -> bool {
    use std::fs::File;
    use std::io::Read;

    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut buf = [0u8; 64];
    let n = file.read(&mut buf).unwrap_or(0);
    let header = String::from_utf8_lossy(&buf[..n]);
    header.starts_with("#!/usr/bin/env node") || header.starts_with("#!/usr/bin/env -S node")
}

/// Find the `node` binary from an enriched PATH string.
/// Falls back to "node" if nothing is found (will rely on system PATH).
fn resolve_node_binary(enriched_path: &str) -> String {
    use std::path::Path;

    for dir in enriched_path.split(':') {
        let candidate = Path::new(dir).join("node");
        if candidate.exists() {
            return candidate.to_string_lossy().into_owned();
        }
    }
    "node".to_string()
}

#[cfg(test)]
mod tests {
    use super::quoted;

    /// Seen in CI on Linux: "Text file busy", for a script that was just written.
    #[cfg(unix)]
    #[test]
    fn a_program_starts_at_once_while_others_are_started() {
        use std::process::Command;
        use std::sync::atomic::{AtomicBool, Ordering};
        let folder = std::env::temp_dir().join(format!("aixlarity-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        let done = AtomicBool::new(false);
        std::thread::scope(|scope| {
            for _ in 0..3 {
                scope.spawn(|| {
                    while !done.load(Ordering::Relaxed) {
                        Command::new("true").status().unwrap();
                    }
                });
            }
            let all = (0..30).all(|number| {
                let path = folder.join(format!("program {number}"));
                super::write_program(&path, "#!/bin/sh\nexit 7\n").is_ok()
                    && Command::new(&path)
                        .status()
                        .is_ok_and(|it| it.code() == Some(7))
            });
            done.store(true, Ordering::Relaxed);
            assert!(all);
        });
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 30);
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(super::write_program(&folder.join("a/b"), "").is_err());
    }

    #[test]
    fn a_path_can_be_pasted_into_a_shell() {
        assert_eq!(quoted("/home/ann/recipes-2"), "/home/ann/recipes-2");
        assert_eq!(quoted("/home/ann/my recipes"), "'/home/ann/my recipes'");
        assert_eq!(quoted("食譜"), "'食譜'");
        assert_eq!(quoted("ann's"), r"'ann'\''s'");
        assert_eq!(quoted(""), "''");
    }
}
