//! The only network boundary of 'mobile'. No listener, cookies, redirects,
//! system proxies or server-selected destinations. Never echo response bodies.
use std::time::Duration;

use aixlarity_core::locale::text;
use anyhow::{bail, ensure, Result};
use reqwest::header::{HeaderValue, AUTHORIZATION};
use reqwest::{Client, RequestBuilder, Response, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::json;

use super::{
    envelope::{Envelope, Receipt},
    uuid, Ack, Request, Status,
};

// Never persisted, logged, cloned or formatted. Clear the session's own buffer
// on every exit. HTTP and TLS can still make transient copies in process memory.
#[derive(Deserialize)]
struct Token(String);

impl Drop for Token {
    fn drop(&mut self) {
        let mut bytes = std::mem::take(&mut self.0).into_bytes();
        bytes.fill(0);
        std::hint::black_box(bytes);
    }
}

#[derive(Deserialize)]
pub(super) struct Link {
    pub(super) id: String,
    token: Token,
    pub owner: String,
}

impl Link {
    /// Different projects can share a desktop label. Both ends already
    /// know this random public ID. Never use the display hint to authorize.
    pub fn reference(&self) -> String {
        self.id
            .chars()
            .take(6)
            .collect::<String>()
            .to_ascii_uppercase()
    }

    pub fn validate(&self) -> Result<()> {
        uuid(&self.id)?;
        // The account is untrusted terminal input. Never display control
        // sequences, directional overrides or a shortened account identifier.
        if let Some(id) = self.owner.strip_prefix('#') {
            uuid(id)?;
            return Ok(());
        }
        ensure!(
            self.owner.len() <= 254
                && !self.owner.contains("..")
                && self.owner.split_once('@').is_some_and(|(user, domain)| {
                    (1..=64).contains(&user.len())
                        && user
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"._+%-".contains(&c))
                        && domain
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c))
                        && domain.rsplit_once('.').is_some_and(|(name, suffix)| {
                            !name.is_empty()
                                && (2..=63).contains(&suffix.len())
                                && suffix.bytes().all(|c| c.is_ascii_alphabetic())
                        })
                }),
            text("轉送服務回傳的帳號無效", "Invalid relay account")
        );
        Ok(())
    }

    fn authorization(&self) -> Result<HeaderValue> {
        let token = &self.token.0;
        ensure!(
            token.len() == 43
                && token
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
            text("轉送服務回傳的權杖無效", "Invalid relay token")
        );
        let mut header = HeaderValue::from_str(&format!("Bearer {token}"))?;
        header.set_sensitive(true);
        Ok(header)
    }
}

#[derive(Deserialize)]
pub(super) struct Reply {
    pub command: Option<Request>,
    pub goal: Option<Envelope>,
    pub pro: bool,
}

pub(super) enum Sync {
    Revoked,
    Retry,
    Received(Reply),
}

pub(super) struct Relay {
    client: Client,
    origin: Url,
}

fn origin(server: &str) -> Result<Url> {
    let invalid = || {
        anyhow::anyhow!(text(
            "請使用 HTTPS 網址，僅限本機開發時使用 HTTP 回送位址",
            "Use an HTTPS origin, or HTTP on a loopback IP for development"
        ))
    };
    let authority = server.split_once("://").ok_or_else(invalid)?.1;
    if authority
        .trim_end_matches('/')
        .contains(['/', '@', '?', '#', '\\'])
        || server.contains(char::is_whitespace)
        || server.contains(char::is_control)
    {
        return Err(invalid());
    }
    let url = Url::parse(server).map_err(|_| invalid())?;
    if !url.has_host()
        || url.path() != "/"
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(invalid());
    }
    match (url.scheme(), url.host_str()) {
        ("https", _) | ("http", Some("127.0.0.1" | "[::1]")) => Ok(url),
        _ => Err(invalid()),
    }
}

fn revoked(status: StatusCode) -> bool {
    matches!(
        status,
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND | StatusCode::GONE
    )
}

// A socket can disappear after the response headers. Keep any outstanding
// acknowledgment for the next poll then, just as for a connection error.
async fn decode<T: DeserializeOwned>(mut response: Response) -> Result<Option<T>> {
    let mut body = Vec::new();
    let result = loop {
        match response.chunk().await {
            Err(_) => break Ok(None),
            Ok(None) => {
                break serde_json::from_slice(&body).map(Some).map_err(|_| {
                    anyhow::anyhow!(text("轉送服務回傳的資料格式有誤", "Invalid relay reply"))
                })
            }
            Ok(Some(chunk)) if body.len() + chunk.len() <= 16 * 1024 => {
                body.extend_from_slice(&chunk)
            }
            _ => {
                break Err(anyhow::anyhow!(text(
                    "轉送服務回傳的資料量過大",
                    "Relay reply too large"
                )))
            }
        }
    };
    body.fill(0);
    std::hint::black_box(body);
    result
}

impl Relay {
    pub fn new(server: &str, project: bool) -> Result<Self> {
        let origin = origin(server)?;
        // A production URL remains the default for existing status links.
        // A project grant is a local preview. Never send a pairing code to
        // the production service, even if someone omits --server.
        ensure!(
            !project || (matches!(origin.host_str(), Some("127.0.0.1" | "[::1]"))
                && origin.port().is_some_and(|port| port >= 1024)),
            text(
                "手機交辦僅供本機測試。請加上手機顯示的 --server 和本機位址。",
                "Phone requests are local preview only. Use --server with the loopback address shown on the phone."
            )
        );
        let client = Client::builder()
            .https_only(origin.scheme() == "https")
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .build()?;
        Ok(Self { client, origin })
    }

    fn post(&self, path: &'static str) -> RequestBuilder {
        let mut url = self.origin.clone();
        url.set_path(path);
        self.client.post(url)
    }

    pub async fn link(
        &self,
        code: &str,
        label: &str,
        allow_resume: bool,
        tag: Option<&str>,
    ) -> Result<Link> {
        let mut message = json!({"code":code,"label":label,"allowResume":allow_resume});
        if let Some(tag) = tag {
            message["goalTag"] = json!(tag);
        }
        let response = self
            .post("/v1/bridge/link")
            .json(&message)
            .send()
            .await
            .map_err(|_| anyhow::anyhow!(text("無法連上轉送服務", "Could not reach the relay")))?;
        ensure!(
            response.status().is_success(),
            text(
                "配對失敗。請確認轉送服務是否正常，並在手機上取得新配對碼。",
                "Pairing failed. Check the relay and request a new code on your phone."
            )
        );
        let link: Link = decode(response).await?.ok_or_else(|| {
            anyhow::anyhow!(text(
                "轉送服務回傳的配對資料不完整",
                "Incomplete pairing reply"
            ))
        })?;
        link.authorization()?;
        Ok(link)
    }

    pub async fn sync(
        &self,
        link: &Link,
        status: &Status,
        ack: Option<&Ack>,
        can_receive: Option<bool>,
        receipt: Option<&Receipt>,
    ) -> Result<Sync> {
        let mut message = json!({"status": status});
        if let Some(ready) = can_receive {
            message["canReceive"] = json!(ready);
        }
        if let Some(value) = receipt {
            message["goalAck"] = json!(value);
        }
        if let Some(ack) = ack {
            message["ack"] = json!(ack);
        }
        let response = self
            .post("/v1/bridge/sync")
            .header(AUTHORIZATION, link.authorization()?)
            .json(&message)
            .send()
            .await;
        let Ok(response) = response else {
            return Ok(Sync::Retry);
        };
        let status = response.status();
        if revoked(status) {
            return Ok(Sync::Revoked);
        }
        if status.is_server_error()
            || status == StatusCode::TOO_MANY_REQUESTS
            || status == StatusCode::REQUEST_TIMEOUT
        {
            return Ok(Sync::Retry);
        }
        if !status.is_success() {
            bail!(text(
                "轉送服務拒絕了同步請求",
                "Relay refused the sync request"
            ));
        }
        Ok(decode(response).await?.map_or(Sync::Retry, Sync::Received))
    }

    pub async fn unlink(&self, link: &Link) -> bool {
        let Ok(header) = link.authorization() else {
            return false;
        };
        self.post("/v1/bridge/unlink")
            .header(AUTHORIZATION, header)
            .timeout(Duration::from_secs(4))
            .json(&json!({}))
            .send()
            .await
            .is_ok_and(|reply| reply.status().is_success() || revoked(reply.status()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirmation_displays_only_whole_account_ids_or_emails() {
        let valid = |owner: &str| {
            Link {
                id: "550e8400-e29b-41d4-a716-446655440000".into(),
                token: Token(String::new()),
                owner: owner.into(),
            }
            .validate()
            .is_ok()
        };
        assert!(valid("#550e8400-e29b-41d4-a716-446655440000"));
        assert!(valid("user+mobile@example.org"));
        for bad in [
            "#550e8400",
            "#550e8400-e29b-41d4-a716-446655440000x",
            "550e8400-e29b-41d4-a716-446655440000",
            "user@example.org\n",
            "user@example.org\u{1b}[0m",
            "a@b@c",
            "abc\u{202e}@example.org",
        ] {
            assert!(!valid(bad));
        }
    }

    #[test]
    fn project_pairing_never_defaults_to_the_live_service() {
        let live = "https://mobile.aixlarity.com";
        assert!(Relay::new(live, false).is_ok());
        for addr in [
            live,
            "https://relay.example:61979",
            "http://127.0.0.1",
            "http://127.0.0.1:80",
        ] {
            assert!(Relay::new(addr, true).is_err());
        }
        for local in ["http://127.0.0.1:61979", "http://[::1]:61979"] {
            assert!(Relay::new(local, true).is_ok());
        }
    }

    #[test]
    fn requires_a_bare_origin_and_only_allows_local_http() {
        for url in [
            "https://mobile.aixlarity.com",
            "https://example.org:4040/",
            "http://127.0.0.1:8787",
            "http://[::1]:8787",
        ] {
            assert!(origin(url).is_ok(), "{url}");
        }
        for url in [
            "http://example.org",
            "http://127.0.0.1.evil.test",
            "http://localhost",
            "https://user:pass@example.org",
            "https://@example.org",
            "https://example.org/?debug",
            "https://example.org/#fragment",
            "https://example.org/../",
            "https://example.org/path",
            "https://example.org\r\n",
            "file:///tmp/relay",
        ] {
            assert!(origin(url).is_err(), "{url}");
        }
    }
}
