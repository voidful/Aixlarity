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
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use aixlarity_core::goals::follow::Follower;
use aixlarity_core::goals::journal::now_ms;
use aixlarity_core::goals::picture::Memory;
use aixlarity_core::goals::store::Store;
use aixlarity_core::goals::Goals;
use aixlarity_core::local_format;
use aixlarity_core::locale::text as tr;
use aixlarity_core::notify::Address;
use aixlarity_core::App;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

use crate::codespace::Codespace;
use crate::door::{self, random, Door, Entrance};
use crate::goal_service::GoalService;
use crate::http::{self, Request};
use crate::project_service::{self, ProjectService};
use crate::share::{Guest, Outside, Patience, Reason, Settings, Visitor};

/// Fast enough to feel live, slow enough to be cheap with a hundred agents.
const LOOK: Duration = Duration::from_millis(300);
/// A line without content now and then shows that the other side still listens.
const QUIET: u32 = 30;
/// The same for a page that has no goal open.
const QUIET_LOBBY: Duration = Duration::from_secs(10);
/// How often to see whether the user has to be called.
const NEWS: Duration = Duration::from_secs(5);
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
    "/usage.js", JS, "usage.js";
    "/usage-codes.js", JS, "usage-codes.js";
    "/usage-settings.js", JS, "usage-settings.js";
    "/app.js", JS, "app.js";
    "/appearance.js", JS, "appearance.js";
    "/choice.js", JS, "choice.js";
    "/desk.js", JS, "desk.js";
    "/diff.js", JS, "diff.js";
    "/dispatch.js", JS, "dispatch.js";
    "/ticket-search.js", JS, "ticket-search.js";
    "/requests.js", JS, "requests.js";
    "/waits.js", JS, "waits.js";
    "/wait-graph.js", JS, "wait-graph.js";
    "/dom.js", JS, "dom.js";
    "/editor.js", JS, "editor.js";
    "/form.js", JS, "form.js";
    "/revision.js", JS, "revision.js";
    "/header.js", JS, "header.js";
    "/help.js", JS, "help.js";
    "/i18n.js", JS, "i18n.js";
    "/layout.js", JS, "layout.js";
    "/list.js", JS, "list.js";
    "/needs.js", JS, "needs.js";
    "/coordination.js", JS, "coordination.js";
    "/deliveries.js", JS, "deliveries.js";
    "/recap.js", JS, "recap.js";
    "/explain.js", JS, "explain.js";
    "/news.js", JS, "news.js";
    "/notify.js", JS, "notify.js";
    "/offer.js", JS, "offer.js";
    "/planning.js", JS, "planning.js";
    "/brief.js", JS, "brief.js";
    "/inspector.js", JS, "inspector.js";
    "/workspace.css", "text/css; charset=utf-8", "workspace.css";
    "/overview.js", JS, "overview.js";
    "/pictures.js", JS, "pictures.js";
    "/projects.js", JS, "projects.js";
    "/prose.js", JS, "prose.js";
    "/qr.js", JS, "qr.js";
    "/remarks.js", JS, "remarks.js";
    "/result.js", JS, "result.js";
    "/score.js", JS, "score.js";
    "/share.js", JS, "share.js";
    "/start.js", JS, "start.js";
    "/allocation.js", JS, "allocation.js";
    "/quota-preview.js", JS, "quota-preview.js";
    "/team.js", JS, "team.js";
    "/ticket.js", JS, "ticket.js";
    "/integrity.js", JS, "integrity.js";
    "/oversight.js", JS, "oversight.js";
    "/observations.js", JS, "observations.js";
    "/words.js", JS, "words.js";
    "/zh.js", JS, "zh.js";
    "/zh-program.js", JS, "zh-program.js";
    "/zh-json.js", JS, "zh-json.js";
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
    scrutiny: crate::oversight::panel::Panel,
    /// Only an app process offers local windows an analytics choice.
    usage: Option<crate::usage::Usage>,
    address: SocketAddr,
    codespace: Option<Codespace>,
    key: String,
    /// Codes that were handed out and not used yet, and when.
    codes: Mutex<HashMap<String, Instant>>,
    /// Those who may look at one goal, by the code in their link and by their key.
    guests: Mutex<Vec<(String, String, Guest)>>,
    settings: Mutex<Settings>,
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

/// The start of a link that opens the screen once.
///
/// What stands behind `#` stays in the browser, so nobody on the way can write it down.
/// GitHub is the exception: the first visit to a codespace makes a detour for a sign-in,
/// which loses that part and keeps what stands behind `?`. It sees all that the page
/// says anyway, and the code is of no use after its first.
fn entrance(origin: &str, code: &str) -> String {
    let mark = match origin.ends_with(".github.dev") {
        true => '?',
        false => '#',
    };
    format!("{origin}/{mark}enter={code}")
}

/// Opens the screen once, at a project or at the list of them.
pub fn link(origin: &str, code: &str, project: Option<&Path>) -> String {
    let mut link = entrance(origin, code);
    if let Some(project) = project {
        link += &format!("&project={}", encode(&project.to_string_lossy()));
    }
    link
}

/// The part of an address that names what is open.
fn page_of(project: Option<&str>, goal: Option<&str>) -> String {
    let part = |(name, value): (&str, Option<&str>)| Some(format!("&{name}={}", encode(value?)));
    [("project", project), ("goal", goal)]
        .into_iter()
        .filter_map(part)
        .collect()
}

impl Site {
    /// `port`: this one or none.
    pub async fn open(
        port: Option<u16>,
        codespace: Option<Codespace>,
        usage: Option<crate::usage::Usage>,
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
            scrutiny: Default::default(),
            usage,
            goals,
            address: listener.local_addr()?,
            codespace,
            key: random(),
            codes: Mutex::default(),
            guests: Mutex::default(),
            settings: Mutex::default(),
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

    /// Let in whoever starts this program again. Returns when one of them wants it to
    /// end.
    pub async fn attend(self: Arc<Self>, door: Door) -> Door {
        loop {
            if door.should_end() {
                return door;
            }
            for code in door.answer(&self.origin(), self.is_busy()) {
                // It may have been started with another address.
                self.remember(Settings::read());
                *self.heard.lock().unwrap() = Instant::now();
                self.codes.lock().unwrap().insert(code, Instant::now());
            }
            tokio::time::sleep(door::LOOK).await;
        }
    }

    /// The native process can attach a phone to the same scheduler.
    /// There is deliberately no HTTP method for this operation.
    pub(crate) fn scheduler(&self) -> GoalService {
        self.goals.clone()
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

    /// Go by what the user has set up before.
    pub fn remember(&self, settings: Settings) {
        *self.settings.lock().unwrap() = settings;
    }

    /// Where the user's other devices find this program.
    fn outside(&self) -> Option<String> {
        let settings = self.settings.lock().unwrap();
        let own = settings.outside().map(|outside| outside.origin());
        own.or_else(|| self.codespace.as_ref().map(|_| self.origin()))
    }

    fn visitor(&self, request: &Request) -> Option<Visitor> {
        let key = request.header("authorization")?.strip_prefix("Bearer ")?;
        if key == self.key {
            return Some(Visitor::Owner);
        }
        let guests = self.guests.lock().unwrap();
        let guest = guests.iter().find(|(_, theirs, _)| theirs == key);
        guest.map(|(_, _, guest)| Visitor::Guest(guest.clone()))
    }

    /// What the settings of the page for sharing are about.
    async fn share(&self, method: &str, call: &Value) -> io::Result<Value> {
        let params = &call["params"];
        let mut made = None;
        let change = |change: &dyn Fn(&mut Settings)| {
            let mut settings = self.settings.lock().unwrap();
            change(&mut settings);
            settings.save()
        };
        match method {
            "share/state" => {}
            "share/address" => {
                let address = params["address"].as_str().filter(|text| !text.is_empty());
                let address = address.map(Outside::parse).transpose();
                let address = address.map_err(io::Error::other)?.map(|it| it.origin());
                change(&|settings| settings.address = address.clone())?;
            }
            "share/messages" => {
                let address = params["address"].as_str().filter(|text| !text.is_empty());
                let address = address.map(Address::parse).transpose();
                let address = address.map_err(io::Error::other)?;
                let language = params["language"].as_str().map(str::to_string);
                change(&|settings| {
                    settings.messages = address.as_ref().map(|it| it.as_str().to_string());
                    settings.language = language.clone();
                })?;
                if address.is_some() {
                    self.send(Reason::Try, None).await?;
                }
            }
            "share/link" => {
                let origin = self.outside().ok_or_else(|| {
                    io::Error::other("Say first under which address other devices get here")
                })?;
                let text = |value: &Value| value.as_str().map(str::to_string);
                let (project, goal) = (text(&call["project"]), text(&params["goal"]));
                let code = random();
                let place = page_of(project.as_deref(), goal.as_deref());
                made = Some(match (params["guest"] == true, project, goal) {
                    (true, Some(project), Some(goal)) => {
                        let guest = Guest { project, goal };
                        let mut guests = self.guests.lock().unwrap();
                        guests.push((code.clone(), random(), guest));
                        entrance(&origin, &code) + &place
                    }
                    (true, ..) => return Err(io::Error::other("A guest needs a goal to look at")),
                    _ => {
                        let mut codes = self.codes.lock().unwrap();
                        codes.insert(code.clone(), Instant::now());
                        // The user's own device keeps its key when the tab is closed, so
                        // that a message can open the page again.
                        entrance(&origin, &code) + "&keep=yes" + &place
                    }
                });
            }
            "share/end" => self.guests.lock().unwrap().clear(),
            _ => return Err(io::Error::other("method not found")),
        }
        let settings = self.settings.lock().unwrap().clone();
        let mac_app = if cfg!(target_os = "macos") {
            std::env::current_exe().ok().and_then(|path| {
                mac_installation(&path, std::env::var_os("HOME").as_deref().map(Path::new))
            })
        } else {
            None
        };
        Ok(json!({
            "link": made,
            "address": self.outside(),
            "is_codespace": self.codespace.is_some(),
            "mac_app": mac_app,
            "messages": settings.messages().map(|address| address.host().to_string()),
            "guests": self.guests.lock().unwrap().len(),
        }))
    }

    async fn send(&self, reason: Reason, page: Option<&str>) -> io::Result<()> {
        let settings = self.settings.lock().unwrap().clone();
        match settings.messages() {
            Some(address) => address.send(settings.say(reason), page).await,
            None => Ok(()),
        }
    }

    /// Call the user when something has waited for a while.
    pub async fn call_the_user(self: Arc<Self>) {
        let mut patience = Patience::default();
        let mut goals: HashMap<PathBuf, PathBuf> = HashMap::new();
        loop {
            tokio::time::sleep(NEWS).await;
            let begun = self.goals.begun();
            if self.settings.lock().unwrap().messages.is_none() {
                patience = Patience::default();
                continue;
            }
            goals.retain(|goal, _| patience.waits_for(goal));
            let at_work = self.goals.at_work().into_iter();
            goals.extend(at_work.map(|(store, project)| (store.dir, project)));
            goals.extend(begun);
            for (dir, project) in &goals {
                let store = Store { dir: dir.clone() };
                let at_work = self.goals.is_at_work(&store);
                // A goal that was deleted has nothing to say.
                let why = self
                    .goals
                    .look(&store)
                    .ok()
                    .and_then(|view| Reason::to_look_at(&view));
                if let Some(reason) = patience.hear(&store.dir, why, at_work, Instant::now()) {
                    let place = page_of(project.to_str(), Some(&store.id()));
                    let page = self.outside().map(|it| format!("{it}/#{}", &place[1..]));
                    if let Err(error) = self.send(reason, page.as_deref()).await {
                        say(&format!("No message was sent: {error}"));
                    }
                }
            }
        }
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
        let visitor = self.visitor(request);
        if visitor.is_some() {
            *self.heard.lock().unwrap() = Instant::now();
        }
        match (request.method.as_str(), request.path.as_str()) {
            ("POST", "/api/enter") => {
                let code = String::from_utf8_lossy(&request.body);
                if self.take(code.trim()) {
                    let answer = json!({
                        "key": self.key,
                        "build": crate::feedback::build(),
                        "usage": self.local_usage(request).is_some(),
                    })
                    .to_string();
                    return http::respond(stream, 200, JSON, answer.as_bytes()).await;
                }
                let guests = self.guests.lock().unwrap().clone();
                if let Some((_, key, _)) = guests.iter().find(|(theirs, ..)| theirs == code.trim())
                {
                    let answer = json!({"key": key, "guest": true}).to_string();
                    return http::respond(stream, 200, JSON, answer.as_bytes()).await;
                }
                http::respond(stream, 401, JSON, b"{}").await
            }
            (_, path) if path.starts_with("/api/") && visitor.is_none() => {
                http::respond(stream, 401, JSON, b"{}").await
            }
            ("POST", "/api/usage") => {
                let (Some(Visitor::Owner), Some(usage)) = (visitor, self.local_usage(request))
                else {
                    return http::respond(stream, 403, JSON, b"{}").await;
                };
                let answer = usage.handle(&request.body).await.to_string();
                http::respond(stream, 200, JSON, answer.as_bytes()).await
            }
            ("POST", "/api/call") => {
                let call: Value = serde_json::from_slice(&request.body).unwrap_or_default();
                if !visitor.is_some_and(|visitor| visitor.may(&call)) {
                    let error = "You can look at this goal, but not change it";
                    let answer = json!({"error": error}).to_string();
                    return http::respond(stream, 200, JSON, answer.as_bytes()).await;
                }
                http::respond_when_ready(stream, JSON, self.call(&call)).await
            }
            // From a page that nobody looks at right now.
            ("POST", "/api/here") => http::respond(stream, 200, JSON, b"{}").await,
            ("POST", "/api/follow") => {
                let _here = Arc::clone(&self.heard);
                let what: Value = serde_json::from_slice(&request.body).unwrap_or_default();
                let may = |it: Visitor| it.may_follow(&what["project"], &what["goal"]);
                if !visitor.is_some_and(may) {
                    return http::respond(stream, 401, JSON, b"{}").await;
                }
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

    // The shared page also serves tunnels, guests and Codespaces. None of
    // those can opt a window into analytics, even with a valid entrance code.
    fn local_usage(&self, request: &Request) -> Option<&crate::usage::Usage> {
        if self.codespace.is_some()
            || request.header("host")? != self.address.to_string()
            || request.header("origin")? != self.origin()
            || matches!(request.header("dnt"), Some("1" | "yes"))
            || request.header("sec-gpc") == Some("1")
        {
            return None;
        }
        self.usage.as_ref()
    }

    fn is_for_us(&self, request: &Request) -> bool {
        let port = self.address.port();
        let mut hosts = vec![format!("127.0.0.1:{port}"), format!("localhost:{port}")];
        // A tunnel may begin at another port, because this one is taken over there. Such
        // a name still means the computer that the user sits at, never a stranger's page,
        // and whatever else is served there names its own port as the origin.
        let named = request.header("host").filter(|host| is_local(host));
        if self.codespace.is_none() {
            hosts.extend(named.map(str::to_string));
        }
        hosts.extend(self.codespace.iter().map(|codespace| codespace.host(port)));
        // Some proxies pass on the name that was asked for, others name us.
        let outside = self.settings.lock().unwrap().outside();
        hosts.extend(outside.iter().map(|outside| outside.host().to_string()));
        let Some(host) = request
            .header("host")
            .filter(|h| hosts.contains(&h.to_string()))
        else {
            return false;
        };
        let mut origins = match &self.codespace {
            Some(codespace) => codespace.origins(port).to_vec(),
            None => vec![format!("http://{host}")],
        };
        origins.extend(outside.map(|outside| outside.origin()));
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
        let answer = if method.starts_with("share/") {
            self.share(method, call).await
        } else if method.starts_with("oversight/") {
            let project = call["project"].as_str().map(PathBuf::from);
            self.scrutiny.answer(project, method, params).await
        } else if method.starts_with("projects/") {
            self.projects.answer(method, params).await
        } else {
            let project = call["project"].as_str().map(PathBuf::from);
            self.goals.answer(project, method, params).await
        };
        let answer = match answer {
            // One host timestamp per requested snapshot. Keep transport time
            // out of the strict result schema, including every goal summary.
            Ok(result) if call["clock"] == true => json!({"result": result, "at": now_ms()}),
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

/// What `aixlarity ui` was started with.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub port: Option<u16>,
    pub open: bool,
    /// The one that `--background` leaves behind.
    pub detached: bool,
}

/// End the one that runs, wherever it was started.
pub async fn stop() -> anyhow::Result<()> {
    match door::end().await? {
        true => say(tr(
            "Aixlarity 已結束。繼續執行目標時，代理會接續原本的工作。",
            "Aixlarity has ended. Agents that were at work go on when you resume their goal.",
        )),
        false => say(tr(
            "Aixlarity 目前沒有在終端機或背景執行。",
            "Aixlarity does not run, neither in a terminal nor in the background.",
        )),
    }
    Ok(())
}

/// Go on when the terminal closes. The new program has no terminal to say its link in,
/// so this one asks for it at the door, like any second start.
pub async fn run_in_background(folder: &Path, open: bool) -> anyhow::Result<()> {
    let log = App::new(PathBuf::new()).config_home().join("ui.log");
    if let Entrance::First(door) = Entrance::find().await? {
        drop(door);
        std::fs::create_dir_all(log.parent().unwrap_or(folder))?;
        let output = std::fs::File::create(&log)?;
        let mut command = std::process::Command::new(std::env::current_exe()?);
        command
            .args(["ui", "--no-open", "--detached"])
            .current_dir(folder)
            .stdin(Stdio::null())
            .stdout(output.try_clone()?)
            .stderr(output);
        crate::desktop::in_own_session(&mut command);
        let mut child = command.spawn()?;
        // Until it has taken the door, a knock would make us the first one again.
        let mut waited = 0;
        while !door::is_taken()? {
            if waited > 50 || child.try_wait()?.is_some() {
                let said = std::fs::read_to_string(&log).unwrap_or_default();
                anyhow::bail!(local_format!(
                    "無法啟動 Aixlarity。{}",
                    "Aixlarity did not start. {}",
                    said.trim()
                ));
            }
            waited += 1;
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
    let Entrance::Second { code, origin, busy } = Entrance::find().await? else {
        anyhow::bail!(local_format!(
            "Aixlarity 啟動後隨即結束，請查看紀錄檔 {}",
            "Aixlarity ended right after it had started. See {}",
            log.display()
        ));
    };
    let project = project_service::around(folder).await;
    let link = link(&origin, &code, project.as_deref());
    say(&local_format!(
        "Aixlarity 已在背景執行。開啟以下連結即可查看。\n  {link}",
        "Aixlarity runs in the background:\n  {link}"
    ));
    say_how_to_get_here(&origin, &link);
    say(tr("  現在可以關閉終端機。用 aixlarity ui 取得新連結，用 aixlarity ui --stop 結束服務。", "  You can close this terminal. To get a new link: aixlarity ui. To end it: aixlarity ui --stop"));
    if open && !busy {
        open_in_browser(&link);
    }
    Ok(())
}

/// `127.0.0.1` or `localhost`, with a port.
fn is_local(host: &str) -> bool {
    host.split_once(':').is_some_and(|(name, port)| {
        matches!(name, "127.0.0.1" | "localhost") && port.parse::<u16>().is_ok()
    })
}

/// Over SSH, the address in the link means the wrong computer. A tunnel makes it the
/// right one, and nothing has to be open to the network.
fn say_how_to_get_here(origin: &str, link: &str) {
    if let Some(outside) = Settings::read().outside() {
        let link = link.replacen(origin, &outside.origin(), 1);
        say(&local_format!(
            "  若要從其他裝置開啟，請使用 {link}&keep=yes",
            "  Or instead, on another device: {link}&keep=yes"
        ));
        return;
    }
    let Some(port) = origin.strip_prefix("http://127.0.0.1:") else {
        return;
    };
    let connection = std::env::var("SSH_CONNECTION").unwrap_or_default();
    let user = std::env::var("USER").unwrap_or_default();
    if let Some(tunnel) = tunnel(&connection, &user, port) {
        say(&local_format!("  你目前透過 SSH 連線。請先在自己的電腦上執行以下指令，並保持連線。\n    {tunnel}", "  You are here over SSH. First run this on your own computer and leave it open:\n    {tunnel}"
        ));
    }
}

/// `connection` is what `sshd` says: the address and port of the user, then ours.
fn tunnel(connection: &str, user: &str, port: &str) -> Option<String> {
    let parts: Vec<&str> = connection.split(' ').collect();
    let [_, _, here, ssh_port] = parts[..] else {
        return None;
    };
    let ssh_port = match ssh_port {
        "22" => String::new(),
        other => format!("-p {other} "),
    };
    let at = if user.is_empty() { "" } else { "@" };
    Some(format!(
        "ssh -N -L {port}:127.0.0.1:{port} {ssh_port}{user}{at}{here}"
    ))
}

pub async fn run(folder: &Path, options: Options) -> anyhow::Result<()> {
    let Options {
        port,
        open,
        detached,
    } = options;
    // There is no browser at the other end of an SSH connection.
    let open = open && std::env::var_os("SSH_CONNECTION").is_none();
    let project = project_service::around(folder).await;
    let door = match port {
        // Somebody who names a port wants a program there.
        Some(_) => None,
        None => match Entrance::find().await? {
            Entrance::First(door) => Some(door),
            Entrance::Second { code, origin, busy } => {
                let link = link(&origin, &code, project.as_deref());
                say(&local_format!(
                    "Aixlarity 已在執行。請開啟以下連結。\n  {link}",
                    "Aixlarity runs already. This opens it:\n  {link}"
                ));
                say_how_to_get_here(&origin, &link);
                if open && !busy {
                    open_in_browser(&link);
                }
                return Ok(());
            }
        },
    };
    let codespace = Codespace::here();
    let in_codespace = codespace.is_some();
    let (site, listener) = Site::open(port, codespace, None).await?;
    site.remember(Settings::read());
    tokio::spawn(site.clone().call_the_user());
    tokio::spawn(site.clone().listen(listener));
    // Kept until this program ends, so that nobody becomes the first one too early.
    let (told, mut end) = tokio::sync::oneshot::channel();
    let mut has_door = door.is_some();
    if let Some(door) = door {
        let site = site.clone();
        tokio::spawn(async move { told.send(site.attend(door).await) });
    }
    match &project {
        Some(project) => say(&local_format!(
            "Aixlarity 專案：{}",
            "Aixlarity for {}",
            project.display()
        )),
        None => say("Aixlarity"),
    }
    let show = |site: &Site| {
        let link = site.link(project.as_deref());
        say(&format!("  {link}"));
        say_how_to_get_here(&site.origin(), &link);
        // For a moment the list of processes shows what is opened. While agents
        // are at work, that is one reader too many.
        if open && !site.is_busy() {
            open_in_browser(&link);
        }
    };
    if !detached {
        show(&site);
        say(tr(
            "  連結限用一次，10 分鐘內有效。按 Enter 取得新連結，按 Ctrl-C 結束服務。",
            "  The link works once, for ten minutes. Enter gives you a new one, Ctrl-C ends all.",
        ));
    }
    let mut kept = None;
    if in_codespace {
        say(tr(
            "  代理執行期間請保持這個分頁開啟，否則 GitHub 可能會停止這個 Codespace。",
            "  Keep this tab open while agents work, or GitHub stops the codespace after a while.",
        ));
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
                say(tr("\n仍有代理在執行工作。再按一次 Ctrl-C 即可停止，之後可接續進度。", "\nAgents are at work. Ctrl-C again stops them; they can go on later."));
            }
            _ = &mut terminated => break,
            door = &mut end, if has_door => {
                has_door = false;
                if let Ok(door) = door {
                    kept = Some(door);
                    break;
                }
            }
        }
    }
    site.close().await;
    drop(kept);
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
    } else {
        // Linux inside of Windows: the user's browser is outside. This way asks no shell
        // there, which would read parts of a link as commands.
        if std::env::var_os("WSL_DISTRO_NAME").is_some() {
            ways.push(("rundll32.exe".into(), &["url.dll,FileProtocolHandler"]));
        }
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

// A Mac installation can lack a PATH entry. Only report known bundle
// locations to the pairing UI. Arbitrary paths must never become shell text.
fn mac_installation(exe: &Path, home: Option<&Path>) -> Option<&'static str> {
    let helper = "Applications/Aixlarity.app/Contents/Helpers/aixlarity";
    if exe == Path::new("/").join(helper) {
        Some("system")
    } else if home.is_some_and(|home| home.is_absolute() && exe == home.join(helper)) {
        Some("home")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_recognizes_only_the_two_standard_installations() {
        let helper = Path::new("/Applications/Aixlarity.app/Contents/Helpers/aixlarity");
        let home = Path::new("/Users/A Person");
        assert_eq!(mac_installation(helper, None), Some("system"));
        let user = home.join(helper.strip_prefix("/").unwrap());
        assert_eq!(mac_installation(&user, Some(home)), Some("home"));
        assert_eq!(mac_installation(&user, Some(Path::new("/Users/B"))), None);
        assert_eq!(
            mac_installation(&home.join("bin/aixlarity"), Some(home)),
            None
        );
    }

    async fn site() -> Arc<Site> {
        site_in(None).await
    }

    async fn site_in(codespace: Option<Codespace>) -> Arc<Site> {
        let (site, listener) = Site::open(Some(0), codespace, None).await.unwrap();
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
        site.link(None).split_once("enter=").unwrap().1.to_string()
    }

    #[tokio::test]
    async fn usage_is_only_offered_to_the_local_app_owner() {
        let browser = site().await;
        let here = |site: &Site| format!("Host: {}\r\nOrigin: {}", site.address, site.origin());
        let auth = |site: &Site| format!("{}\r\nAuthorization: Bearer {}", here(site), site.key);
        let endpoint = "POST /api/usage";
        let stop = r#"{"kind":"stop","permit":"gone"}"#;
        let enter = "POST /api/enter";
        let offered = |body: String| serde_json::from_str::<Value>(&body).unwrap()["usage"].clone();
        assert_eq!(
            offered(
                ask(&browser, enter, &here(&browser), &code(&browser))
                    .await
                    .1
            ),
            false
        );
        assert_eq!(ask(&browser, endpoint, &auth(&browser), stop).await.0, 403);
        let (app, listener) = Site::open(Some(0), None, Some(crate::usage::Usage::default()))
            .await
            .unwrap();
        tokio::spawn(app.clone().listen(listener));
        assert_eq!(
            offered(ask(&app, enter, &here(&app), &code(&app)).await.1),
            true
        );
        assert_eq!(ask(&app, endpoint, &here(&app), stop).await.0, 401);
        assert_eq!(ask(&app, endpoint, &auth(&app), stop).await.0, 200);
        let guest = Guest {
            project: "private".into(),
            goal: "one".into(),
        };
        app.guests
            .lock()
            .unwrap()
            .push(("invite".into(), "guest".into(), guest));
        for header in [
            format!("{}\r\nAuthorization: Bearer guest", here(&app)),
            format!("{}\r\nDNT: 1", auth(&app)),
            format!("{}\r\nSec-GPC: 1", auth(&app)),
            format!("Host: {}\r\nAuthorization: Bearer {}", app.address, app.key),
            format!(
                "Host: localhost:4800\r\nOrigin: http://localhost:4800\r\nAuthorization: Bearer {}",
                app.key
            ),
        ] {
            assert_eq!(ask(&app, endpoint, &header, stop).await.0, 403);
        }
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
                "another server there, through a tunnel",
                "Host: localhost:4800\r\nOrigin: http://localhost:3000".to_string(),
            ),
            (
                "a name that begins like ours",
                "Host: localhost.evil.example:4767".to_string(),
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
        let tunnel = "Host: localhost:4800\r\nOrigin: http://localhost:4800";
        assert_eq!(ask(&site, enter, tunnel, &code(&site)).await.0, 200);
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
        let start = format!("https://{public}/?enter=");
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

    #[tokio::test]
    async fn a_guest_looks_at_one_goal_from_outside() {
        let site = site().await;
        let ours = format!("Host: {}", site.address);
        let outside = "Host: mac.example.net\r\nOrigin: https://mac.example.net";
        assert_eq!(ask(&site, "POST /api/enter", outside, "x").await.0, 403);
        let link = |guest| json!({"method": "share/link", "project": "/a b", "params": {"goal": "g-1", "guest": guest}});
        assert!(site.share("share/link", &link(true)).await.is_err());

        site.remember(Settings {
            address: Some("https://mac.example.net".into()),
            ..Settings::default()
        });
        let made = site.share("share/link", &link(true)).await.unwrap();
        let made = made["link"].as_str().unwrap();
        let (origin, rest) = made.split_once("/#enter=").unwrap();
        let (code, place) = rest.split_once('&').unwrap();
        assert_eq!(
            (origin, place),
            ("https://mac.example.net", "project=/a%20b&goal=g-1")
        );
        let mut keys = Vec::new();
        for _ in 0..2 {
            let (status, answer) = ask(&site, "POST /api/enter", outside, code).await;
            let answer: Value = serde_json::from_str(&answer).unwrap();
            assert_eq!((status, &answer["guest"]), (200, &json!(true)));
            keys.push(answer["key"].as_str().unwrap().to_string());
        }
        assert_ne!(keys[0], site.key);

        let guest = format!("{outside}\r\nAuthorization: Bearer {}", keys[0]);
        let refused = "You can look at this goal, but not change it";
        for (method, goal, is_refused) in [
            ("goals/view", "g-1", false),
            ("goals/view", "g-2", true),
            ("goals/command", "g-1", true),
            ("oversight/open", "g-1", true),
            ("oversight/handoff", "g-1", true),
            ("oversight/audit", "g-1", true),
            ("oversight/review", "g-1", true),
            ("share/link", "g-1", true),
        ] {
            let call = json!({"method": method, "project": "/a b", "params": {"goal": goal}});
            let answer = ask(&site, "POST /api/call", &guest, &call.to_string())
                .await
                .1;
            assert_eq!(answer.contains(refused), is_refused, "{method} {goal}");
        }
        for what in ["{}", r#"{"project": "/a b", "goal": "g-2"}"#] {
            assert_eq!(ask(&site, "POST /api/follow", &guest, what).await.0, 401);
        }
        // A proxy that names us instead of itself, and somebody who has no such name.
        let through = format!("{ours}\r\nOrigin: https://mac.example.net");
        assert_eq!(ask(&site, "POST /api/enter", &through, code).await.0, 200);
        let evil = "Host: mac.example.net\r\nOrigin: https://evil.example";
        assert_eq!(ask(&site, "POST /api/enter", evil, code).await.0, 403);

        site.share("share/end", &json!({})).await.unwrap();
        assert_eq!(ask(&site, "POST /api/enter", outside, code).await.0, 401);
        assert_eq!(ask(&site, "POST /api/call", &guest, "{}").await.0, 401);

        let own = site.share("share/link", &link(false)).await.unwrap();
        let own = own["link"].as_str().unwrap().to_string();
        assert!(own.ends_with("&keep=yes&project=/a%20b&goal=g-1"), "{own}");
        let code = own.split(['=', '&']).nth(1).unwrap();
        let answer = ask(&site, "POST /api/enter", outside, code).await.1;
        assert!(answer.contains(&site.key));
        assert_eq!(ask(&site, "POST /api/enter", outside, code).await.0, 401);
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
            // Addresses may be named, as examples, but nothing is fetched from one.
            for outside in [
                "src=\"http",
                "href=\"http",
                "from 'http",
                "import('http",
                "fetch('http",
                "url(http",
                "//cdn",
                "@import",
            ] {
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
