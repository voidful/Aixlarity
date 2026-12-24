//! `aixlarity ui`: the main screen, as a page served to this computer only.
//!
//! An editor shows files and a chat shows one conversation. Neither has room for
//! a hundred agents, so this is a screen of its own: all tickets on one timeline,
//! and one list of what needs the user. The page is plain HTML, CSS and ES
//! modules in `ui/`, compiled into the program: no build step, no downloads.
//! `aixlarity app` shows the same page in a window of its own, see `desktop.rs`.
//!
//! Whoever may talk to this server can start agents and approve their commands.
//! Being on this computer is not enough for that, because agents are, too:
//!
//! - It listens on the loopback address and refuses requests that came for
//!   another host name (DNS rebinding) or from another web page.
//! - The link in the terminal carries a code that works once and not for long.
//!   The page trades it for a key that is written nowhere, so a link that somebody
//!   finds later in a list of processes or a browser's history opens nothing.
//!
//! Both also hold for the web version, where GitHub passes the requests on, see
//! `codespace.rs`.

use std::borrow::Cow;
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{self, Write as _};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use aixlarity_core::goals::follow::Follower;
use aixlarity_core::goals::picture::Memory;
use aixlarity_core::goals::Goals;
use aixlarity_core::App;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

use crate::codespace::Codespace;
use crate::door::{self, random, Door, Entrance};
use crate::goal_service::GoalService;
use crate::http::{self, Request};
use crate::project_service::{self, ProjectService};

/// Fast enough to feel live, slow enough to be cheap with a hundred agents.
const LOOK: Duration = Duration::from_millis(300);
/// A line without content now and then shows that the other side still listens.
const QUIET: u32 = 30;
/// The same for a page that has no goal open.
const QUIET_LOBBY: Duration = Duration::from_secs(10);
/// Tried first, and not taken by anything well known. With the same address every
/// time the browser remembers how somebody likes this screen, and a page that is
/// still open from yesterday can say that it needs a new link.
const PORT: u16 = 4767;
/// How long a link waits for somebody to open it.
const CODE_LASTS: Duration = Duration::from_secs(600);
/// GitHub stops a codespace that looks unused, after five minutes at the earliest.
/// What a terminal prints counts as use, an open page does not:
/// https://docs.github.com/en/codespaces/setting-your-user-preferences/setting-your-timeout-period-for-github-codespaces
const SIGN_OF_LIFE: Duration = Duration::from_secs(240);

const JS: &str = "text/javascript; charset=utf-8";
const JSON: &str = "application/json";

macro_rules! assets {
    ($($path:literal, $kind:expr, $file:literal;)*) => {
        &[$(($path, $kind, $file, include_str!(concat!("../ui/", $file)))),*]
    };
}

const ASSETS: &[(&str, &str, &str, &str)] = assets![
    "/", "text/html; charset=utf-8", "index.html";
    "/style.css", "text/css; charset=utf-8", "style.css";
    "/icon.svg", "image/svg+xml", "icon.svg";
    "/api.js", JS, "api.js";
    "/app.js", JS, "app.js";
    "/choice.js", JS, "choice.js";
    "/desk.js", JS, "desk.js";
    "/diff.js", JS, "diff.js";
    "/dom.js", JS, "dom.js";
    "/form.js", JS, "form.js";
    "/header.js", JS, "header.js";
    "/help.js", JS, "help.js";
    "/i18n.js", JS, "i18n.js";
    "/layout.js", JS, "layout.js";
    "/list.js", JS, "list.js";
    "/needs.js", JS, "needs.js";
    "/news.js", JS, "news.js";
    "/notify.js", JS, "notify.js";
    "/projects.js", JS, "projects.js";
    "/prose.js", JS, "prose.js";
    "/remarks.js", JS, "remarks.js";
    "/result.js", JS, "result.js";
    "/score.js", JS, "score.js";
    "/start.js", JS, "start.js";
    "/ticket.js", JS, "ticket.js";
    "/words.js", JS, "words.js";
    "/zh.js", JS, "zh.js";
];

/// While developing, files are read fresh, so that a reload shows a change.
fn asset(path: &str) -> Option<(&'static str, Cow<'static, str>)> {
    let (_, kind, file, text) = ASSETS.iter().find(|(name, ..)| *name == path)?;
    if cfg!(debug_assertions) {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui").join(file);
        if let Ok(text) = std::fs::read_to_string(source) {
            return Some((kind, text.into()));
        }
    }
    Some((kind, (*text).into()))
}

/// One page for all projects. Every request says which one it is about.
pub struct Site {
    goals: GoalService,
    projects: ProjectService,
    address: SocketAddr,
    codespace: Option<Codespace>,
    key: String,
    /// Codes that were handed out and not used yet, and when.
    codes: Mutex<HashMap<String, Instant>>,
    /// Where things are in the picture of each goal, by its folder, so that they
    /// are still there after the page was loaded again.
    places: Mutex<HashMap<PathBuf, Arc<Mutex<Memory>>>>,
    /// When a page last asked for something, and one more reference for each that
    /// is listening now.
    heard: Arc<Mutex<Instant>>,
}

/// What a link may contain as it is.
fn encode(text: &str) -> String {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte);
    text.bytes()
        .map(|byte| match plain(byte) {
            true => (byte as char).to_string(),
            false => format!("%{byte:02X}"),
        })
        .collect()
}

/// Opens the screen once, at a project or at the list of them.
pub fn link(origin: &str, code: &str, project: Option<&Path>) -> String {
    let mut link = format!("{origin}/#enter={code}");
    if let Some(project) = project {
        link += &format!("&project={}", encode(&project.to_string_lossy()));
    }
    link
}

impl Site {
    /// `port`: this one or none.
    pub async fn open(
        port: Option<u16>,
        codespace: Option<Codespace>,
    ) -> io::Result<(Arc<Self>, TcpListener)> {
        let bind = |port| TcpListener::bind((Ipv4Addr::LOCALHOST, port));
        let listener = match port {
            Some(port) => bind(port).await?,
            None => match bind(PORT).await {
                Ok(listener) => listener,
                Err(_) => bind(0).await?,
            },
        };
        let goals = GoalService::new();
        let site = Arc::new(Self {
            projects: ProjectService::new(goals.clone()),
            goals,
            address: listener.local_addr()?,
            codespace,
            key: random(),
            codes: Mutex::default(),
            places: Mutex::default(),
            heard: Arc::new(Mutex::new(Instant::now())),
        });
        Ok((site, listener))
    }

    pub async fn listen(self: Arc<Self>, listener: TcpListener) {
        loop {
            if let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(self.clone().serve(stream));
            }
        }
    }

    /// Where the user's browser finds this program.
    fn origin(&self) -> String {
        match &self.codespace {
            Some(codespace) => format!("https://{}", codespace.host(self.address.port())),
            None => format!("http://{}", self.address),
        }
    }

    pub fn link(&self, project: Option<&Path>) -> String {
        let code = random();
        let link = link(&self.origin(), &code, project);
        self.codes.lock().unwrap().insert(code, Instant::now());
        link
    }

    /// Let in whoever starts this program again.
    pub async fn attend(self: Arc<Self>, door: Door) {
        loop {
            for code in door.answer(&self.origin(), self.is_busy()) {
                *self.heard.lock().unwrap() = Instant::now();
                self.codes.lock().unwrap().insert(code, Instant::now());
            }
            tokio::time::sleep(door::LOOK).await;
        }
    }

    /// Whether agents work in this process.
    pub fn is_busy(&self) -> bool {
        self.goals.is_busy()
    }

    /// For somebody who only sees the terminal.
    fn progress(&self) -> Vec<String> {
        self.goals.progress()
    }

    /// How long no page was open.
    pub fn alone_for(&self) -> Duration {
        match Arc::strong_count(&self.heard) {
            1 => self.heard.lock().unwrap().elapsed(),
            _ => Duration::ZERO,
        }
    }

    pub async fn close(&self) {
        self.goals.close().await;
    }

    fn take(&self, code: &str) -> bool {
        let made = self.codes.lock().unwrap().remove(code);
        made.is_some_and(|made| made.elapsed() < CODE_LASTS)
    }

    async fn serve(self: Arc<Self>, mut stream: TcpStream) {
        let request = tokio::time::timeout(Duration::from_secs(10), http::read(&mut stream));
        if let Ok(Ok(request)) = request.await {
            // Fails only if the page is gone.
            let _ = self.answer(&mut stream, &request).await;
        }
    }

    async fn answer(&self, stream: &mut TcpStream, request: &Request) -> io::Result<()> {
        if !self.is_for_us(request) {
            return http::respond(stream, 403, "text/plain", b"Not from here.").await;
        }
        let known = request
            .header("authorization")
            .and_then(|value| value.strip_prefix("Bearer "))
            .is_some_and(|key| key == self.key);
        if known {
            *self.heard.lock().unwrap() = Instant::now();
        }
        match (request.method.as_str(), request.path.as_str()) {
            ("POST", "/api/enter") => {
                let code = String::from_utf8_lossy(&request.body);
                if self.take(code.trim()) {
                    let answer = json!({"key": self.key}).to_string();
                    return http::respond(stream, 200, JSON, answer.as_bytes()).await;
                }
                http::respond(stream, 401, JSON, b"{}").await
            }
            (_, path) if path.starts_with("/api/") && !known => {
                http::respond(stream, 401, JSON, b"{}").await
            }
            ("POST", "/api/call") => {
                let call: Value = serde_json::from_slice(&request.body).unwrap_or_default();
                http::respond_when_ready(stream, JSON, self.call(&call)).await
            }
            // From a page that nobody looks at right now.
            ("POST", "/api/here") => http::respond(stream, 200, JSON, b"{}").await,
            ("POST", "/api/follow") => {
                let _here = Arc::clone(&self.heard);
                let what: Value = serde_json::from_slice(&request.body).unwrap_or_default();
                http::begin_stream(stream, "application/x-ndjson").await?;
                let result = match (what["project"].as_str(), what["goal"].as_str()) {
                    (Some(project), Some(goal)) => self.follow(stream, project, goal).await,
                    _ => self.lobby(stream).await,
                };
                *self.heard.lock().unwrap() = Instant::now();
                if let Err(error) = result {
                    let line = json!({"error": error.to_string()});
                    return stream.write_all(format!("{line}\n").as_bytes()).await;
                }
                Ok(())
            }
            ("GET", path) => match asset(path) {
                Some((kind, text)) => http::respond(stream, 200, kind, text.as_bytes()).await,
                None => http::respond(stream, 404, "text/plain", b"Not found.").await,
            },
            _ => http::respond(stream, 404, "text/plain", b"Not found.").await,
        }
    }

    fn is_for_us(&self, request: &Request) -> bool {
        let port = self.address.port();
        let mut hosts = vec![format!("127.0.0.1:{port}"), format!("localhost:{port}")];
        hosts.extend(self.codespace.iter().map(|codespace| codespace.host(port)));
        let Some(host) = request
            .header("host")
            .filter(|h| hosts.contains(&h.to_string()))
        else {
            return false;
        };
        let origins = match &self.codespace {
            Some(codespace) => codespace.origins(port).to_vec(),
            None => vec![format!("http://{host}")],
        };
        let same_origin = request
            .header("origin")
            .is_none_or(|origin| origins.contains(&origin.to_string()));
        let same_site = request
            .header("sec-fetch-site")
            .is_none_or(|site| matches!(site, "same-origin" | "none"));
        // Following a link to the empty page is harmless.
        same_origin && (same_site || !request.path.starts_with("/api/"))
    }

    async fn call(&self, call: &Value) -> String {
        let method = call["method"].as_str().unwrap_or("");
        let params = &call["params"];
        let answer = if method.starts_with("projects/") {
            self.projects.answer(method, params).await
        } else {
            let project = call["project"].as_str().map(PathBuf::from);
            self.goals.answer(project, method, params).await
        };
        let answer = match answer {
            Ok(result) => json!({"result": result}),
            Err(error) => json!({"error": error.to_string()}),
        };
        answer.to_string()
    }

    /// For a page that has no goal open: what is copied, and who signs in.
    async fn lobby(&self, stream: &mut TcpStream) -> io::Result<()> {
        let mut news = self.projects.news();
        let (mut from_page, mut to_page) = stream.split();
        loop {
            let line = json!({"hall": *news.borrow_and_update()});
            to_page.write_all(format!("{line}\n").as_bytes()).await?;
            let mut nothing = [0u8; 16];
            tokio::select! {
                _ = news.changed() => {}
                _ = tokio::time::sleep(QUIET_LOBBY) => {}
                read = from_page.read(&mut nothing) => {
                    if !matches!(read, Ok(1..)) {
                        return Ok(());
                    }
                }
            }
        }
    }

    /// One line per change until the page goes away.
    async fn follow(&self, stream: &mut TcpStream, project: &str, goal: &str) -> io::Result<()> {
        let goals = Goals::open(&App::new(project.into())).await?;
        let store = goals.find(Some(goal))?;
        let place = store.dir.clone();
        let places = Arc::clone(self.places.lock().unwrap().entry(place).or_default());
        let mut follower = Follower::open(store.clone(), places)?;
        let mut messages = self.goals.messages();
        let mut quiet = 0;
        let (mut from_page, mut to_page) = stream.split();
        loop {
            let news = if !store.dir.exists() {
                Some(json!({"gone": true}))
            } else {
                let running = self.goals.is_at_work(&store) || store.is_running();
                follower.look(running)?.map(|update| json!(update))
            };
            quiet += 1;
            if let Some(news) = &news {
                to_page.write_all(format!("{news}\n").as_bytes()).await?;
                if news["gone"] == true {
                    return Ok(());
                }
                quiet = 0;
            } else if quiet >= QUIET {
                to_page.write_all(b"\n").await?;
                quiet = 0;
            }
            let mut nothing = [0u8; 16];
            tokio::select! {
                _ = tokio::time::sleep(LOOK) => {}
                Ok((goal, message)) = messages.recv() => {
                    if goal == store.dir {
                        let line = json!({"message": message});
                        to_page.write_all(format!("{line}\n").as_bytes()).await?;
                    }
                }
                read = from_page.read(&mut nothing) => {
                    if !matches!(read, Ok(1..)) {
                        return Ok(());
                    }
                }
            }
        }
    }
}

pub async fn run(folder: &Path, port: Option<u16>, open: bool) -> anyhow::Result<()> {
    let project = project_service::around(folder).await;
    let door = match port {
        // Somebody who names a port wants a program there.
        Some(_) => None,
        None => match Entrance::find().await? {
            Entrance::First(door) => Some(door),
            Entrance::Second { code, origin, busy } => {
                let link = link(&origin, &code, project.as_deref());
                say(&format!(
                    "Aixlarity runs in another terminal already. This opens it:\n  {link}"
                ));
                if open && !busy {
                    open_in_browser(&link);
                }
                return Ok(());
            }
        },
    };
    let codespace = Codespace::here();
    let in_codespace = codespace.is_some();
    let (site, listener) = Site::open(port, codespace).await?;
    tokio::spawn(site.clone().listen(listener));
    if let Some(door) = door {
        tokio::spawn(site.clone().attend(door));
    }
    match &project {
        Some(project) => say(&format!("Aixlarity for {}", project.display())),
        None => say("Aixlarity"),
    }
    let show = |site: &Site| {
        let link = site.link(project.as_deref());
        say(&format!("  {link}"));
        // For a moment the list of processes shows what is opened. While agents
        // are at work, that is one reader too many.
        if open && !site.is_busy() {
            open_in_browser(&link);
        }
    };
    show(&site);
    say("  The link works once, for ten minutes. Enter gives you a new one, Ctrl-C ends all.");
    if in_codespace {
        say("  Keep this tab open while agents work, or GitHub stops the codespace after a while.");
    }

    let mut keys = BufReader::new(tokio::io::stdin()).lines();
    let mut has_keys = true;
    let mut warned = false;
    let mut sign_of_life = tokio::time::interval(SIGN_OF_LIFE);
    let terminated = crate::goal::terminated();
    tokio::pin!(terminated);
    loop {
        tokio::select! {
            _ = sign_of_life.tick(), if in_codespace => {
                site.progress().iter().for_each(|line| say(line));
            }
            line = keys.next_line(), if has_keys => {
                has_keys = matches!(line, Ok(Some(_)));
                if has_keys {
                    show(&site);
                }
            }
            _ = tokio::signal::ctrl_c() => {
                if warned || !site.is_busy() {
                    break;
                }
                warned = true;
                say("\nAgents are at work. Ctrl-C again stops them; they can go on later.");
            }
            _ = &mut terminated => break,
        }
    }
    site.close().await;
    // Returning would wait for the next line on stdin.
    std::process::exit(0)
}

/// Not `println!`, which ends the program when nobody reads the terminal any more,
/// and all agents with it.
fn say(text: &str) {
    let _ = writeln!(io::stdout(), "{text}");
}

/// Best effort: the link is in the terminal as well.
pub fn open_in_browser(link: &str) {
    let mut ways: Vec<(OsString, &[&str])> = Vec::new();
    if cfg!(target_os = "macos") {
        ways.push(("open".into(), &[]));
    } else if cfg!(windows) {
        ways.push(("rundll32".into(), &["url.dll,FileProtocolHandler"]));
    } else {
        ways.push(("xdg-open".into(), &[]));
        // In the terminal of a codespace, this one opens the browser of the user.
        ways.extend(std::env::var_os("BROWSER").map(|own| (own, &[] as &[&str])));
    }
    for (program, arguments) in ways {
        let started = std::process::Command::new(program)
            .args(arguments)
            .arg(link)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        if started.is_ok() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn site() -> Arc<Site> {
        site_in(None).await
    }

    async fn site_in(codespace: Option<Codespace>) -> Arc<Site> {
        let (site, listener) = Site::open(Some(0), codespace).await.unwrap();
        tokio::spawn(site.clone().listen(listener));
        site
    }

    /// What comes back when `parts` arrive one after the other.
    async fn send(site: &Site, parts: &[&str]) -> String {
        let mut stream = TcpStream::connect(site.address).await.unwrap();
        for part in parts {
            // Whoever is refused early cannot say everything.
            let _ = stream.write_all(part.as_bytes()).await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer).await;
        answer
    }

    /// The status and the body. `headers` begin with the host.
    async fn ask(site: &Site, first: &str, headers: &str, body: &str) -> (u16, String) {
        let length = body.len();
        let text =
            format!("{first} HTTP/1.1\r\n{headers}\r\nContent-Length: {length}\r\n\r\n{body}");
        let answer = send(site, &[&text]).await;
        let (head, body) = answer.split_once("\r\n\r\n").expect("an answer");
        (head[9..12].parse().unwrap(), body.to_string())
    }

    fn code(site: &Site) -> String {
        site.link(None).split_once("#enter=").unwrap().1.to_string()
    }

    #[tokio::test]
    async fn only_the_page_that_the_user_opened_gets_the_key() {
        let site = site().await;
        let host = format!("Host: {}", site.address);
        let enter = "POST /api/enter";
        let code_1 = code(&site);
        for (who, headers) in [
            ("a name that points here", "Host: evil.example".to_string()),
            (
                "another web page",
                format!("{host}\r\nOrigin: https://evil.example"),
            ),
            (
                "another server on this computer",
                format!("{host}\r\nOrigin: http://127.0.0.1:1"),
            ),
            (
                "a page behind another port",
                format!("{host}\r\nSec-Fetch-Site: same-site"),
            ),
        ] {
            assert_eq!(ask(&site, enter, &headers, &code_1).await.0, 403, "{who}");
        }
        assert_eq!(ask(&site, enter, &host, "a guess").await.0, 401);
        assert_eq!(ask(&site, enter, &host, "").await.0, 401);

        let own = format!(
            "{host}\r\nOrigin: http://{}\r\nSec-Fetch-Site: same-origin",
            site.address
        );
        let (status, answer) = ask(&site, enter, &own, &code_1).await;
        assert_eq!(status, 200);
        assert_eq!(
            ask(&site, enter, &own, &code_1).await.0,
            401,
            "it works once"
        );
        let old = Instant::now() - CODE_LASTS;
        site.codes.lock().unwrap().insert("old".into(), old);
        assert_eq!(ask(&site, enter, &own, "old").await.0, 401);

        let answer: Value = serde_json::from_str(&answer).unwrap();
        let key = answer["key"].as_str().unwrap();
        let call = r#"{"method": "goals/nothing"}"#;
        for (headers, expected) in [
            (host.clone(), 401),
            (format!("{host}\r\nAuthorization: Bearer {code_1}"), 401),
            (format!("{host}\r\nAuthorization: Bearer {key}"), 200),
            (
                format!("Host: evil.example\r\nAuthorization: Bearer {key}"),
                403,
            ),
        ] {
            assert_eq!(
                ask(&site, "POST /api/call", &headers, call).await.0,
                expected
            );
        }
        assert_eq!(ask(&site, "POST /api/follow", &host, "{}").await.0, 401);
    }

    /// What arrives there is written down in `codespace.rs`.
    #[tokio::test]
    async fn a_codespace_has_a_name_of_its_own() {
        let codespace = Codespace::named("fluffy-Tribble-x7", "app.github.dev");
        let site = site_in(codespace).await;
        let port = site.address.port();
        let public = format!("fluffy-tribble-x7-{port}.app.github.dev");
        let link = site.link(Some(Path::new("/workspaces/recipes")));
        let start = format!("https://{public}/#enter=");
        assert!(link.starts_with(&start), "{link}");
        assert!(link.ends_with("&project=/workspaces/recipes"), "{link}");

        let enter = "POST /api/enter";
        let local = format!("localhost:{port}");
        for (host, origin) in [
            (&local, format!("http://{local}")),
            (&local, format!("https://{local}")),
            (&local, format!("https://{public}")),
            (&public, format!("https://{public}")),
        ] {
            let headers = format!("Host: {host}\r\nOrigin: {origin}\r\nX-Forwarded-Host: {public}");
            let answer = ask(&site, enter, &headers, &code(&site)).await;
            assert_eq!(answer.0, 200, "{headers}");
        }
        let other = format!("somebody-else-{port}.app.github.dev");
        for (host, origin) in [
            (&local, format!("https://{other}")),
            (&other, format!("https://{other}")),
            (&public, "https://evil.example".to_string()),
            (&public, format!("http://{public}")),
        ] {
            let headers = format!("Host: {host}\r\nOrigin: {origin}");
            let answer = ask(&site, enter, &headers, &code(&site)).await;
            assert_eq!(answer.0, 403, "{headers}");
        }
        for (name, domain) in [
            ("", "app.github.dev"),
            ("a.b", "c"),
            ("a", "b/#"),
            ("a", ""),
        ] {
            assert_eq!(Codespace::named(name, domain), None);
        }
    }

    #[test]
    fn a_link_can_name_any_folder() {
        assert_eq!(
            encode("/Users/ann/my recipes&more+#1"),
            "/Users/ann/my%20recipes%26more%2B%231"
        );
        assert_eq!(encode("C:\\食譜"), "C%3A%5C%E9%A3%9F%E8%AD%9C");
    }

    #[tokio::test]
    async fn knows_whether_a_page_is_open() {
        let site = site().await;
        *site.heard.lock().unwrap() = Instant::now() - Duration::from_secs(300);
        assert!(site.alone_for() > Duration::from_secs(299));
        let mut stream = TcpStream::connect(site.address).await.unwrap();
        let request = format!(
            "POST /api/follow HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\n\r\n",
            site.address, site.key
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut answer = String::new();
        while !answer.contains("\"hall\"") {
            let mut part = [0; 1000];
            let length = stream.read(&mut part).await.unwrap();
            answer += std::str::from_utf8(&part[..length]).unwrap();
        }
        assert_eq!(site.alone_for(), Duration::ZERO);
        drop(stream);
        while site.alone_for() == Duration::ZERO {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(
            site.alone_for() < Duration::from_secs(60),
            "it was here a moment ago"
        );
    }

    #[tokio::test]
    async fn the_page_is_here_and_loads_nothing_from_elsewhere() {
        let site = site().await;
        let host = format!("Host: {}", site.address);
        for (path, ..) in ASSETS {
            let (status, text) = ask(&site, &format!("GET {path}"), &host, "").await;
            assert_eq!(status, 200, "{path}");
            for outside in ["https://", "//cdn", "@import"] {
                assert!(!text.contains(outside), "{path} mentions {outside}");
            }
        }
        for missing in ["/nothing", "/../src/ui.rs", "/demo-goal.json"] {
            assert_eq!(
                ask(&site, &format!("GET {missing}"), &host, "").await.0,
                404
            );
        }
        // A request may come in pieces, cut anywhere.
        let rest = format!("st: {}\r\n", site.address);
        let answer = send(&site, &["GET / HTTP/1.1\r\nHo", &rest, "\r\n"]).await;
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
        assert!(answer.contains("default-src 'none'"));
        assert!(answer.contains("frame-ancestors 'none'"));
    }

    /// Every module that the page imports has to be compiled in.
    #[test]
    fn no_module_is_forgotten() {
        for (path, _, _, text) in ASSETS {
            for line in text.lines().filter(|line| line.starts_with("import ")) {
                let name = line
                    .rsplit_once("'./")
                    .and_then(|(_, end)| end.split_once('\''));
                let name = format!("/{}", name.expect("a relative import").0);
                assert!(
                    ASSETS.iter().any(|(known, ..)| *known == name),
                    "{path} needs {name}"
                );
            }
        }
    }

    #[tokio::test]
    async fn what_is_not_a_request_of_ours_gets_no_answer() {
        let site = site().await;
        let host = format!("Host: {}", site.address);
        let long = format!("GET / HTTP/1.1\r\nX: {}", "x".repeat(40_000));
        let chunked =
            format!("POST /api/enter HTTP/1.1\r\n{host}\r\nTransfer-Encoding: chunked\r\n\r\n");
        let huge =
            format!("POST /api/enter HTTP/1.1\r\n{host}\r\nContent-Length: 99999999\r\n\r\n");
        for text in [long, chunked, huge] {
            assert_eq!(send(&site, &[&text]).await, "", "{}", &text[..40]);
        }
    }
}
