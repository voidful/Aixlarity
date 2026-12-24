//! The only way out of a cage that holds a whole agent.
//!
//! An agent has to reach the service of its maker, and nothing else. A sandbox of
//! the system can tell addresses apart, but not names, and behind one address there
//! are many services. So the cage lets through one port on this computer, and this
//! listens there: it is told a name, looks whether it is on the list, and only then
//! connects. What is said on the connection stays between the two ends, because it is
//! encrypted for the service and not for us. Claude Code's sandbox works the same way.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;

/// Where it is found inside a cage that has a network of its own.
pub const PORT_INSIDE: u16 = 3128;
/// Nobody needs a longer greeting than this.
const LONGEST: usize = 8_192;

/// Ends with everything that runs through it when it is dropped.
#[derive(Debug)]
pub struct Gateway {
    /// Port on this computer. `None` if it listens at a socket.
    pub port: Option<u16>,
    pub socket: Option<PathBuf>,
    _task: JoinSet<()>,
}

impl Gateway {
    /// On macOS a cage shares our network, so a port is enough.
    pub async fn at_a_port(hosts: Vec<String>) -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let port = listener.local_addr()?.port();
        let mut task = JoinSet::new();
        task.spawn(async move {
            let (hosts, mut visits) = (Arc::new(hosts), JoinSet::new());
            while let Ok((stream, _)) = listener.accept().await {
                visits.spawn(serve(stream, hosts.clone()));
                while visits.try_join_next().is_some() {}
            }
        });
        Ok(Self {
            port: Some(port),
            socket: None,
            _task: task,
        })
    }

    /// On Linux a cage has a network of its own. A file is what both sides can see.
    #[cfg(unix)]
    pub async fn at_a_socket(hosts: Vec<String>, socket: &Path) -> io::Result<Self> {
        let _ = std::fs::remove_file(socket);
        let listener = tokio::net::UnixListener::bind(socket)?;
        let mut task = JoinSet::new();
        task.spawn(async move {
            let (hosts, mut visits) = (Arc::new(hosts), JoinSet::new());
            while let Ok((stream, _)) = listener.accept().await {
                visits.spawn(serve(stream, hosts.clone()));
                while visits.try_join_next().is_some() {}
            }
        });
        Ok(Self {
            port: None,
            socket: Some(socket.to_path_buf()),
            _task: task,
        })
    }
}

async fn serve(mut inside: impl AsyncRead + AsyncWrite + Unpin, hosts: Arc<Vec<String>>) {
    let greeting = tokio::time::timeout(Duration::from_secs(10), read_greeting(&mut inside));
    let Ok(Ok(greeting)) = greeting.await else {
        return;
    };
    let answer = match target(&greeting) {
        Some((host, port)) if may_reach(&hosts, host) && port == 443 => {
            match TcpStream::connect((host, port)).await {
                Ok(mut outside) => {
                    let hello = b"HTTP/1.1 200 Connection established\r\n\r\n";
                    if inside.write_all(hello).await.is_ok() {
                        let _ = tokio::io::copy_bidirectional(&mut inside, &mut outside).await;
                    }
                    return;
                }
                Err(error) => (
                    "502 Bad Gateway",
                    format!("{host} cannot be reached: {error}"),
                ),
            }
        }
        Some((host, port)) => (
            "403 Forbidden",
            format!("Aixlarity: this ticket may not reach {host}:{port}"),
        ),
        None => (
            "403 Forbidden",
            "Aixlarity: only encrypted connections go through here".to_string(),
        ),
    };
    let (status, text) = answer;
    let answer = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{text}",
        text.len()
    );
    let _ = inside.write_all(answer.as_bytes()).await;
}

/// The head of the request and nothing after it: what follows belongs to the service.
async fn read_greeting(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<String> {
    let mut greeting = Vec::new();
    while !greeting.ends_with(b"\r\n\r\n") {
        if greeting.len() >= LONGEST {
            return Err(io::Error::other("the greeting does not end"));
        }
        greeting.push(stream.read_u8().await?);
    }
    String::from_utf8(greeting).map_err(io::Error::other)
}

fn target(greeting: &str) -> Option<(&str, u16)> {
    let mut words = greeting.lines().next()?.split_whitespace();
    if words.next()? != "CONNECT" {
        return None;
    }
    let (host, port) = words.next()?.rsplit_once(':')?;
    Some((host, port.parse().ok()?))
}

/// `*.example.com` stands for everything below it, but not for the name itself.
pub fn may_reach(hosts: &[String], host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    hosts.iter().any(|allowed| {
        let allowed = allowed.to_ascii_lowercase();
        match allowed.strip_prefix('*') {
            Some(end) => end.starts_with('.') && host.len() > end.len() && host.ends_with(end),
            None => host == allowed,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn ask(port: u16, greeting: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        stream.write_all(greeting.as_bytes()).await.unwrap();
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer).await;
        answer
    }

    #[test]
    fn names_are_compared_whole() {
        let hosts = ["api.example.com".to_string(), "*.crates.io".to_string()];
        for yes in ["api.example.com", "API.example.com.", "static.crates.io"] {
            assert!(may_reach(&hosts, yes), "{yes}");
        }
        for no in [
            "example.com",
            "evil-api.example.com",
            "api.example.com.evil.net",
            "crates.io",
            "evilcrates.io",
            "",
        ] {
            assert!(!may_reach(&hosts, no), "{no}");
        }
    }

    #[tokio::test]
    async fn only_what_is_on_the_list_gets_through() {
        let gateway = Gateway::at_a_port(vec!["localhost".into()]).await.unwrap();
        let port = gateway.port.unwrap();
        for (greeting, says) in [
            (
                "CONNECT example.com:443 HTTP/1.1\r\n\r\n",
                "may not reach example.com:443",
            ),
            // The right name, but another service on that computer.
            (
                "CONNECT localhost:22 HTTP/1.1\r\n\r\n",
                "may not reach localhost:22",
            ),
            ("GET http://localhost/ HTTP/1.1\r\n\r\n", "only encrypted"),
            ("CONNECT nonsense HTTP/1.1\r\n\r\n", "only encrypted"),
        ] {
            let answer = ask(port, greeting).await;
            assert!(answer.starts_with("HTTP/1.1 403"), "{greeting}: {answer}");
            assert!(answer.contains(says), "{greeting}: {answer}");
        }
        drop(gateway);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
    }
}
