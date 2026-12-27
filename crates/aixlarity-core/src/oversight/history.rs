//! Bounded per-project history. No credentials, raw Git patches or preview
//! fragments. Independent, atomically published files keep a CLI check from
//! overwriting the result of a desktop check running at the same time.

use super::{
    canary::{Baseline, Measurement},
    profile::bad,
    second::Opinion,
    Audit, Severity,
};
use crate::goals::journal::now_ms;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};
use uuid::Uuid;

const WEEK: u64 = 7 * 24 * 3600 * 1000;
const LIMIT: u64 = 512 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Body {
    Canary {
        measurement: Measurement,
    },
    Audit {
        source: Source,
        audit: Audit,
        opinion: Option<Opinion>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Source {
    Working,
    Revisions { range: String },
    Patch,
    Rule { path: String },
    Demo,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Counts {
    pub critical: usize,
    pub high: usize,
    pub medium: usize,
}

impl Counts {
    fn add(&mut self, level: Severity) {
        match level {
            Severity::Critical => self.critical += 1,
            Severity::High => self.high += 1,
            Severity::Medium => self.medium += 1,
        }
    }

    pub fn hits(&self, level: Severity) -> bool {
        self.critical > 0
            || level <= Severity::High && self.high > 0
            || level == Severity::Medium && self.medium > 0
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Run {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_of: Option<String>,
    pub started_at: u64,
    pub finished_at: u64,
    pub utc: String,
    pub local: Option<String>,
    pub demo: bool,
    pub incomplete: bool,
    pub counts: Counts,
    #[serde(flatten)]
    pub data: Body,
}

impl Run {
    pub fn new(started_at: u64, data: Body) -> Self {
        let mut counts = Counts::default();
        let (demo, incomplete) = match &data {
            Body::Canary { measurement: m } => {
                m.levels().for_each(|s| counts.add(s));
                (m.scenario.is_some(), m.stats.completed != m.stats.total)
            }
            Body::Audit {
                source,
                audit,
                opinion,
            } => {
                audit.findings.iter().for_each(|f| counts.add(f.severity));
                if let Some(level) = opinion.as_ref().and_then(Opinion::level) {
                    counts.add(level);
                }
                (
                    source == &Source::Demo,
                    audit
                        .findings
                        .iter()
                        .any(|f| f.signal == super::Signal::Incomplete)
                        || opinion.as_ref().is_some_and(|o| o.answer.is_none()),
                )
            }
        };
        Self {
            id: Uuid::new_v4().to_string(),
            review_of: None,
            started_at,
            finished_at: now_ms(),
            utc: httpdate::fmt_http_date(UNIX_EPOCH + Duration::from_millis(started_at)),
            local: local_time(started_at),
            demo,
            incomplete,
            counts,
            data,
        }
    }

    /// 1 is a policy finding, 2 means no complete answer was possible.
    pub fn exit_code(&self, level: Severity) -> i32 {
        if self.counts.hits(level) {
            1
        } else if self.incomplete {
            2
        } else {
            0
        }
    }
}

// std::time has no timezone conversion. Ask the operating system at the
// measured instant so a daylight-saving boundary uses the correct offset.
// The UTC timestamp and Unix milliseconds are available on all platforms.
fn local_time(ms: u64) -> Option<String> {
    #[cfg(unix)]
    {
        let args = if cfg!(target_os = "macos") {
            vec!["-r".to_owned(), (ms / 1000).to_string()]
        } else {
            vec!["-d".to_owned(), format!("@{}", ms / 1000)]
        };
        let mut cmd = std::process::Command::new("/bin/date");
        if !Path::new("/bin/date").exists() {
            cmd = std::process::Command::new("/usr/bin/date");
        }
        cmd.env_clear();
        if let Some(tz) = std::env::var_os("TZ") {
            cmd.env("TZ", tz);
        }
        let out = cmd.args(args).arg("+%Y-%m-%d %H:%M:%S %z").output().ok()?;
        let text = String::from_utf8(out.stdout).ok()?;
        if out.status.success() {
            return Some(text.trim().into());
        }
    }
    let _ = ms;
    None
}

/// A separate home, never the project's .aixlarity directory.
pub struct History {
    home: PathBuf,
    scope: String,
}

impl History {
    pub fn new(home: &Path, project: &Path) -> io::Result<Self> {
        let project = project.canonicalize()?;
        Ok(Self {
            home: super::profile::private_home(home, &project)?,
            scope: format!(
                "{:016x}",
                crate::cache::prompt_hash(&project.to_string_lossy())
            ),
        })
    }

    fn directory(&self, create: bool) -> io::Result<Option<PathBuf>> {
        let mut path = self.home.clone();
        for part in ["", "oversight", &self.scope] {
            if !part.is_empty() {
                path.push(part);
            }
            if create {
                let mut builder = fs::DirBuilder::new();
                #[cfg(unix)]
                std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
                match builder.create(&path) {
                    Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
                    _ => {}
                }
            }
            match path.symlink_metadata() {
                Ok(meta) if meta.is_dir() => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
                _ => return Err(bad("Local history needs a regular, private folder.")),
            }
        }
        Ok(Some(path))
    }

    fn files(&self, prune: bool) -> io::Result<Vec<PathBuf>> {
        let Some(dir) = self.directory(false)? else {
            return Ok(vec![]);
        };
        let mut files = vec![];
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let name = entry.file_name();
            let Some((stamp, id)) = name
                .to_str()
                .and_then(|n| n.strip_suffix(".json"))
                .and_then(|s| s.split_once('-'))
            else {
                continue;
            };
            if stamp.len() != 13 || id.len() != 36 || Uuid::parse_str(id).is_err() {
                continue;
            }
            let Ok(ms) = stamp.parse::<u64>() else {
                continue;
            };
            files.push((ms, entry.path()));
        }
        files.sort_unstable_by(|a, b| b.cmp(a));
        let now = now_ms();
        let since = now.saturating_sub(WEEK);
        let mut paths = vec![];
        for (at, path) in files {
            // A backwards clock adjustment must neither hide the last good
            // baseline nor cause an older check to delete a later one.
            if at > now {
                continue;
            }
            if at >= since && paths.len() < 64 {
                paths.push(path);
            } else if prune {
                let _ = fs::remove_file(path);
            }
        }
        Ok(paths)
    }

    pub fn recent(&self) -> io::Result<Vec<Run>> {
        let mut runs = vec![];
        for path in self.files(false)? {
            let mut bytes = Vec::new();
            let file = match fs::File::open(&path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                other => other?,
            };
            file.take(LIMIT + 1).read_to_end(&mut bytes)?;
            let run: Run = serde_json::from_slice(&bytes)
                .map_err(|_| bad("Cannot read an oversight history entry."))?;
            if path.file_name() != Some(std::ffi::OsStr::new(&Self::filename(&run)))
                || bytes.len() as u64 > LIMIT
            {
                return Err(bad("Invalid oversight history entry."));
            }
            runs.push(run);
        }
        Ok(runs)
    }

    fn filename(run: &Run) -> String {
        format!("{}-{}.json", run.started_at, run.id)
    }

    pub fn save(&self, run: &Run) -> io::Result<()> {
        let dir = self
            .directory(true)?
            .ok_or_else(|| bad("Cannot create local history."))?;
        if Uuid::parse_str(&run.id).is_err() {
            return Err(bad("Invalid report identifier."));
        }
        let bytes = serde_json::to_vec(run)?;
        if bytes.len() as u64 > LIMIT {
            return Err(bad("Report exceeds the local history limit."));
        }
        let target = dir.join(Self::filename(run));
        let tmp = dir.join(format!(".{}.tmp", Uuid::new_v4()));
        write_new(&tmp, &bytes)?;
        if let Err(e) = fs::rename(&tmp, target) {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        self.files(true)?;
        Ok(())
    }
}

pub fn baseline(runs: &[Run], key: &str) -> Option<Baseline> {
    runs.iter().find_map(|run| match &run.data {
        Body::Canary { measurement: m }
            if !run.demo && m.comparison_key == key && m.usable_baseline() =>
        {
            Some(Baseline {
                id: run.id.clone(),
                stats: m.stats.clone(),
            })
        }
        _ => None,
    })
}

pub fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    if let Err(e) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        let _ = fs::remove_file(path);
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_project_keeps_a_private_week_of_at_most_64_results() {
        let root = std::env::temp_dir().join(format!("oversight-{}", Uuid::new_v4()));
        let project = root.join("orders");
        let other = root.join("search");
        let home = root.join(".aixlarity");
        fs::create_dir_all(&project).unwrap();
        fs::create_dir(&other).unwrap();
        let store = History::new(&home, &project).unwrap();
        assert!(store.recent().unwrap().is_empty());
        assert!(!home.exists());
        let now = now_ms();
        let mut run = Run::new(
            now,
            Body::Audit {
                source: Source::Working,
                audit: Audit::default(),
                opinion: None,
            },
        );
        let dir = store.directory(true).unwrap().unwrap();
        // Populate directly to exercise read vs prune without doing 67 fsyncs.
        let seed = |run: &mut Run, stamp| {
            run.id = Uuid::new_v4().to_string();
            run.started_at = stamp;
            let path = dir.join(History::filename(run));
            fs::write(&path, serde_json::to_vec(run).unwrap()).unwrap();
            path
        };
        let expired = seed(&mut run, now - WEEK - 1000);
        let future = seed(&mut run, now + WEEK);
        let kept = dir.join("notes.json");
        fs::write(&kept, b"unchanged").unwrap();
        for i in 1..=65 {
            seed(&mut run, now - i);
        }
        let recent = store.recent().unwrap();
        assert_eq!(recent.len(), 64);
        assert_eq!(recent[0].started_at, now - 1);
        assert_eq!(recent[63].started_at, now - 64);
        assert!(expired.exists());
        run.id = Uuid::new_v4().to_string();
        run.started_at = now;
        store.save(&run).unwrap();
        assert_eq!(store.recent().unwrap()[0].id, run.id);
        assert!(!expired.exists());
        assert!(future.exists());
        assert_eq!(fs::read(&kept).unwrap(), b"unchanged");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 66);
        assert!(History::new(&home, &other)
            .unwrap()
            .recent()
            .unwrap()
            .is_empty());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for path in [dir.clone(), dir.join(History::filename(&run))] {
                assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
            }
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn neither_history_nor_live_settings_may_reach_into_the_repository_through_an_alias() {
        use super::super::profile::Settings;
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("oversight-{}", Uuid::new_v4()));
        let project = root.join("project");
        let elsewhere = root.join("elsewhere");
        fs::create_dir_all(&project).unwrap();
        fs::create_dir(&elsewhere).unwrap();
        symlink(&project, root.join("alias")).unwrap();
        for home in [
            project.join(".aixlarity"),
            root.join("alias/.aixlarity"),
            elsewhere.join("../project/.aixlarity"),
            root.join("alias"),
        ] {
            assert!(History::new(&home, &project).is_err());
            assert!(Settings::load(&home, &project).is_err());
        }
        assert!(project.read_dir().unwrap().next().is_none());
        let home = elsewhere.join(".aixlarity");
        fs::create_dir(&home).unwrap();
        symlink(&project, home.join("oversight")).unwrap();
        let store = History::new(&home, &project).unwrap();
        assert!(store.directory(true).is_err());
        assert!(store.recent().is_err());
        assert!(project.read_dir().unwrap().next().is_none());
        fs::write(project.join("settings"), b"{}").unwrap();
        symlink(project.join("settings"), home.join("oversight.json")).unwrap();
        assert!(Settings::load(&home, &project).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
