//! A message to wherever the user is: their phone, or a channel of their team.
//!
//! No service of ours is in between. The user names an address that takes messages: a
//! topic of ntfy (an open-source program that also runs on one's own server), or an
//! incoming webhook of Slack, Mattermost, Teams or Discord. Whoever runs that service
//! can read what is sent, so it says that somebody is needed, and not what for.

use std::fmt;
use std::io;
use std::time::Duration;

use reqwest::Url;
use serde_json::json;

const PATIENCE: Duration = Duration::from_secs(15);

/// Whoever knows it can write there, so it is never printed.
#[derive(Clone, PartialEq)]
pub struct Address(Url);

impl fmt::Debug for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Address({})", self.host())
    }
}

/// How a service wants its messages.
#[derive(Debug, PartialEq)]
enum Kind {
    /// The body is the text, headers say the rest.
    Ntfy,
    /// `{"text": "…"}`; Slack began with it, and many others take the same.
    Text,
    /// `{"content": "…"}`
    Discord,
}

impl Address {
    pub fn parse(text: &str) -> Result<Self, String> {
        let bad = "This is no address for messages. It begins with https://";
        let url = Url::parse(text.trim()).map_err(|_| bad.to_string())?;
        // Without a path, nobody is named who should get it.
        let is_whole = url.has_host() && url.path().len() > 1;
        match url.scheme() {
            "https" | "http" if is_whole => Ok(Self(url)),
            _ => Err(bad.to_string()),
        }
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// Who gets to read the messages.
    pub fn host(&self) -> &str {
        self.0.host_str().unwrap_or("")
    }

    fn kind(&self) -> Kind {
        match self.host() {
            "discord.com" | "discordapp.com" => Kind::Discord,
            "hooks.slack.com" => Kind::Text,
            host if host.ends_with(".webhook.office.com") => Kind::Text,
            // Mattermost and Rocket.Chat run on servers of any name.
            _ if self.0.path().starts_with("/hooks/") => Kind::Text,
            _ => Kind::Ntfy,
        }
    }

    /// `page` is what opens when the user taps on the message.
    pub async fn send(&self, text: &str, page: Option<&str>) -> io::Result<()> {
        let client = reqwest::Client::builder()
            .timeout(PATIENCE)
            .build()
            .map_err(io::Error::other)?;
        let request = client.post(self.0.clone());
        let whole = || match page {
            Some(page) => format!("Aixlarity: {text} {page}"),
            None => format!("Aixlarity: {text}"),
        };
        let request = match self.kind() {
            Kind::Text => request.json(&json!({"text": whole()})),
            Kind::Discord => request.json(&json!({"content": whole()})),
            Kind::Ntfy => {
                let request = request.header("Title", "Aixlarity").body(text.to_string());
                match page {
                    Some(page) => request.header("Click", page),
                    None => request,
                }
            }
        };
        // An error of `reqwest` names the whole address.
        let answer = request.send().await;
        let answer =
            answer.map_err(|_| io::Error::other(format!("{} does not answer", self.host())))?;
        match answer.status() {
            status if status.is_success() => Ok(()),
            status => Err(io::Error::other(format!(
                "{} does not take the message: {status}",
                self.host()
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn knows_how_each_service_wants_it() {
        let kind = |text| Address::parse(text).unwrap().kind();
        assert_eq!(kind("https://ntfy.sh/some-topic"), Kind::Ntfy);
        assert_eq!(kind("http://192.168.1.4:8080/mine"), Kind::Ntfy);
        assert_eq!(kind("https://hooks.slack.com/services/a/b"), Kind::Text);
        assert_eq!(kind("https://chat.example.com/hooks/abc"), Kind::Text);
        assert_eq!(kind("https://discord.com/api/webhooks/1/x"), Kind::Discord);
        for bad in ["", "ntfy.sh/topic", "https://ntfy.sh", "file:///etc/x"] {
            assert!(Address::parse(bad).is_err(), "{bad}");
        }
        let secret = Address::parse("https://ntfy.sh/some-topic").unwrap();
        assert_eq!(format!("{secret:?}"), "Address(ntfy.sh)");
    }

    #[tokio::test]
    async fn sends_the_text_and_what_to_open() {
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/topic", server.local_addr().unwrap());
        let heard = tokio::spawn(async move {
            let mut all = Vec::new();
            for status in ["200 OK", "404 Not Found"] {
                let (mut stream, _) = server.accept().await.unwrap();
                let mut bytes = vec![0; 4096];
                let mut length = 0;
                while !String::from_utf8_lossy(&bytes[..length]).ends_with("wait") {
                    length += stream.read(&mut bytes[length..]).await.unwrap();
                }
                all.push(String::from_utf8_lossy(&bytes[..length]).into_owned());
                let answer = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\n\r\n");
                stream.write_all(answer.as_bytes()).await.unwrap();
            }
            all
        });
        let address = Address::parse(&address).unwrap();
        address
            .send("Two wait", Some("https://mac.example/#goal=a"))
            .await
            .unwrap();
        let error = address.send("Two wait", None).await.unwrap_err();
        assert!(!error.to_string().contains("topic"), "{error}");
        let heard = heard.await.unwrap();
        assert!(heard[0].starts_with("POST /topic HTTP/1.1\r\n"));
        let head = heard[0].to_lowercase();
        assert!(head.contains("click: https://mac.example/#goal=a\r\n"));
        assert!(!heard[1].to_lowercase().contains("click:"));
    }
}
