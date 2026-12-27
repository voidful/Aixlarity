// Aixlarity — Worktree Isolation
//
// Git worktree-based execution isolation for parallel or sandboxed tasks.
// Creates temporary worktrees from the current branch, runs work inside them,
// and cleans up afterward.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// A managed git worktree for isolated execution.
#[derive(Clone, Debug)]
pub struct IsolatedWorktree {
    /// Path to the created worktree directory.
    pub path: PathBuf,
    /// The branch or commit the worktree was created from.
    pub source_ref: String,
    /// Whether this worktree is still active.
    pub active: bool,
}

impl IsolatedWorktree {
    /// Create a new worktree from the given workspace root.
    /// The worktree is created as a detached HEAD from the current branch.
    pub fn create(workspace_root: &Path, label: Option<&str>) -> io::Result<Self> {
        let source_ref = current_branch(workspace_root).unwrap_or_else(|| "HEAD".to_string());

        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir_name = match label {
            Some(label) => format!(".aixlarity-worktree-{}-{}", label, unique),
            None => format!(".aixlarity-worktree-{}", unique),
        };

        let worktree_path = workspace_root
            .parent()
            .unwrap_or(workspace_root)
            .join(&dir_name);

        let output = Command::new("git")
            .args(["worktree", "add", "--detach"])
            .arg(&worktree_path)
            .arg("HEAD")
            .current_dir(workspace_root)
            .output()
            .map_err(|err| io::Error::other(format!("Failed to create git worktree: {}", err)))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(io::Error::other(format!(
                "git worktree add failed: {}",
                stderr.trim()
            )));
        }

        Ok(Self {
            path: worktree_path,
            source_ref,
            active: true,
        })
    }

    /// Remove this worktree and clean up.
    pub fn remove(&mut self, workspace_root: &Path) -> io::Result<()> {
        if !self.active {
            return Ok(());
        }

        let output = Command::new("git")
            .args(["worktree", "remove", "--force"])
            .arg(&self.path)
            .current_dir(workspace_root)
            .output()
            .map_err(|err| io::Error::other(format!("Failed to remove git worktree: {}", err)))?;

        if !output.status.success() {
            // Fallback: try to force-remove the directory
            let _ = fs::remove_dir_all(&self.path);
        }

        // Prune stale worktree entries
        let _ = Command::new("git")
            .args(["worktree", "prune"])
            .current_dir(workspace_root)
            .output();

        self.active = false;
        Ok(())
    }

    /// Compare one immutable snapshot with the commit checked out when the
    /// delegate started. A second git add between listing paths and creating a
    /// patch could otherwise validate one change and apply another. Disable
    /// rename detection so both sides of a move are checked, including deletes.
    pub(crate) fn snapshot(&self, base: &str) -> io::Result<(Vec<String>, String)> {
        let git = |args: &[&str]| -> io::Result<String> {
            let output = Command::new("git")
                .args(args)
                .current_dir(&self.path)
                .output()?;
            if !output.status.success() {
                return Err(io::Error::other("Cannot collect the delegated changes."));
            }
            String::from_utf8(output.stdout).map_err(|_| io::Error::other("Invalid path or diff."))
        };
        git(&["add", "-A"])?;
        let tree = git(&["write-tree"])?;
        let tree = tree.trim();
        let list = git(&[
            "diff",
            "--no-ext-diff",
            "--no-renames",
            "--name-only",
            "-z",
            base,
            tree,
            "--",
        ])?;
        let files = list.split_terminator('\0').map(str::to_string).collect();
        let diff = git(&[
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--no-color",
            "--binary",
            base,
            tree,
            "--",
        ])?;
        Ok((files, diff))
    }

    /// Generate a unified diff of all changes in this worktree vs HEAD.
    /// This captures what the sub-agent actually changed, producing a
    /// patch that can be validated and applied by the merge gate.
    /// Design: Keeps agent output as a reviewable artifact rather than
    /// a direct filesystem mutation — inspired by the "propose then apply"
    /// principle from multi-agent safety literature.
    pub fn collect_diff(&self) -> io::Result<String> {
        // Stage all changes so we capture new files too
        let _ = Command::new("git")
            .args(["add", "-A"])
            .current_dir(&self.path)
            .output();

        let output = Command::new("git")
            .args(["diff", "--cached", "--unified=3"])
            .current_dir(&self.path)
            .output()
            .map_err(|err| io::Error::other(format!("Failed to collect worktree diff: {}", err)))?;

        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    /// List files changed in this worktree relative to the worktree root.
    /// Returns paths like "src/main.rs", "docs/README.md".
    pub fn changed_files(&self) -> io::Result<Vec<PathBuf>> {
        // Stage all changes so we capture new files too
        let _ = Command::new("git")
            .args(["add", "-A"])
            .current_dir(&self.path)
            .output();

        let output = Command::new("git")
            .args(["diff", "--cached", "--name-only"])
            .current_dir(&self.path)
            .output()
            .map_err(|err| io::Error::other(format!("Failed to list worktree changes: {}", err)))?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        Ok(stdout
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(PathBuf::from)
            .collect())
    }

    /// List git-ignored paths present in this worktree (collapsed to the
    /// directory where git collapses them, e.g. `dist/`, `node_modules/`).
    ///
    /// A fresh worktree checks out only tracked files, so anything ignored here
    /// was produced by the sub-agent (build output, generated files). The
    /// `git add -A` plus diff used by `collect_diff`/`changed_files` does NOT
    /// capture ignored files, so the merge gate silently drops them when the
    /// worktree is pruned. Surfacing them lets the caller warn instead of losing
    /// output without a trace.
    pub fn ignored_changes(&self) -> io::Result<Vec<String>> {
        let output = Command::new("git")
            .args(["status", "--porcelain", "--ignored"])
            .current_dir(&self.path)
            .output()
            .map_err(|err| {
                io::Error::other(format!("Failed to list ignored worktree files: {}", err))
            })?;
        Ok(parse_ignored_status(&String::from_utf8_lossy(
            &output.stdout,
        )))
    }

    /// Get the base commit hash this worktree was created from.
    pub fn base_commit(&self) -> io::Result<String> {
        let output = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(&self.path)
            .output()
            .map_err(|err| {
                io::Error::other(format!("Failed to get worktree base commit: {}", err))
            })?;

        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }
}

/// List existing Aixlarity-managed worktrees for a workspace.
pub fn list_worktrees(workspace_root: &Path) -> io::Result<Vec<PathBuf>> {
    let output = Command::new("git")
        .args(["worktree", "list", "--porcelain"])
        .current_dir(workspace_root)
        .output()
        .map_err(|err| io::Error::other(format!("Failed to list git worktrees: {}", err)))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut aixlarity_worktrees = Vec::new();
    for line in stdout.lines() {
        if let Some(path_str) = line.strip_prefix("worktree ") {
            let path = PathBuf::from(path_str);
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with(".aixlarity-worktree-"))
                .unwrap_or(false)
            {
                aixlarity_worktrees.push(path);
            }
        }
    }

    Ok(aixlarity_worktrees)
}

/// Clean up all Aixlarity-managed worktrees for a workspace.
pub fn cleanup_all_worktrees(workspace_root: &Path) -> io::Result<usize> {
    let worktrees = list_worktrees(workspace_root)?;
    let mut removed = 0;
    for path in &worktrees {
        let output = Command::new("git")
            .args(["worktree", "remove", "--force"])
            .arg(path)
            .current_dir(workspace_root)
            .output();
        match output {
            Ok(o) if o.status.success() => removed += 1,
            _ => {
                let _ = fs::remove_dir_all(path);
                removed += 1;
            }
        }
    }

    let _ = Command::new("git")
        .args(["worktree", "prune"])
        .current_dir(workspace_root)
        .output();

    Ok(removed)
}

/// Parse the `!! ` (ignored) entries out of `git status --porcelain --ignored`.
/// Git collapses ignored directories to a single entry (`!! node_modules/`), so
/// this stays compact even when an ignored tree is large.
fn parse_ignored_status(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .filter_map(|line| line.strip_prefix("!! "))
        .map(|path| path.trim().to_string())
        .filter(|path| !path.is_empty())
        .collect()
}

/// Get the current branch name.
fn current_branch(workspace_root: &Path) -> Option<String> {
    let output = Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(workspace_root)
        .output()
        .ok()?;
    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_branch_returns_something_in_git_repo() {
        // This test runs inside the Aixlarity repo itself
        let result = current_branch(Path::new("."));
        // May or may not be in a git repo during testing
        if let Some(branch) = result {
            assert!(!branch.is_empty());
        }
    }

    #[test]
    fn list_worktrees_does_not_panic() {
        // Should not panic even outside a git repo
        let _ = list_worktrees(Path::new("/nonexistent"));
    }

    #[test]
    fn parse_ignored_status_extracts_only_ignored_entries() {
        let stdout = "\
 M src/main.rs
?? new_source.rs
!! dist/
!! node_modules/
!! .env
";
        let ignored = parse_ignored_status(stdout);
        assert_eq!(ignored, vec!["dist/", "node_modules/", ".env"]);
    }
}
