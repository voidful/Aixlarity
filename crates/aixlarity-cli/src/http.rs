//! Just enough HTTP/1.1 for one page on this computer.
//!
//! One request per connection, small bodies, no uploads, no compression. A web
//! framework would bring dozens of dependencies for what fits on a screen, and
//! this part has to be easy to check: see `ui.rs` for who may ask what.

use std::future::Future;
use std::io;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const LONGEST_HEAD: usize = 32 * 1024;
/// A goal file with thousands of tickets fits.
const LONGEST_BODY: usize = 16 * 1024 * 1024;
const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub struct Request {
    pub method: String,
    /// Without what may stand behind a question mark.
    pub path: String,
    headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        let same = |(other, _): &&(String, String)| other.eq_ignore_ascii_case(name);
        self.headers
            .iter()
            .find(same)
            .map(|(_, value)| value.as_str())
    }
}

pub async fn read(stream: &mut TcpStream) -> io::Result<Request> {
    let mut bytes = Vec::new();
    let end = loop {
        if let Some(at) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
            break at;
        }
        if bytes.len() > LONGEST_HEAD || stream.read_buf(&mut bytes).await? == 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
    };
    let mut body = bytes.split_off(end + 4);
    let head = String::from_utf8_lossy(&bytes);
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let method = first.next().unwrap_or("").to_string();
    let target = first.next().unwrap_or("");
    let path = target.split_once('?').map_or(target, |(path, _)| path);
    let mut request = Request {
        method,
        path: path.to_string(),
        headers: lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.to_string(), value.trim().to_string()))
            .collect(),
        body: Vec::new(),
    };
    let length: usize = request
        .header("content-length")
        .and_then(|text| text.parse().ok())
        .unwrap_or(0);
    if length > LONGEST_BODY || request.header("transfer-encoding").is_some() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    while body.len() < length {
        if stream.read_buf(&mut body).await? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
    }
    body.truncate(length);
    request.body = body;
    Ok(request)
}

pub async fn respond(
    stream: &mut TcpStream,
    status: u16,
    kind: &str,
    body: &[u8],
) -> io::Result<()> {
    let length = format!("Content-Length: {}\r\n", body.len());
    stream
        .write_all(head(status, kind, &length).as_bytes())
        .await?;
    stream.write_all(body).await?;
    stream.shutdown().await
}

/// An answer that may take minutes, such as a copy from GitHub. Some browsers give up
/// on a server that says nothing for a minute. JSON may begin with white space, so a
/// slow answer does.
pub async fn respond_when_ready(
    stream: &mut TcpStream,
    kind: &str,
    answer: impl Future<Output = String>,
) -> io::Result<()> {
    tokio::pin!(answer);
    let mut begun = false;
    loop {
        tokio::select! {
            answer = &mut answer => {
                if !begun {
                    return respond(stream, 200, kind, answer.as_bytes()).await;
                }
                stream.write_all(answer.as_bytes()).await?;
                return stream.shutdown().await;
            }
            // An error means that the page is gone. What it wanted happens anyway.
            _ = tokio::time::sleep(PATIENCE) => {
                let _ = match begun {
                    true => stream.write_all(b" ").await,
                    false => begin_stream(stream, kind).await,
                };
                begun = true;
            }
        }
    }
}

/// Begin an answer that goes on until the connection closes.
pub async fn begin_stream(stream: &mut TcpStream, kind: &str) -> io::Result<()> {
    stream.write_all(head(200, kind, "").as_bytes()).await
}

/// The same strict rules for every answer: the page may load nothing but our own
/// files, no other page may embed it, and nothing is kept on disk.
fn head(status: u16, kind: &str, more: &str) -> String {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        _ => "Not Found",
    };
    format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: {kind}\r\n\
         {more}\
         Connection: close\r\n\
         Cache-Control: no-store\r\n\
         Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; \
         connect-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'none'; \
         frame-ancestors 'none'\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\n\
         Referrer-Policy: no-referrer\r\n\
         X-Content-Type-Options: nosniff\r\n\r\n"
    )
}
