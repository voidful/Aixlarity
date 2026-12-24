//! Issues of GitLab, on gitlab.com or a server of one's own, by their address.
//!
//! What everybody can read needs no login. For the rest there is `glab`, GitLab's own
//! program, which keeps the user's login like `gh` does for GitHub: Aixlarity sees no
//! token.

use std::io;
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;

use crate::github::Issue;

const PATIENCE: Duration = Duration::from_secs(20);

/// Where an issue is, whoever keeps it.
#[derive(Clone, Debug, PartialEq)]
pub enum Address {
    GitHub {
        repository: String,
        number: u64,
    },
    GitLab {
        /// With `https://` and maybe a port.
        origin: String,
        /// `group/subgroup/name`
        project: String,
        number: u64,
    },
}

impl Address {
    /// From what the browser shows above an issue. None: something else.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.contains(char::is_whitespace) {
            return None;
        }
        let text = text.split(['?', '#']).next()?.trim_end_matches('/');
        let (scheme, rest) = text.split_once("://")?;
        if !matches!(scheme, "https" | "http") {
            return None;
        }
        let (host, path) = rest.split_once('/')?;
        // Somebody else's name in front of the host is a trick, not an address.
        if host.is_empty() || host.contains('@') {
            return None;
        }
        // GitLab puts `/-/` between a project and what belongs to it. Newer versions
        // call an issue a work item.
        let gitlab = ["/-/issues/", "/-/work_items/"]
            .iter()
            .find_map(|mark| path.split_once(mark));
        if let Some((project, number)) = gitlab {
            return Some(Self::GitLab {
                origin: format!("{scheme}://{host}"),
                project: project.to_string(),
                number: number.parse().ok()?,
            })
            .filter(|_| project.contains('/'));
        }
        let (repository, number) = path.split_once("/issues/")?;
        let is_repository = repository.split('/').count() == 2;
        (host == "github.com" && is_repository).then_some(Self::GitHub {
            repository: repository.to_string(),
            number: number.parse().ok()?,
        })
    }
}

/// As GitLab tells it.
#[derive(Deserialize)]
struct Told {
    iid: u64,
    title: String,
    description: Option<String>,
    web_url: String,
}

impl From<Told> for Issue {
    fn from(told: Told) -> Self {
        Self {
            number: told.iid,
            title: told.title,
            body: told.description.unwrap_or_default(),
            url: told.web_url,
        }
    }
}

pub async fn issue(origin: &str, project: &str, number: u64) -> io::Result<Issue> {
    let path = format!("projects/{}/issues/{number}", encoded(project));
    let client = reqwest::Client::builder()
        .timeout(PATIENCE)
        // To a sign-in page, for example, which is no answer.
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(io::Error::other)?;
    let answer = client.get(format!("{origin}/api/v4/{path}")).send().await;
    let answer = answer.map_err(|_| io::Error::other(format!("{origin} does not answer")))?;
    if answer.status().is_success() {
        if let Ok(told) = answer.json::<Told>().await {
            return Ok(told.into());
        }
    }
    with_login(origin, &path).await
}

async fn with_login(origin: &str, path: &str) -> io::Result<Issue> {
    let host = origin.split_once("://").map_or(origin, |(_, host)| host);
    let mut command = crate::programs::command("glab");
    command.args(["api", path, "--hostname", host]);
    command.env("NO_PROMPT", "1").stdin(Stdio::null());
    let mut command = tokio::process::Command::from(command);
    let output = tokio::time::timeout(PATIENCE, command.kill_on_drop(true).output());
    let told = match output.await {
        Ok(Ok(output)) if output.status.success() => serde_json::from_slice::<Told>(&output.stdout),
        _ => {
            return Err(io::Error::other(format!(
                "{host} does not show this issue to everybody. With GitLab's program 'glab' and a \
                 login it can be read: glab auth login --hostname {host}. Or copy the text."
            )))
        }
    };
    Ok(told?.into())
}

/// As one part of an address.
fn encoded(text: &str) -> String {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte);
    text.bytes()
        .map(|byte| match plain(byte) {
            true => char::from(byte).to_string(),
            false => format!("%{byte:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_an_issue_by_its_address() {
        let gitlab = |origin: &str, project: &str, number| {
            Some(Address::GitLab {
                origin: origin.into(),
                project: project.into(),
                number,
            })
        };
        assert_eq!(
            Address::parse(" https://gitlab.com/gitlab-org/cli/-/issues/12?x=1#note_3\n"),
            gitlab("https://gitlab.com", "gitlab-org/cli", 12)
        );
        assert_eq!(
            Address::parse("https://git.example.com:8443/a/b/c/-/work_items/7/"),
            gitlab("https://git.example.com:8443", "a/b/c", 7)
        );
        assert_eq!(
            Address::parse("https://github.com/voidful/Aixlarity/issues/3"),
            Some(Address::GitHub {
                repository: "voidful/Aixlarity".into(),
                number: 3
            })
        );
        for other in [
            "Fix https://gitlab.com/a/b/-/issues/1",
            "https://gitlab.com/a/b/-/issues/new",
            "https://gitlab.com@evil.example/a/b/-/issues/1x",
            "https://user@gitlab.com/a/b/-/issues/1",
            "file:///a/b/-/issues/1",
            "https://github.com/a/b/pull/3",
            "Add a search",
        ] {
            assert_eq!(Address::parse(other), None, "{other}");
        }
    }

    /// A stand-in for a server of one's own.
    #[tokio::test]
    async fn reads_what_a_gitlab_server_answers() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", server.local_addr().unwrap());
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = server.accept().await.unwrap();
                let mut request = [0; 4096];
                let length = stream.read(&mut request).await.unwrap();
                let request = String::from_utf8_lossy(&request[..length]);
                let body = r#"{"iid": 7, "title": "Search", "description": "Find\u200b it", "web_url": "u"}"#;
                let (status, body) =
                    match request.starts_with("GET /api/v4/projects/a%2Fb/issues/7 ") {
                        true => ("200 OK", body),
                        false => ("404 Not Found", "{}"),
                    };
                let answer = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
                     Connection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(answer.as_bytes()).await.unwrap();
            }
        });
        let found = issue(&origin, "a/b", 7).await.unwrap();
        assert_eq!(found.as_wish(), "Search\n\nFind it\n\n(u)");
        let error = issue(&origin, "a/b", 8).await.unwrap_err().to_string();
        assert!(error.contains("glab auth login"), "{error}");
    }
}
