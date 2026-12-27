//! Model checks are an explicit, separate client. An agent, repository or
//! incoming RPC cannot choose where to send an environment credential. Only
//! an owner-edited file under the user's home can add destinations.

use super::{canary::Probe, model_family, redact};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    OpenaiCompatible,
    Anthropic,
    Ollama,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub id: String,
    pub kind: Kind,
    pub vendor: String,
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub key_env: Option<String>,
    #[serde(default)]
    pub strict: bool,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub profiles: Vec<Profile>,
    pub probes: Vec<Probe>,
    pub refusal_phrases: Vec<String>,
}

pub(super) fn bad(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

pub(super) fn valid_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_')
        && redact(text, 100) == text
}

pub(crate) fn valid_model(model: &str) -> bool {
    !model.is_empty()
        && model.len() <= 160
        && model
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"./:+_-@".contains(&c))
        && redact(model, 200) == model
}

fn builtins() -> Vec<Profile> {
    use Kind::*;
    [
        (
            "openai",
            OpenaiCompatible,
            "https://api.openai.com/v1",
            "gpt-4.1",
            Some("OPENAI_API_KEY"),
        ),
        (
            "anthropic",
            Anthropic,
            "https://api.anthropic.com/v1",
            "claude-sonnet-4-5",
            Some("ANTHROPIC_API_KEY"),
        ),
        (
            "openrouter",
            OpenaiCompatible,
            "https://openrouter.ai/api/v1",
            "openai/gpt-4.1",
            Some("OPENROUTER_API_KEY"),
        ),
        (
            "ollama",
            Ollama,
            "http://127.0.0.1:11434/v1",
            "llama3.2",
            None,
        ),
    ]
    .into_iter()
    .map(|(id, kind, base_url, model, key)| Profile {
        id: id.into(),
        kind,
        vendor: id.into(),
        base_url: base_url.into(),
        model: model.into(),
        key_env: key.map(str::to_owned),
        strict: false,
    })
    .collect()
}

impl Profile {
    pub fn endpoint(&self) -> io::Result<Url> {
        let invalid = || {
            bad("Use a valid HTTPS base URL or an HTTP loopback address without embedded credentials, query or fragment.")
        };
        let mut url = Url::parse(&self.base_url).map_err(|_| invalid())?;
        let local = matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"));
        if !(url.scheme() == "https" || local && url.scheme() == "http")
            || self.kind == Kind::Ollama && !local
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || self.base_url.len() > 512
            || redact(&self.base_url, 512) != self.base_url
        {
            return Err(invalid());
        }
        let path = url.path().trim_end_matches('/');
        let path = match self.kind {
            Kind::Anthropic if path.is_empty() => "/v1/messages".to_owned(),
            Kind::Anthropic => format!("{path}/messages"),
            _ => format!("{path}/chat/completions"),
        };
        url.set_path(&path);
        Ok(url)
    }

    fn validate(&self) -> io::Result<()> {
        self.endpoint()?;
        let invalid_key = self.key_env.as_deref().is_some_and(|key| {
            key.len() > 96
                || !key.ends_with("_API_KEY")
                || !key
                    .bytes()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
        });
        if invalid_key
            || (self.kind != Kind::Ollama && self.key_env.is_none())
            || !valid_id(&self.id)
            || self.id == "demo"
            || !valid_id(&self.vendor)
            || self.vendor == "demo"
            || !valid_model(&self.model)
        {
            return Err(bad(
                "Check the profile ID, vendor, model and API key environment variable name.",
            ));
        }
        Ok(())
    }

    pub fn independent_of(&self, primary: &Self) -> io::Result<()> {
        let a = self.endpoint()?;
        let b = primary.endpoint()?;
        let providers = |p: &Profile, url: &Url| {
            let mut names = HashSet::new();
            names.insert(model_family(&p.vendor).unwrap_or(&p.vendor).to_string());
            if let Some(family) = model_family(&p.model) {
                names.insert(family.to_string());
            }
            if let Some(host) = url.host_str() {
                let host = host.trim_end_matches('.');
                if matches!(host, "localhost" | "127.0.0.1" | "[::1]") {
                    names.insert("loopback".into());
                }
                names.insert(host.to_ascii_lowercase());
                for (domain, vendor) in [
                    ("anthropic.com", "anthropic"),
                    ("openai.com", "openai"),
                    ("googleapis.com", "google"),
                    ("openrouter.ai", "openrouter"),
                    ("x.ai", "xai"),
                ] {
                    if host == domain || host.ends_with(&format!(".{domain}")) {
                        names.insert(vendor.into());
                    }
                }
            }
            names
        };
        if self.id == primary.id
            || self.model.eq_ignore_ascii_case(&primary.model)
            || (self.key_env.is_some() && self.key_env == primary.key_env)
            || !providers(self, &a).is_disjoint(&providers(primary, &b))
        {
            return Err(bad(
                "Choose an independent auditor with a different provider and model family.",
            ));
        }
        Ok(())
    }
}

/// Resolve the parent even before the settings folder exists. A symlink
/// higher up (including a HOME alias) can otherwise route both the history
/// and a provider URL through the repository. Never create a file to test it.
pub(super) fn private_home(home: &Path, project: &Path) -> io::Result<PathBuf> {
    let invalid =
        || bad("Use a private settings folder outside the project or disable local history.");
    if !home.is_absolute() {
        return Err(invalid());
    }
    let parent = home.parent().ok_or_else(invalid)?.canonicalize()?;
    let home = parent.join(home.file_name().ok_or_else(invalid)?);
    let resolved = match home.symlink_metadata() {
        Ok(meta) if meta.is_dir() => home.canonicalize()?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => home,
        _ => return Err(invalid()),
    };
    if resolved.starts_with(project) {
        return Err(invalid());
    }
    Ok(resolved)
}

impl Settings {
    pub fn load(home: &Path, project: &Path) -> io::Result<Self> {
        let home = private_home(home, &project.canonicalize()?)?;
        let path = home.join("oversight.json");
        let mut settings = match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Ok(meta) if meta.is_file() && meta.len() <= 128 * 1024 => {
                let raw = fs::read(&path)
                    .map_err(|_| bad("Cannot read the local oversight settings."))?;
                serde_json::from_slice(&raw).map_err(|_| {
                    bad("Invalid oversight.json. Use profile metadata and environment variable names only.")
                })?
            }
            _ => {
                return Err(bad(
                    "Use a regular oversight.json under your home folder, at most 128 KiB.",
                ))
            }
        };
        let mut profiles = builtins();
        if settings.profiles.len() > 32
            || settings.probes.len() > 24
            || settings.refusal_phrases.len() > 40
            || settings
                .refusal_phrases
                .iter()
                .any(|p| p.trim().is_empty() || p.len() > 200)
        {
            return Err(bad(
                "Too many profiles, probes or refusal phrases in oversight.json.",
            ));
        }
        for profile in settings.profiles {
            profile.validate()?;
            if profiles.iter().any(|existing| existing.id == profile.id) {
                return Err(bad(
                    "Use a unique custom profile ID. Built-in profiles cannot be replaced.",
                ));
            }
            profiles.push(profile);
        }
        settings.profiles = profiles;
        Ok(settings)
    }

    pub fn select(&self, id: &str, model: Option<&str>) -> io::Result<Profile> {
        let mut p = self
            .profiles
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .ok_or_else(|| bad("Unknown oversight profile. Check your local settings."))?;
        if let Some(name) = model {
            p.model = name.to_owned();
        }
        p.validate()?;
        Ok(p)
    }
}
