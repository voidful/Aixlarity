//! Which program a check needs, as far as that can be said without running it.
//!
//! A check that calls a program nobody installed fails whatever the agent does. To
//! find that out from the failed check costs a whole turn of an agent, and the
//! next ones cost the same. To ask the shell beforehand costs nothing.
//!
//! This only speaks up when it is sure. What a ticket could still bring about,
//! such as `./run-tests` or a module of the project, is for the check itself.

/// A cage that cannot be made ends with 1, and that says nothing about a program. In a
/// codespace every ticket was told once that `grep` is missing.
pub const NOT_HERE: i32 = 71;

/// `cargo` of `cargo test`, or `python3` and `pytest` of `python3 -m pytest`.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Need {
    pub program: String,
    pub module: Option<String>,
}

impl Need {
    pub fn of(script: &str) -> Option<Self> {
        let mut rest = script.trim();
        let mut moved = false;
        while let Some(after) = rest.strip_prefix("cd ") {
            let (folder, next) = after.split_once("&&")?;
            if !is_plain(folder.trim().trim_matches('"')) {
                return None;
            }
            moved = true;
            rest = next.trim_start();
        }
        let mut words = rest.split_whitespace();
        let program = words.next().filter(|word| is_name(word))?;
        let is_python = program
            .strip_prefix("python")
            .is_some_and(|version| version.chars().all(|c| c.is_ascii_digit() || c == '.'));
        // Python looks for modules where it is started, so elsewhere it may know
        // some that it does not know here.
        let module = match (is_python && !moved, words.next()) {
            (true, Some("-m")) => words.next().and_then(|name| name.split('.').next()),
            _ => None,
        };
        Some(Self {
            program: program.to_string(),
            module: module.filter(|name| is_name(name)).map(str::to_string),
        })
    }

    /// Files that would make the module part of the project.
    pub fn could_be(&self) -> Vec<String> {
        let module = self.module.iter();
        module
            .flat_map(|name| {
                ["{}.py", "{}/__init__.py", "{}/__main__.py"].map(|file| file.replace("{}", name))
            })
            .collect()
    }

    /// Succeeds if it is there, and ends with [`NOT_HERE`] if not.
    pub fn question(&self) -> String {
        let program = &self.program;
        let find = format!("command -v {program} >/dev/null 2>&1");
        let find = match &self.module {
            None => find,
            // Looks for it without running any of it.
            Some(module) => format!(
                "{find} && {program} -c 'import importlib.util, sys; \
                 sys.exit(importlib.util.find_spec(\"{module}\") is None)' >/dev/null 2>&1"
            ),
        };
        format!("{find} || exit {NOT_HERE}")
    }
}

impl std::fmt::Display for Need {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.module {
            None => write!(f, "`{}`", self.program),
            Some(module) => write!(f, "`{} -m {module}`", self.program),
        }
    }
}

/// Safe in a script without quotes, and no part of the shell's own language except
/// words that it knows, which are there.
fn is_name(word: &str) -> bool {
    let fits = |c: char| c.is_ascii_alphanumeric() || "._+-".contains(c);
    word.chars().all(fits) && word.starts_with(|c: char| c.is_ascii_alphanumeric())
}

fn is_plain(path: &str) -> bool {
    !path.is_empty() && path.split('/').all(|part| part.is_empty() || is_name(part))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_names_only_what_nobody_can_bring_about() {
        let need = |script: &str| Need::of(script).map(|need| need.to_string());
        assert_eq!(need("cargo test --lib").as_deref(), Some("`cargo`"));
        assert_eq!(need("cd web && npm test").as_deref(), Some("`npm`"));
        assert_eq!(
            need("python3 -m pytest.x -q").as_deref(),
            Some("`python3 -m pytest`")
        );
        assert_eq!(need("python3 -m 'a b'").as_deref(), Some("`python3`"));
        assert_eq!(need("cd a && python -m b").as_deref(), Some("`python`"));
        // Could be made by a ticket, or means something else than it says.
        for script in [
            "./run-tests",
            "PATH=bin:$PATH tool",
            "$TOOL x",
            "cd $(pwd) && tool",
            "cd a; tool",
            ". venv/bin/activate && pytest",
            "! grep x y",
            "[ -f x ]",
            "",
        ] {
            assert_eq!(need(script), None, "{script}");
        }
    }
}
