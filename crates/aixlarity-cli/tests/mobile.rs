//! Exercise the real CLI and an independent goal owner against a throwaway
//! loopback relay. Only the test server binds a port. No account or AI is used.
#![cfg(unix)]

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use aixlarity_core::goals::journal::now_ms;
use aixlarity_core::goals::sandbox::Sandbox;
use serde_json::{json, Value};
use uuid::Uuid;

const TOKEN: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

fn wait<T>(mut ready: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(value) = ready() {
            return value;
        }
        assert!(Instant::now() < deadline, "timed out waiting for child");
        std::thread::sleep(Duration::from_millis(25));
    }
}

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Process {
    fn done(mut self) -> String {
        let status = wait(|| self.0.try_wait().unwrap());
        let mut text = String::new();
        self.0
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert!(status.success(), "{text}");
        assert!(text.contains("test@example.org"));
        assert!(!text.contains(TOKEN) && !text.contains("23456"));
        text
    }
}

fn cli(root: &std::path::Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aixlarity"));
    cmd.current_dir(root.join("project"))
        .env("HOME", root.join("home"))
        .env("AIXLARITY_TRUST", "1")
        .env("AIXLARITY_LANG", "en");
    cmd
}

struct Room {
    root: PathBuf,
    id: String,
    relay: TcpListener,
    runner: Option<Process>,
    sandboxed: bool,
}

impl Drop for Room {
    fn drop(&mut self) {
        drop(self.runner.take());
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Room {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("aixlarity-mobile-{}", Uuid::new_v4()));
        fs::create_dir_all(root.join("home")).unwrap();
        let project = root.join("project");
        fs::create_dir_all(&project).unwrap();
        for args in ["init -q", "commit --allow-empty -qm first"] {
            assert!(Command::new("git")
                .current_dir(&project)
                .env("HOME", root.join("home"))
                .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
                .args(args.split_whitespace())
                .status()
                .unwrap()
                .success());
        }
        assert!(cli(&root)
            .args(["trust", "set", "trusted"])
            .output()
            .unwrap()
            .status
            .success());
        let sandboxed = Sandbox::detect().is_some();
        let file = root.join("goal.json");
        fs::write(&file, json!({
            "executor":"fake","title":"private", "allow_unsandboxed_checks":!sandboxed,
            "limits":{"workers":1},
            "tickets":[{"id":"private-ticket","title":"private-title",
                "instructions":"sleep 60000\nwrite report private-data",
                "mandate":{"write":["report"]}, "checks":[{"name":"private-check","run":"test -s report"}]}]
        }).to_string()).unwrap();
        let runner = Process(
            cli(&root)
                .args(["goal", "run", "--yes"])
                .arg(file)
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let relay = TcpListener::bind("127.0.0.1:0").unwrap();
        relay.set_nonblocking(true).unwrap();
        let mut room = Self {
            root,
            id: String::new(),
            relay,
            runner: Some(runner),
            sandboxed,
        };
        room.id = wait(|| {
            if room
                .runner
                .as_mut()
                .unwrap()
                .0
                .try_wait()
                .unwrap()
                .is_some()
            {
                let mut reason = String::new();
                room.runner
                    .as_mut()
                    .unwrap()
                    .0
                    .stderr
                    .take()
                    .unwrap()
                    .read_to_string(&mut reason)
                    .unwrap();
                panic!("fake runner exited too early: {reason}");
            }
            let status = room.status();
            (status["counts"]["working"] == 1).then(|| status["id"].as_str().unwrap().to_owned())
        });
        room
    }

    fn status(&self) -> Value {
        let output = cli(&self.root)
            .args(["goal", "status", "--json"])
            .output()
            .unwrap();
        serde_json::from_slice(&output.stdout).unwrap_or_default()
    }

    fn connect(&self, allow: bool) -> (Process, TcpStream) {
        self.connect_in(allow, "en")
    }

    fn connect_in(&self, allow: bool, language: &str) -> (Process, TcpStream) {
        let mut cmd = cli(&self.root);
        cmd.env("AIXLARITY_LANG", language);
        cmd.args([
            "mobile",
            &self.id,
            "--server",
            &format!("http://{}", self.relay.local_addr().unwrap()),
        ]);
        if allow {
            cmd.arg("--allow-resume");
        }
        let mut child = Process(
            cmd.stdin(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        writeln!(child.0.stdin.as_mut().unwrap(), "abcde-23456").unwrap();
        let (link, body) = self.read("link");
        assert_eq!(
            body,
            json!({"code":"ABCDE23456","label":"Aixlarity","allowResume":allow})
        );
        (child, link)
    }

    fn mobile(&self, allow: bool) -> Process {
        let (child, link) = self.connect(allow);
        reply(
            link,
            200,
            json!({"id":Uuid::new_v4().to_string(),"owner":"test@example.org","token":TOKEN}),
        );
        child
    }

    fn read(&self, path: &str) -> (TcpStream, Value) {
        let (stream, _) = wait(|| self.relay.accept().ok());
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(4)))
            .unwrap();
        let mut reader = BufReader::new(&stream);
        let mut headers = String::new();
        while !headers.ends_with("\r\n\r\n") {
            assert!(reader.read_line(&mut headers).unwrap() > 0);
        }
        assert!(headers.starts_with(&format!("POST /v1/bridge/{path} HTTP/1.1")));
        let mut length = 0;
        let mut auth = None;
        for (key, value) in headers.lines().filter_map(|s| s.split_once(": ")) {
            if key.eq_ignore_ascii_case("authorization") {
                auth = Some(value.to_owned());
            }
            if key.eq_ignore_ascii_case("content-length") {
                length = value.parse().unwrap();
            }
        }
        assert_eq!(auth, (path != "link").then(|| format!("Bearer {TOKEN}")));
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        let text = String::from_utf8(body).unwrap();
        assert!(!text.contains("private") && !text.contains(&self.id));
        (stream, serde_json::from_str(&text).unwrap())
    }

    fn unlink(&self) {
        let (stream, body) = self.read("unlink");
        assert_eq!(body, json!({}));
        reply(stream, 200, json!({"ok":true}));
    }

    fn exchange(
        &self,
        stream: TcpStream,
        mut command: Value,
        pro: bool,
        result: &str,
    ) -> (TcpStream, Value) {
        if command["id"].is_null() {
            command["id"] = json!(Uuid::new_v4().to_string());
        }
        if command["expiresAt"].is_null() {
            command["expiresAt"] = json!(now_ms() / 1000 + 120);
        }
        reply(stream, 200, json!({"pro":pro,"command":command}));
        let (stream, body) = self.read("sync");
        assert_eq!(body["ack"], json!({"id":command["id"],"result":result}));
        (stream, body["status"].clone())
    }
}

fn reply(mut stream: TcpStream, status: u16, body: Value) {
    let text = body.to_string();
    write!(stream,"HTTP/1.1 {status} Response\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{text}",text.len()).unwrap();
}

#[test]
fn pairing_never_follows_redirects_and_interrupt_during_link_is_safe() {
    let room = Room::new();
    let (mut child, mut link) = room.connect(false);
    let address = room.relay.local_addr().unwrap();
    write!(
        link,
        "HTTP/1.1 307 Redirect\r\nLocation: http://{address}/redirect\r\nContent-Length: 0\r\n\r\n"
    )
    .unwrap();
    let status = wait(|| child.0.try_wait().unwrap());
    assert!(!status.success());
    assert!(room.relay.accept().is_err());

    let (child, link) = room.connect(false);
    assert!(Command::new("kill")
        .args(["-INT", &child.0.id().to_string()])
        .status()
        .unwrap()
        .success());
    reply(
        link,
        200,
        json!({"id":Uuid::new_v4().to_string(),"owner":"test@example.org","token":TOKEN}),
    );
    room.unlink();
    let mut child = child;
    assert!(wait(|| child.0.try_wait().unwrap()).success());
    assert_eq!(room.status()["state"], "running");
}

#[test]
fn a_stalled_owner_does_not_acknowledge_an_unobserved_pause() {
    let room = Room::new();
    // Keep the runner lock held without anyone reading the goal inbox.
    // Process::drop also reaps a suspended fake runner on test failure.
    assert!(Command::new("kill")
        .args(["-STOP", &room.runner.as_ref().unwrap().0.id().to_string()])
        .status()
        .unwrap()
        .success());
    let mut child = room.mobile(false);
    writeln!(child.0.stdin.as_mut().unwrap(), "yes").unwrap();
    let (stream, body) = room.read("sync");
    let (stream, status) = room.exchange(
        stream,
        json!({"action":"pause","sequence":body["status"]["sequence"]}),
        true,
        "failed",
    );
    assert_eq!(body["status"], status);
    reply(stream, 401, json!({"error":"revoked"}));
    room.unlink();
    child.done();
}

#[test]
fn removing_project_trust_ends_sharing_before_the_next_snapshot() {
    let room = Room::new();
    let mut child = room.mobile(false);
    writeln!(child.0.stdin.as_mut().unwrap(), "yes").unwrap();
    let (stream, _) = room.read("sync");
    assert!(cli(&room.root)
        .args(["trust", "set", "untrusted"])
        .output()
        .unwrap()
        .status
        .success());
    // No command to trigger an authorization check. Passive sharing must
    // still stop, and the next request must be unlink without any counters.
    reply(stream, 200, json!({"pro":false,"command":null}));
    room.unlink();
    assert!(child.done().contains("no longer trusted"));
    assert_eq!(room.status()["state"], "running");
}

#[test]
fn duplicate_id_never_changes_a_previous_decision_or_pauses_the_owner() {
    let room = Room::new();
    let mut child = room.mobile(false);
    writeln!(child.0.stdin.as_mut().unwrap(), "yes").unwrap();
    let (stream, body) = room.read("sync");
    let seq = &body["status"]["sequence"];
    let id = Uuid::new_v4().to_string();
    let (stream, _) = room.exchange(
        stream,
        json!({"id":id,"action":"drain","sequence":seq}),
        false,
        "denied",
    );
    let (stream, _) = room.exchange(
        stream,
        json!({"id":id,"action":"pause","sequence":seq}),
        true,
        "denied",
    );
    reply(stream, 401, json!({"error":"revoked"}));
    room.unlink();
    child.done();
    assert_eq!(room.status()["state"], "running");
}

#[test]
fn lost_receipt_is_retried_and_pro_can_drain_the_external_owner() {
    let room = Room::new();
    let mut child = room.mobile(false);
    writeln!(child.0.stdin.as_mut().unwrap(), "yes").unwrap();
    let (stream, body) = room.read("sync");
    let id = Uuid::new_v4().to_string();
    let (mut stream, status) = room.exchange(
        stream,
        json!({"id":id,"action":"drain","sequence":body["status"]["sequence"]}),
        true,
        "applied",
    );
    assert_eq!(status["state"], "finishing");
    // Lose the connection *after* sending successful HTTP headers.
    write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: 99\r\n\r\n{{").unwrap();
    drop(stream);
    let (stream, body) = room.read("sync");
    assert_eq!(body["ack"], json!({"id":id,"result":"applied"}));
    reply(stream, 401, json!({"error":"revoked"}));
    room.unlink();
    child.done();
    assert_eq!(room.status()["state"], "finishing");
}

#[test]
fn pairing_must_be_confirmed_locally_and_ctrl_c_unlinks_without_killing_the_desktop_runner() {
    let room = Room::new();
    let mut child = room.mobile(false);
    writeln!(child.0.stdin.as_mut().unwrap(), "no").unwrap();
    room.unlink();
    assert!(child.done().contains("cancelled"));
    // A translated confirmation is not a new authorization keyword. The next
    // request must be unlink, with no status, even when Pro resume was enabled.
    let (mut child, link) = room.connect_in(true, "zh-TW");
    reply(
        link,
        200,
        json!({"id":Uuid::new_v4().to_string(),"owner":"test@example.org","token":TOKEN}),
    );
    writeln!(child.0.stdin.as_mut().unwrap(), "是").unwrap();
    room.unlink();
    let message = child.done();
    for required in [
        "帳號：test@example.org",
        "可能產生費用",
        "輸入 yes",
        "已取消配對",
    ] {
        assert!(message.contains(required), "{message}");
    }
    let mut child = room.mobile(false);
    writeln!(child.0.stdin.as_mut().unwrap(), "yes").unwrap();
    let (stream, body) = room.read("sync");
    assert!(body.get("ack").is_none());
    reply(stream, 200, json!({"pro":false,"command":null}));
    assert!(Command::new("kill")
        .args(["-INT", &child.0.id().to_string()])
        .status()
        .unwrap()
        .success());
    room.unlink();
    child.done();
    assert_eq!(room.status()["state"], "running");
}

#[test]
fn only_valid_fresh_actions_reach_the_owner_and_resume_uses_a_real_runner() {
    let room = Room::new();
    eprintln!(
        "Runner will resume under a working sandbox: {}",
        room.sandboxed
    );
    let mut child = room.mobile(true);
    writeln!(child.0.stdin.as_mut().unwrap(), "yes").unwrap();
    let (mut stream, body) = room.read("sync");
    let seq = &body["status"]["sequence"];
    assert_eq!(body["status"]["state"], "running");
    assert_eq!(body["status"]["working"], 1);
    for (command, pro, result) in [
        (json!({"action":"accept", "sequence":seq}), true, "denied"),
        (json!({"action":"pause", "sequence":seq}), false, "denied"),
        (json!({"action":"drain", "sequence":seq}), false, "denied"),
        (json!({"action":"pause", "sequence":0}), true, "stale"),
        (
            json!({"action":"pause", "sequence":seq,"expiresAt":1}),
            true,
            "stale",
        ),
    ] {
        (stream, _) = room.exchange(stream, command, pro, result);
    }
    // The owner advances between a sync and a phone's response.
    assert!(cli(&room.root)
        .args(["goal", "agents", "2"])
        .output()
        .unwrap()
        .status
        .success());
    wait(|| (room.status()["workers"] == 2).then_some(()));
    let (stream, status) = room.exchange(
        stream,
        json!({"action":"pause","sequence":seq}),
        true,
        "stale",
    );
    let (stream, _) = room.exchange(
        stream,
        json!({"action":"pause","sequence":status["sequence"]}),
        true,
        "applied",
    );
    reply(stream, 401, json!({"error":"revoked"}));
    room.unlink();
    child.done();
    wait(|| (room.status()["state"] == "paused").then_some(()));
    for allow in [false, true] {
        let mut child = room.mobile(allow);
        writeln!(child.0.stdin.as_mut().unwrap(), "yes").unwrap();
        let (stream, body) = room.read("sync");
        let resume = json!({"action":"resume","sequence":body["status"]["sequence"]});
        let (stream, _) = room.exchange(stream, resume.clone(), false, "denied");
        let applied = allow && room.sandboxed;
        let (stream, _) = room.exchange(
            stream,
            resume,
            true,
            if applied { "applied" } else { "denied" },
        );
        if applied {
            wait(|| (room.status()["counts"]["working"] == 1).then_some(()));
        } else {
            assert_eq!(room.status()["state"], "paused");
        }
        reply(stream, 401, json!({"error":"revoked"}));
        room.unlink();
        child.done();
        assert_eq!(room.status()["running"], false);
    }
    assert!(!room.root.join("project/report").exists());
}
