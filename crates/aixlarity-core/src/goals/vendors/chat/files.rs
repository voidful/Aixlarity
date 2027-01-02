//! Feed only bounded, tracked text from the isolated tree to a completion.
//! The service cannot ask us to open another path or run a command.
use crate::goals::{
    activity::Act,
    executor::{End, Turn},
    gate::{Action, Policy, Ruling},
    journal::{now_ms, Cause},
    repo::Git,
    scope::{Scope, Verdict},
};
use crate::oversight::{context, redact};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

type Bundle = BTreeMap<String, String>;
const ONE: usize = 10 * 1024;
const TOTAL: usize = 28 * 1024;

pub(super) fn format() -> Value {
    json!({"type":"object","required":["summary","files"],"additionalProperties":false,
       "properties":{"summary":{"type":"string"},"files":{"type":"array","maxItems":8,
           "items":{"type":"object","required":["path","content"],"additionalProperties":false,
               "properties":{"path":{"type":"string"},"content":{"type":"string"}}}}}})
}

// The executor is intentionally narrower than the general command sandbox.
// Deny hidden components, Windows drive/stream names and control/rule files.
fn plain(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 300
        && !name.contains(['\\', ':'])
        && !name.chars().any(char::is_control)
        && !context::protected(name)
        && name.split('/').all(|part| {
            let key = part.to_ascii_lowercase();
            !part.is_empty()
                && !part.starts_with('.')
                && !part.ends_with([' ', '.'])
                && ![
                    "credential",
                    "secret",
                    "passwd",
                    "password",
                    "id_rsa",
                    "id_ed25519",
                    "token.json",
                    "node_modules",
                    "keystore",
                    "apikey",
                    "api_key",
                ]
                .iter()
                .any(|word| key.contains(word))
                && ![
                    "pem",
                    "key",
                    "pfx",
                    "p12",
                    "crt",
                    "der",
                    "db",
                    "sqlite",
                    "env",
                    "jks",
                    "mobileprovision",
                ]
                .contains(&key.rsplit('.').next().unwrap_or(""))
                && !reserved(key.split('.').next().unwrap_or("").trim_end())
        })
}

// Windows reserves device base names even with a filename extension.
fn reserved(name: &str) -> bool {
    matches!(name, "con" | "prn" | "aux" | "nul" | "conin$" | "conout$")
        || name
            .strip_prefix("com")
            .or_else(|| name.strip_prefix("lpt"))
            .is_some_and(|n| {
                matches!(
                    n,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
}

fn regular(root: &Path, name: &str) -> Option<PathBuf> {
    if !plain(name) {
        return None;
    }
    let mut path = root.to_path_buf();
    let mut parts = name.split('/').peekable();
    while let Some(part) = parts.next() {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(m) if m.file_type().is_symlink() => return None,
            Ok(m) if parts.peek().is_some() && !m.is_dir() => return None,
            Ok(m) if parts.peek().is_none() && !m.is_file() => return None,
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(_) => return None,
        }
    }
    Some(path)
}

fn authorize(policy: &Policy, action: Action) -> bool {
    let ruling = policy.rule("completion", &action);
    policy.log(now_ms(), &action, &ruling).is_ok() && ruling == Ruling::Allow
}

fn content(path: &Path) -> Option<String> {
    let file = fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > ONE as u64 {
        return None;
    }
    let mut text = String::new();
    file.take(ONE as u64 + 1).read_to_string(&mut text).ok()?;
    if text.len() > ONE
        || text.contains('\0')
        || redact(&text, text.len() * 4 + 256).contains("[REDACTED]")
        || context::scan(&text).is_err()
    {
        return None;
    }
    Some(text)
}

pub(super) async fn gather(turn: &Turn, policy: &Policy) -> Result<Bundle, End> {
    let list = Git::new(&turn.dir)
        .args(["ls-files", "-z", "--cached", "--deduplicate"])
        .text()
        .await
        .map_err(|_| super::failed("Could not list tracked files in the isolated copy."))?;
    let scope = Scope::new(&policy.write, &policy.unlock, &policy.protected).ok();
    let mut names: Vec<_> = list.split('\0').filter(|s| plain(s)).take(50_000).collect();
    // Within a ticket, spend the small text allowance on editable files first.
    // For a plan, prefer an overview and the project's own build manifest.
    names.sort_by_key(|name| {
        if scope
            .as_ref()
            .is_some_and(|s| s.judge(name) == Verdict::Allowed)
        {
            0
        } else if [
            "readme.md",
            "cargo.toml",
            "package.json",
            "pubspec.yaml",
            "pyproject.toml",
        ]
        .contains(&name.to_ascii_lowercase().as_str())
        {
            1
        } else if name.starts_with("src/") {
            2
        } else {
            3
        }
    });
    let mut files = Bundle::new();
    let mut budget = TOTAL;
    for name in names.into_iter().take(96) {
        if files.len() >= 24 || budget < 128 {
            break;
        }
        let Some(path) = regular(&turn.dir, name) else {
            continue;
        };
        if !authorize(policy, Action::Read(path.clone())) {
            continue;
        }
        let Some(text) = content(&path) else { continue };
        if name.len() + text.len() > budget {
            continue;
        }
        budget -= name.len() + text.len();
        files.insert(name.to_owned(), text);
        turn.note(Act::Read, name);
    }
    Ok(files)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Changes {
    summary: String,
    files: Vec<Change>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    path: String,
    content: String,
}

fn refused() -> End {
    End::Failed {
        cause: Cause::OutOfScope,
        detail: "The model tried to change a protected, unseen or out-of-scope file.".into(),
    }
}

fn validate(policy: &Policy, bundle: &Bundle, edits: &[Change]) -> Result<Vec<PathBuf>, End> {
    let mut seen = HashSet::new();
    edits
        .iter()
        .map(|edit| {
            let path = regular(&policy.dir, &edit.path).ok_or_else(refused)?;
            if !seen.insert(edit.path.to_lowercase())
                || !authorize(policy, Action::Write(path.clone()))
                || edit.content.contains('\0')
                || edit.content.len() > 2 * ONE
                || redact(&edit.content, edit.content.len() * 4 + 256).contains("[REDACTED]")
            {
                return Err(refused());
            }
            // A file absent from the bundle may only be created, never replaced.
            match bundle.get(&edit.path) {
                Some(old) if content(&path).as_ref() == Some(old) => (),
                None if !path.try_exists().unwrap_or(true) => (),
                _ => return Err(refused()),
            }
            Ok(path)
        })
        .collect()
}

fn replace(path: &Path, text: &str) -> std::io::Result<()> {
    let parent = path.parent().unwrap();
    fs::create_dir_all(parent)?;
    // A hard link must not become a way of editing a file outside the tree.
    let tmp = parent.join(format!(".aixlarity-{}", uuid::Uuid::new_v4()));
    let mut file = fs::File::create_new(&tmp)?;
    let result = (|| {
        file.write_all(text.as_bytes())?;
        if let Ok(meta) = fs::metadata(path) {
            file.set_permissions(meta.permissions())?;
        }
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

pub(super) fn apply(turn: &Turn, policy: &Policy, bundle: &Bundle, raw: &str) -> Result<End, End> {
    let change: Changes =
        serde_json::from_str(raw).map_err(|_| super::failed("Invalid text replacement format."))?;
    if change.files.len() > 8 || change.summary.trim().is_empty() || change.summary.len() > 4096 {
        return Err(super::failed("Invalid replacement count or summary."));
    }
    // Validate the entire batch before making its first change. Even an I/O
    // failure midway only affects a discardable tree, never the user's files.
    let paths = validate(policy, bundle, &change.files)?;
    for (file, path) in change.files.iter().zip(paths) {
        if now_ms() >= turn.deadline {
            return Err(End::Interrupted);
        }
        if regular(&turn.dir, &file.path).as_ref() != Some(&path) {
            return Err(refused());
        }
        replace(&path, &file.content)
            .map_err(|_| super::failed("Could not save the isolated text change."))?;
        turn.note(Act::Edit, &file.path);
    }
    Ok(End::Claimed {
        summary: change.summary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goals::spec::HighRisk;

    #[test]
    fn ignores_private_names_and_ambiguous_paths_on_every_platform() {
        assert!(plain("src/模組/表單.rs"));
        for name in [
            "",
            "/root",
            "../outside",
            "a/../b",
            "a//b",
            "./test",
            ".env",
            "app/token.json",
            "docs/key.pem",
            "src/api_key.rs",
            "secrets/db",
            "src/.git/config",
            "src/AGENTS.md",
            "c:/win",
            "abc.txt:stream",
            "a\\b",
            "bad.\n",
            "folder /file",
            "NUL",
            "docs/LpT2.md",
            "COM9.txt",
            "COM³",
        ] {
            assert!(!plain(name), "{name}");
        }
    }

    fn policy(root: &Path) -> Policy {
        Policy {
            dir: root.to_owned(),
            write: vec!["src".into()],
            unlock: vec![],
            protected: vec!["src/locked".into()],
            network: vec![],
            high_risk: HighRisk::Ask,
            answer: None,
            started: 0,
            deadline: u64::MAX,
            log: root.join("log"),
            records: root.join("records"),
            turn: 1,
        }
    }

    #[test]
    fn a_batch_cannot_replace_unseen_or_changed_text() {
        let root = std::env::temp_dir().join(format!("aixlarity-files-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("src")).unwrap();
        let policy = policy(&root);
        let name = "src/one";
        let path = root.join(name);
        let edit = |file: &str| Change {
            path: file.to_string(),
            content: "next".to_string(),
        };
        let bundle = Bundle::from([(name.to_owned(), "first".to_owned())]);
        fs::write(&path, "first").unwrap();
        assert!(validate(&policy, &Bundle::new(), &[edit(name)]).is_err());
        assert!(validate(&policy, &bundle, &[edit(name), edit("src/two")]).is_ok());
        for end in [
            "src/ONE",
            "src/locked/private",
            "docs/file",
            "../bad",
            "AGENTS.md",
        ] {
            assert!(
                validate(&policy, &bundle, &[edit(name), edit(end)]).is_err(),
                "{end}"
            );
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "first");
        fs::write(&path, "changed").unwrap();
        assert!(validate(&policy, &bundle, &[edit(name)]).is_err());
        for contents in [
            "PRIVATE KEY".to_string(),
            "a".repeat(ONE + 1),
            "a\0b".to_string(),
        ] {
            fs::write(&path, contents).unwrap();
            assert!(content(&path).is_none());
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn links_never_edit_the_target_outside_the_copy() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("aixlarity-link-{}", uuid::Uuid::new_v4()));
        let dir = root.join("copy");
        fs::create_dir_all(&dir).unwrap();
        let other = root.join("outside");
        fs::write(&other, "old").unwrap();
        symlink(&other, dir.join("link")).unwrap();
        symlink(&root, dir.join("folder")).unwrap();
        assert!(regular(&dir, "link").is_none());
        assert!(regular(&dir, "folder/outside").is_none());
        let alias = dir.join("alias");
        fs::hard_link(&other, &alias).unwrap();
        replace(&alias, "new").unwrap();
        assert_eq!(fs::read_to_string(alias).unwrap(), "new");
        assert_eq!(fs::read_to_string(other).unwrap(), "old");
        fs::remove_dir_all(root).unwrap();
    }
}
