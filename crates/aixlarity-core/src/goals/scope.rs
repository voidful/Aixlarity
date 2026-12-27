//! Which files a ticket may change.
//!
//! Three verdicts instead of two. A file outside the ticket's scope means the
//! agent misunderstood the job, so the proposal goes back to it. A *protected*
//! file (tests the ticket does not own, CI, agent configuration) is put back
//! silently instead: the proposal is then judged by the original test, so
//! editing a test to make it pass gains nothing.

use std::collections::HashMap;

use crate::tools::path_matches_any_glob;

/// Files that take effect without anyone opening them: agent instructions,
/// hooks, CI, editor tasks. A ticket has to name one in `unlock` to change it.
pub const ALWAYS_PROTECTED: &[&str] = &[
    // Agent instructions and settings, loaded by the next agent that starts.
    "**/AGENTS.md",
    "**/AGENTS.override.md",
    "**/CLAUDE.md",
    "**/CLAUDE.local.md",
    "**/GEMINI.md",
    "**/AIXLARITY.md",
    "**/.claude/**",
    "**/.codex/**",
    "**/.gemini/**",
    "**/.agents/**",
    "**/.aixlarity/**",
    "**/.cursor/**",
    "**/.cursorrules",
    "**/.windsurfrules",
    "**/.windsurf/**",
    "**/SKILL.md",
    "**/MEMORY.md",
    "**/.mcp.json",
    // Continuous integration.
    ".github/**",
    ".gitlab-ci.yml",
    ".circleci/**",
    ".buildkite/**",
    "azure-pipelines.yml",
    "Jenkinsfile",
    // Run by git, the editor, or the shell on their own.
    "**/.husky/**",
    "**/.githooks/**",
    "**/.gitattributes",
    ".gitmodules",
    "**/.vscode/**",
    "**/.idea/**",
    "**/.devcontainer/**",
    "**/.envrc",
    "**/.npmrc",
    "**/.cargo/**",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verdict {
    Allowed,
    Protected,
    OutOfScope,
}

/// The write rules of one ticket, with every glob already normalized.
#[derive(Clone, Debug, Default)]
pub struct Scope {
    write: Vec<String>,
    unlock: Vec<String>,
    /// Lower-cased: `claude.md` is `CLAUDE.md` on a case-insensitive disk.
    protected: Vec<String>,
    /// The fixed beginning of every glob it may change, lower-cased.
    places: Vec<String>,
}

impl Scope {
    /// `protected` holds the goal's own additions to [`ALWAYS_PROTECTED`].
    pub fn new(write: &[String], unlock: &[String], protected: &[String]) -> Result<Self, String> {
        let mut locked: Vec<String> = ALWAYS_PROTECTED
            .iter()
            .map(|glob| glob.to_lowercase())
            .collect();
        for glob in normalize_all(protected)? {
            locked.push(glob.to_lowercase());
        }
        let write = normalize_all(write)?;
        let unlock = normalize_all(unlock)?;
        let mut places: Vec<String> = write
            .iter()
            .chain(&unlock)
            .map(|glob| fixed_beginning(glob).to_lowercase())
            .collect();
        places.sort();
        places.dedup();
        Ok(Self {
            write,
            unlock,
            protected: locked,
            places,
        })
    }

    /// Whether it may change something in `folder`, as far as one can tell from the
    /// beginning of its patterns.
    pub fn reaches(&self, folder: &str) -> bool {
        let folder = folder.to_lowercase();
        let within = |inner: &str, outer: &str| {
            outer.is_empty() || format!("{inner}/").starts_with(&format!("{outer}/"))
        };
        let places = &mut self.places.iter();
        places.any(|place| within(place, &folder) || within(&folder, place))
    }

    /// The fixed beginning of the first glob the ticket may write, as written.
    pub fn home(&self) -> &str {
        self.write.first().map_or("", |glob| fixed_beginning(glob))
    }

    /// `path` is relative to the project root, with `/` separators.
    pub fn judge(&self, path: &str) -> Verdict {
        if path_matches_any_glob(path, &self.unlock) {
            Verdict::Allowed
        } else if path_matches_any_glob(&path.to_lowercase(), &self.protected) {
            Verdict::Protected
        } else if path_matches_any_glob(path, &self.write) {
            Verdict::Allowed
        } else {
            Verdict::OutOfScope
        }
    }

    /// Whether everything that `other` may change is somewhere this one may, too.
    pub fn contains(&self, other: &Self) -> bool {
        let inside =
            |place: &String| ways_up(place).any(|outer| self.places.iter().any(|p| p == outer));
        other.places.iter().all(inside)
    }

    /// What the ticket may write, for prompts and messages.
    pub fn describe(&self) -> String {
        let mut globs: Vec<&str> = self.write.iter().map(String::as_str).collect();
        globs.extend(self.unlock.iter().map(String::as_str));
        globs.join(", ")
    }

    /// Two globs can meet if either fixed beginning contains the other. Use
    /// the same conservative rule for both counts and the scheduler's witness.
    fn conflict<T>(
        &self,
        within: impl Fn(&str) -> Option<T>,
        at: impl Fn(&str) -> Option<T>,
    ) -> Option<T> {
        self.places
            .iter()
            .find_map(|place| within(place).or_else(|| ways_up(place).find_map(&at)))
    }
}

/// The files that unfinished tickets hold. Answers whether one more would get in
/// their way without comparing it with each of them, which hundreds of tickets
/// on every event would make slow.
#[derive(Clone, Debug, Default)]
pub struct Occupied {
    /// How many tickets hold exactly this place.
    at: HashMap<String, usize>,
    /// How many hold this place or one inside it.
    within: HashMap<String, usize>,
}

impl Occupied {
    pub fn add(&mut self, scope: &Scope) {
        for place in &scope.places {
            *self.at.entry(place.clone()).or_default() += 1;
            for outer in ways_up(place) {
                *self.within.entry(outer.to_string()).or_default() += 1;
            }
        }
    }

    /// Only for a scope that was added before.
    pub fn remove(&mut self, scope: &Scope) {
        let take = |counts: &mut HashMap<String, usize>, place: &str| {
            if let Some(count) = counts.get_mut(place) {
                *count -= 1;
            }
        };
        for place in &scope.places {
            take(&mut self.at, place);
            for outer in ways_up(place) {
                take(&mut self.within, outer);
            }
        }
    }

    /// Whether the ticket could touch a file that is held. Errs on the side of
    /// yes: a false alarm costs a little waiting, a miss costs a merge conflict.
    /// Two globs can meet if the fixed beginning of one contains the other's.
    pub fn clashes_with(&self, scope: &Scope) -> bool {
        let held = |counts: &HashMap<String, usize>, place: &str| {
            counts.get(place).copied().filter(|count| *count > 0)
        };
        scope
            .conflict(|p| held(&self.within, p), |p| held(&self.at, p))
            .is_some()
    }
}

/// During one dispatch pass tickets only acquire files. Keeping the first
/// holder per prefix suffices to name a real conflict without scanning tickets.
/// Use `Occupied` instead wherever places are also released.
#[derive(Default)]
pub(super) struct Holders<'a> {
    at: HashMap<&'a str, usize>,
    within: HashMap<&'a str, usize>,
}

impl<'a> Holders<'a> {
    pub fn add(&mut self, scope: &'a Scope, ticket: usize) {
        for place in &scope.places {
            self.at.entry(place).or_insert(ticket);
            for outer in ways_up(place) {
                self.within.entry(outer).or_insert(ticket);
            }
        }
    }

    pub fn blocking(&self, scope: &Scope) -> Option<usize> {
        scope.conflict(|p| self.within.get(p).copied(), |p| self.at.get(p).copied())
    }
}

#[cfg(test)]
mod reach_tests {
    use super::*;

    #[test]
    fn reaches_what_lies_in_it_or_around_it() {
        let scope = Scope::new(&["packages/web/src/*.ts".into()], &[], &[]).unwrap();
        for folder in [
            "packages",
            "packages/web",
            "packages/web/src",
            "packages/web/src/deep",
        ] {
            assert!(scope.reaches(folder), "{folder}");
        }
        assert!(!scope.reaches("packages/we") && !scope.reaches("docs"));
        let all = Scope::new(&["**/*.md".into()], &[], &[]).unwrap();
        assert!(all.reaches("docs"));
    }
}

/// `src/api/*.rs` -> `src/api`; empty if it can be anywhere.
fn fixed_beginning(glob: &str) -> &str {
    let mut end = 0;
    for part in glob.split('/') {
        if part.contains('*') {
            break;
        }
        end += part.len() + 1;
    }
    &glob[..end.saturating_sub(1)]
}

/// `src/api` -> `src/api`, `src`, and the empty path for the whole project.
fn ways_up(place: &str) -> impl Iterator<Item = &str> {
    let mut next = Some(place);
    std::iter::from_fn(move || {
        let current = next?;
        next = (!current.is_empty()).then(|| current.rfind('/').map_or("", |at| &current[..at]));
        Some(current)
    })
}

fn normalize_all(globs: &[String]) -> Result<Vec<String>, String> {
    let mut result = Vec::new();
    for glob in globs {
        for normalized in normalize(glob)? {
            if !result.contains(&normalized) {
                result.push(normalized);
            }
        }
    }
    Ok(result)
}

/// Turn what people write (`./src/`, `src`, `src/*.rs`) into globs the matcher
/// reads as intended. A bare name covers the file *and* everything below it,
/// because the goal file cannot say which of the two it is.
fn normalize(raw: &str) -> Result<Vec<String>, String> {
    let trimmed = raw.trim();
    if trimmed.starts_with('/') || trimmed.contains('\\') || trimmed.contains(':') {
        return Err(format!(
            "'{raw}' must be a path inside the project, with forward slashes"
        ));
    }
    let parts: Vec<&str> = trimmed
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if parts.contains(&"..") {
        return Err(format!("'{raw}' must not leave the project"));
    }
    if parts.is_empty() {
        return Err(format!(
            "'{raw}' is empty; write '**' to allow the whole project"
        ));
    }
    // The shared matcher knows `**` and one `*` per path segment. Anything
    // fancier would silently match nothing, so say so up front.
    let too_fancy = |part: &&str| {
        part.contains(['?', '{', '}']) || (*part != "**" && part.matches('*').count() > 1)
    };
    if parts.iter().any(too_fancy) {
        return Err(format!(
            "'{raw}' is not supported; use '**' for any folders and at most one '*' per name"
        ));
    }
    let glob = parts.join("/");
    if trimmed.ends_with('/') {
        return Ok(vec![format!("{glob}/**")]);
    }
    let last = parts[parts.len() - 1];
    if last.contains('*') {
        Ok(vec![glob])
    } else {
        Ok(vec![glob.clone(), format!("{glob}/**")])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn globs(list: &[&str]) -> Vec<String> {
        list.iter().map(|glob| glob.to_string()).collect()
    }

    fn scope(write: &[&str], unlock: &[&str], protected: &[&str]) -> Scope {
        Scope::new(&globs(write), &globs(unlock), &globs(protected)).unwrap()
    }

    #[test]
    fn reads_the_ways_people_write_a_path() {
        for written in ["src", "src/", "./src", "src/**"] {
            assert_eq!(
                scope(&[written], &[], &[]).judge("src/deep/file.rs"),
                Verdict::Allowed,
                "{written}"
            );
        }
        let one_file = scope(&["src/lib.rs"], &[], &[]);
        assert_eq!(one_file.judge("src/lib.rs"), Verdict::Allowed);
        assert_eq!(one_file.judge("src/main.rs"), Verdict::OutOfScope);
    }

    #[test]
    fn refuses_paths_that_leave_the_project() {
        for bad in [
            "/etc",
            "../other",
            "src/../../x",
            "",
            "  ",
            "C:\\x",
            "src/*a*.rs",
            "src/{a,b}.rs",
        ] {
            assert!(Scope::new(&globs(&[bad]), &[], &[]).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn protected_files_need_an_explicit_unlock() {
        let everything = scope(&["**"], &[], &["tests"]);
        for path in [
            "AGENTS.md",
            "docs/claude.md", // same file as CLAUDE.md on macOS and Windows
            ".github/workflows/ci.yml",
            "tests/login.rs",
        ] {
            assert_eq!(everything.judge(path), Verdict::Protected, "{path}");
        }
        assert_eq!(everything.judge("src/lib.rs"), Verdict::Allowed);

        let unlocked = scope(&["src"], &["tests/login.rs"], &["tests"]);
        assert_eq!(unlocked.judge("tests/login.rs"), Verdict::Allowed);
        assert_eq!(unlocked.judge("tests/other.rs"), Verdict::Protected);
    }

    #[test]
    fn finds_tickets_that_could_touch_the_same_file() {
        let meets = |a: &str, b: &str| {
            let one_way = |held: &str, wanted: &str| {
                let mut occupied = Occupied::default();
                occupied.add(&scope(&[held], &[], &[]));
                occupied.clashes_with(&scope(&[wanted], &[], &[]))
            };
            assert_eq!(one_way(a, b), one_way(b, a), "{a} and {b}");
            one_way(a, b)
        };
        assert!(meets("src", "src/lib.rs"));
        assert!(meets("src/*.rs", "src/lib.rs"));
        assert!(meets("SRC", "src/lib.rs"), "the same folder on macOS");
        assert!(meets("**", "docs/a.md"));
        assert!(meets("**/*.md", "src/a"));
        assert!(!meets("src/a", "src/b"));
        assert!(!meets("docs", "src"));
        // `src/ab` is not inside `src/a`.
        assert!(!meets("src/a", "src/ab"));
    }

    #[test]
    fn files_are_free_again_when_the_last_ticket_lets_go() {
        let (folder, file) = (scope(&["src"], &[], &[]), scope(&["src/a.rs"], &[], &[]));
        let mut occupied = Occupied::default();
        occupied.add(&folder);
        occupied.add(&file);
        occupied.remove(&folder);
        assert!(occupied.clashes_with(&folder), "the file is still held");
        assert!(!occupied.clashes_with(&scope(&["src/b.rs"], &[], &[])));
        occupied.remove(&file);
        assert!(!occupied.clashes_with(&folder));
    }
}
