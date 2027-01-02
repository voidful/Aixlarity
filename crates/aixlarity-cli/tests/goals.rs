//! The program as its users have it, with pretend agents: offline and free.
//!
//! What the tests inside the crates cannot show is here: that nothing is lost
//! when the program is killed, and that a page can do everything over the wire.
#![cfg(unix)]

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

/// A project and a home of its own, so that nothing of the user's is touched.
struct Room(PathBuf);

impl Room {
    fn new(name: &str) -> Self {
        let folder = format!("aixlarity-{name}-{}", uuid::Uuid::new_v4());
        let root = std::env::temp_dir().join(folder);
        fs::create_dir_all(root.join("home")).unwrap();
        fs::create_dir_all(root.join("project")).unwrap();
        let room = Self(fs::canonicalize(root).unwrap());
        fs::write(room.0.join("project/README.md"), "# Project\n").unwrap();
        for line in ["init -q", "add -A", "commit -qm first"] {
            let mut git = room.command("git");
            git.args(["-c", "user.name=t", "-c", "user.email=t@example.com"]);
            assert!(git.args(line.split(' ')).status().unwrap().success());
        }
        room
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command.current_dir(self.0.join("project"));
        command.env("HOME", self.0.join("home"));
        command
    }

    fn aixlarity(&self) -> Command {
        self.command(env!("CARGO_BIN_EXE_aixlarity"))
    }

    /// `aixlarity goal ...` in a project that is on nobody's list of trusted
    /// folders.
    fn goal(&self, arguments: &[&str]) -> Command {
        let mut command = self.aixlarity();
        command
            .env("AIXLARITY_TRUST", "0")
            .arg("goal")
            .args(arguments);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        command
    }

    /// Store a goal where `goal run` finds it.
    fn plan(&self, name: &str, tickets: Value) -> String {
        let goal = json!({
            "title": name, "executor": "fake", "allow_unsandboxed_checks": true,
            "tickets": tickets,
        });
        let path = self.0.join(format!("{name}.json"));
        fs::write(&path, goal.to_string()).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn status(&self, name: &str) -> Value {
        let mut command = self.goal(&["status", name]);
        let output = command.arg("--json").output().unwrap();
        serde_json::from_slice(&output.stdout).unwrap()
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join("project").join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn file(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.0.join("project").join(path)).ok()
    }

    /// Where the program keeps what belongs to the goal with this name.
    fn folder(&self, name: &str) -> Option<PathBuf> {
        let start = format!("{name}-");
        list(&self.0.join("home/.aixlarity/workspaces"))
            .into_iter()
            .flat_map(|workspace| list(&workspace.join("goals")))
            .find(|goal| {
                goal.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(&start)
            })
    }

    /// What happened so far.
    fn events(&self, goal: &str) -> Vec<Value> {
        let journal = self.folder(goal).map(|goal| goal.join("journal.jsonl"));
        let text = journal.and_then(|path| fs::read_to_string(path).ok());
        let text = text.unwrap_or_default();
        // The last line may still be on its way.
        let whole = text.rsplit_once('\n').map_or("", |(whole, _)| whole);
        whole
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn list(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.path()).collect()
}

fn wait_until(what: &str, seconds: u64, mut good: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while !good() {
        assert!(Instant::now() < deadline, "waited too long: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

// ---- what the exercise and the website say ----

/// Learners run this very file and read what should happen next to it, and the
/// chapters quote its journal. So it has to go wrong in exactly these ways.
#[test]
fn the_exercise_goes_as_its_text_says() {
    let room = Room::new("exercise");
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../exercises/02-own-goal/goal.json");
    let mut goal: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    // Not every machine that runs the tests has a sandbox. Learners need one.
    goal["allow_unsandboxed_checks"] = json!(true);
    goal["title"] = json!("shop");
    let path = room.0.join("goal.json");
    fs::write(&path, goal.to_string()).unwrap();

    let run = room
        .goal(&["run", path.to_str().unwrap(), "--yes"])
        .output();
    assert!(run.unwrap().status.success());

    let mut causes = BTreeMap::new();
    let mut integrated = Vec::new();
    for record in room.events("shop") {
        let event = &record["event"];
        let ticket = event["step"]["ticket"].as_str().unwrap_or_default();
        if let Some(cause) = event["outcome"]["failure"]["cause"].as_str() {
            causes.insert(ticket.to_string(), cause.to_string());
        }
        if event["type"] == "merged" {
            integrated.push(ticket.to_string());
        }
    }
    let expected = [("discounts", "out_of_scope"), ("prices", "checks_failed")];
    assert_eq!(causes, expected.map(|(a, b)| (a.into(), b.into())).into());
    assert_eq!(integrated.len(), 4, "{integrated:?}");
    assert_eq!(
        (&*integrated[0], &*integrated[3]),
        ("money-format", "receipt")
    );
    assert_eq!(
        room.file("shop/prices.txt"),
        None,
        "nothing was accepted yet"
    );
}

/// A merge-tree object write failed this way during a restart on a shared
/// filesystem. Inject the diagnostic only in this child's private Git wrapper.
/// An agent turn, its check and publication must never be replayed for it.
#[test]
fn only_a_transient_merge_tree_write_is_retried_once() {
    use std::os::unix::fs::PermissionsExt;
    for (fault, tries, done) in [("once", 2, 1), ("always", 2, 0), ("denied", 1, 0)] {
        let room = Room::new("merge-retry");
        let file = room.plan(
            "retry",
            json!([{
                "id": "a", "title": "One edit", "instructions": "append result.txt once",
                "mandate": {"write": ["result.txt"]},
                "checks": [{"name": "once", "run": "grep -qx once result.txt"}]
            }]),
        );
        let wrapper = room.0.join("git");
        fs::write(
            &wrapper,
            r#"#!/bin/sh
for word in "$@"; do
    if [ "$word" = merge-tree ]; then
        reason='No such file or directory'
        if [ "$FAULT" = once ] && [ -s "$ATTEMPTS" ]; then
            printf x >> "$ATTEMPTS"
            break
        fi
        if [ "$FAULT" = denied ]; then reason='Permission denied'; fi
        printf x >> "$ATTEMPTS"
        echo "error: unable to create temporary file: $reason" >&2
        echo 'fatal: failure to merge' >&2
        exit 128
    fi
done
PATH="$ORIGINAL_PATH" exec git "$@"
"#,
        )
        .unwrap();
        fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
        let attempts = room.0.join("attempts");
        let original = std::env::var_os("PATH").unwrap();
        let path = std::iter::once(room.0.clone()).chain(std::env::split_paths(&original));
        let output = room
            .goal(&["run", &file, "--yes"])
            .env("PATH", std::env::join_paths(path).unwrap())
            .env("ORIGINAL_PATH", &original)
            .env("ATTEMPTS", &attempts)
            .env("FAULT", fault)
            .output()
            .unwrap();
        assert_eq!(
            fs::read_to_string(&attempts).unwrap_or_default().len(),
            tries,
            "{fault}: {output:?}"
        );
        let events = room.events("retry");
        let count = |kind| events.iter().filter(|e| e["event"]["type"] == kind).count();
        assert_eq!(count("turn_started"), 1);
        assert_eq!(count("checked"), 1);
        assert_eq!(integrated(&events), done, "{fault}: {events:?}");
        if done == 0 {
            assert!(events.iter().any(|e| e["event"]["mode"] == "paused"
                && e["event"]["reason"]
                    .as_str()
                    .is_some_and(|reason| reason.contains("could not integrate"))));
        }
        assert_eq!(room.file("result.txt"), None);
    }
}

// ---- killed in the middle ----

/// `agents` chains next to each other, with some links between them. A ticket's
/// check needs the files of those it depends on, and every tenth agent lies in
/// its first try.
fn large_goal(tickets: usize, agents: usize, ms: usize) -> Value {
    let file = |i: usize| format!("part/{}/{i}.txt", i % 7);
    let ticket = |i: usize| {
        let before: Vec<usize> = [agents, agents + 3]
            .into_iter()
            .filter(|back| *back == agents || i.is_multiple_of(5))
            .filter_map(|back| i.checked_sub(back))
            .collect();
        let write = format!("write {} {i}", file(i));
        let write = match i % 10 {
            5 => format!(
                "[1] claim all done\n[1] append {} nothing\n[2] {write}",
                file(i)
            ),
            _ => write,
        };
        let needed = before
            .iter()
            .map(|other| format!("test -s {} && ", file(*other)));
        json!({
            "id": format!("t{i}"), "title": format!("Part {i}"),
            "instructions": format!("sleep {}\n{write}", ms / 2 + i * 7919 % ms),
            "depends_on": before.iter().map(|other| format!("t{other}")).collect::<Vec<_>>(),
            "mandate": {"write": [file(i)]},
            "checks": [{
                "name": "parts are there",
                "run": format!("{}grep -qx {i} {}", needed.collect::<String>(), file(i)),
            }],
        })
    };
    json!({
        "title": "Large", "executor": "fake", "allow_unsandboxed_checks": true,
        // Otherwise the number of agents follows the results, and here some lie on purpose.
        "limits": {"workers": agents, "exactly": true, "checkers": 8},
        "tickets": (0..tickets).map(ticket).collect::<Vec<_>>(),
    })
}

fn integrated(events: &[Value]) -> usize {
    let is_done = |event: &&Value| event["event"]["outcome"]["is"] == "integrated";
    events.iter().filter(is_done).count()
}

/// From the journal alone: nothing done twice, nothing too early, never too many
/// at once. Gives the largest number of agents at work at the same time.
fn audit(events: &[Value], goal: &Value) -> usize {
    let mut before: HashMap<&str, Vec<&str>> = HashMap::new();
    for ticket in goal["tickets"].as_array().unwrap() {
        let others = ticket["depends_on"].as_array().unwrap();
        let others = others.iter().map(|other| other.as_str().unwrap());
        before.insert(ticket["id"].as_str().unwrap(), others.collect());
    }
    let (mut turns, mut at_work, mut done) = (HashSet::new(), HashSet::new(), HashSet::new());
    let mut most = 0;
    for (number, event) in events.iter().enumerate() {
        assert_eq!(event["seq"], number + 1, "the journal has a gap");
        let event = &event["event"];
        let ticket = event["step"]["ticket"].as_str().unwrap_or("");
        match event["type"].as_str().unwrap() {
            "turn_started" => {
                assert!(turns.insert(event["step"].to_string()), "twice: {event}");
                assert!(at_work.insert(ticket), "two agents at once: {event}");
                assert!(!done.contains(ticket), "it was finished: {event}");
                let missing = before[ticket].iter().find(|other| !done.contains(**other));
                assert_eq!(missing, None, "too early: {event}");
                most = most.max(at_work.len());
            }
            "turn_ended" => assert!(at_work.remove(ticket), "nobody was at work: {event}"),
            "merged" if event["outcome"]["is"] == "integrated" => {
                assert!(done.insert(ticket), "integrated twice: {event}");
            }
            _ => {}
        }
    }
    assert_eq!(done.len(), before.len(), "tickets are missing");
    assert!(most <= goal["limits"]["workers"].as_u64().unwrap() as usize);
    most
}

fn kill_in_the_middle(tickets: usize, agents: usize, ms: usize) {
    let room = Room::new("killed");
    let goal = large_goal(tickets, agents, ms);
    fs::write(room.0.join("goal.json"), goal.to_string()).unwrap();
    let mut first = room
        .goal(&["run", "../goal.json", "--yes"])
        .spawn()
        .unwrap();
    let half = || integrated(&room.events("large")) >= tickets * 2 / 5;
    wait_until("the first tickets are integrated", 600, half);
    first.kill().unwrap();
    first.wait().unwrap();

    let before = integrated(&room.events("large"));
    assert!(before < tickets, "it was over before it was killed");
    let status = room.status("large");
    assert_eq!(
        (&status["state"], &status["running"]),
        (&json!("interrupted"), &json!(false))
    );
    assert_eq!(status["counts"]["integrated"], before);

    // A user can read the last complete entry even if the writer was killed
    // mid-line. Resuming must neither replay those integrations nor swallow
    // work that was in flight at the time of the crash.
    let store = aixlarity_core::goals::store::Store {
        dir: room.folder("large").unwrap(),
    };
    let boundary = status["sequence"].as_u64().unwrap();
    let earlier = store.recap(boundary).unwrap();
    assert_eq!(
        earlier.tickets.iter().filter(|t| t.integrated).count(),
        before
    );
    assert_eq!(store.mark_seen(boundary).unwrap(), boundary);

    let second = room.goal(&["resume", "--yes"]).output().unwrap();
    let said = String::from_utf8_lossy(&second.stdout).into_owned();
    assert!(
        second.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&second.stderr)
    );
    let events = room.events("large");
    let most = audit(&events, &goal);
    assert!(most > agents / 2, "only {most} agents at once");
    let later = store.recap(events.len() as u64).unwrap();
    assert_eq!(later.after, boundary);
    let both = earlier.tickets.iter().chain(&later.tickets);
    let merged: HashSet<_> = both
        .clone()
        .filter(|t| t.integrated)
        .map(|t| &t.id)
        .collect();
    assert_eq!(merged.len(), tickets);
    assert_eq!(
        later.tickets.iter().filter(|t| t.integrated).count(),
        tickets - before
    );
    // Every tenth worker claims a bogus first result. The engine can be
    // killed before some attempts reach the checker, so use actual verdicts.
    let failed = events
        .iter()
        .filter(|e| e["event"]["outcome"]["is"] == "failed")
        .count();
    assert!(failed > 0);
    assert_eq!(both.map(|t| t.failures as usize).sum::<usize>(), failed);

    assert!(
        room.file("part/0/0.txt").is_none(),
        "the project changes only when the user says so"
    );
    assert!(room.goal(&["accept"]).status().unwrap().success());
    for i in 0..tickets {
        let path = format!("part/{}/{i}.txt", i % 7);
        assert_eq!(room.file(&path), Some(format!("{i}\n")), "{path}");
    }
}

#[test]
fn a_goal_that_was_killed_goes_on_without_loss_or_repetition() {
    kill_in_the_middle(45, 15, 400);
}

/// `cargo test -p aixlarity --test goals -- --ignored`, some minutes.
#[test]
#[ignore = "takes minutes"]
fn a_thousand_tickets_for_a_hundred_agents_survive_it_as_well() {
    kill_in_the_middle(1000, 100, 8000);
}

// ---- ended in other ways ----

fn send(signal: &str, process: &str) -> bool {
    let mut kill = Command::new("kill");
    let kill = kill.args([signal, process]).stderr(Stdio::null());
    kill.status().unwrap().success()
}

/// The endless checks that run now, as the computer numbers them. A number that the
/// check itself wrote down would say nothing: on Linux its cage counts from 1.
fn endless_checks(seconds: &str) -> Vec<String> {
    let mut ps = Command::new("ps");
    let all = ps.args(["-axww", "-o", "pid=,command="]).output().unwrap();
    let is_ours = |line: &&str| line.split_whitespace().skip(1).eq(["sleep", seconds]);
    let all = String::from_utf8_lossy(&all.stdout).into_owned();
    let number = |line: &str| line.split_whitespace().next().unwrap().to_string();
    all.lines().filter(is_ours).map(number).collect()
}

#[test]
fn whatever_ends_the_program_nothing_goes_on_behind_the_users_back() {
    let room = Room::new("signals");

    // Ctrl-C pauses, so that the next start does not go on by surprise.
    let hang = json!({
        "id": "only", "title": "Only", "instructions": "hang",
        "mandate": {"write": ["a.txt"]}, "checks": [{"name": "c", "run": "true"}],
    });
    let file = room.plan("paused", json!([hang]));
    let program = room.goal(&["run", &file, "--yes"]).spawn().unwrap();
    let working = |event: &Value| event["event"]["type"] == "turn_started";
    wait_until("an agent works", 60, || {
        room.events("paused").iter().any(working)
    });
    send("-INT", &program.id().to_string());
    assert_eq!(program.wait_with_output().unwrap().status.code(), Some(3));
    assert_eq!(room.status("paused")["state"], "paused");

    // Told to end, it takes everything with it.
    let seconds = (1_000_000 + std::process::id()).to_string();
    let running = || endless_checks(&seconds);
    let endless = json!([{
        "id": "only", "title": "Only", "instructions": "write a.txt a",
        "mandate": {"write": ["a.txt"]},
        "checks": [{"name": "endless", "run": format!("exec sleep {seconds}")}],
    }]);
    let file = room.plan("ended", endless.clone());
    let program = room.goal(&["run", &file, "--yes"]).spawn().unwrap();
    wait_until("the check runs", 60, || running().len() == 1);
    send("-TERM", &program.id().to_string());
    assert_eq!(program.wait_with_output().unwrap().status.code(), Some(1));
    wait_until("the check is gone", 10, || running().is_empty());
    assert_eq!(room.status("ended")["state"], "interrupted");

    // Killed, it cannot. The cage on Linux ends with it all the same. On macOS the
    // check goes on, and the next start clears up first.
    let file = room.plan("killed", endless);
    let mut program = room.goal(&["run", &file, "--yes"]).spawn().unwrap();
    wait_until("the check runs", 60, || running().len() == 1);
    let orphans = running();
    program.kill().unwrap();
    program.wait().unwrap();
    if cfg!(target_os = "macos") {
        assert_eq!(running(), orphans);
    }
    let program = room.goal(&["resume", "killed", "--yes"]).spawn().unwrap();
    let is_new = |check: &String| !orphans.contains(check);
    wait_until("the check runs again", 60, || running().iter().any(is_new));
    assert_eq!(running().len(), 1, "two checks at the same time");

    // From another terminal.
    assert!(room.goal(&["stop", "killed"]).status().unwrap().success());
    assert_eq!(program.wait_with_output().unwrap().status.code(), Some(3));
    wait_until("the second check is gone", 10, || running().is_empty());
    assert_eq!(room.status("killed")["state"], "stopped");
}

// ---- the demo ----

/// Without the pauses that let a person watch.
fn fast_demo() -> Value {
    let mut demo: Value = serde_json::from_str(include_str!("../ui/demo-goal.json")).unwrap();
    for ticket in demo["tickets"].as_array_mut().unwrap() {
        let script = ticket["instructions"].as_str().unwrap().lines();
        let script: Vec<&str> = script.filter(|step| !step.contains("sleep ")).collect();
        ticket["instructions"] = json!(script.join("\n"));
        for check in ticket["checks"].as_array_mut().unwrap() {
            let run = check["run"].as_str().unwrap();
            check["run"] = json!(run.split_once(" && ").unwrap().1);
        }
    }
    demo
}

/// The first thing people try must not lead into a dead end.
#[test]
fn the_demo_ends_well_for_whoever_presses_the_main_button() {
    let room = Room::new("demo");
    let file = room.0.join("demo.json");
    fs::write(&file, fast_demo().to_string()).unwrap();
    let run = |arguments: &[&str]| {
        let output = room.goal(arguments).output().unwrap();
        let said = String::from_utf8_lossy(&output.stdout).into_owned();
        let error = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), said + &error)
    };
    let (code, said) = run(&["run", file.to_str().unwrap(), "--yes"]);
    assert_eq!(code, Some(3), "it waits for the user: {said}");
    let needs = room.status("demo")["needs"].clone();
    let waiting: Vec<(&str, &str)> = needs
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|need| {
            let kind = need["kind"].as_str().unwrap();
            let items = need["items"].as_array().unwrap().iter();
            items.map(move |item| (kind, item["ticket"].as_str().unwrap()))
        })
        .collect();
    assert_eq!(waiting, [("approve", "db-backup"), ("look", "tests-load")]);

    for answer in [
        &["deny", "db-backup", "--note", "Keep the old backups"][..],
        &["retry", "tests-load"],
        &["resume", "--yes"],
    ] {
        let (code, said) = run(answer);
        assert_eq!(code, Some(0), "{answer:?}: {said}");
    }
    let goal = room.status("demo");
    assert_eq!(goal["counts"]["integrated"], 30);
    assert_eq!(goal["findings"], 2);
    let (code, said) = run(&["findings"]);
    assert!(
        code == Some(0) && said.contains("phones in one house"),
        "{said}"
    );
}

// ---- installed packages ----

#[test]
fn checks_run_the_packages_and_the_code_of_the_agent() {
    use std::os::unix::fs::PermissionsExt;
    let room = Room::new("packages");
    room.write(".gitignore", "node_modules/\n");
    room.write("src/answer.txt", "41\n");
    let program = "node_modules/.bin/answer";
    room.write(
        program,
        "#!/bin/sh\ncat \"$(dirname \"$0\")/../../src/answer.txt\"\n",
    );
    let program = room.0.join("project").join(program);
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();

    let ticket = json!({
        "id": "only", "title": "Only", "instructions": "write src/answer.txt 42",
        "mandate": {"write": ["src"]}, "checks": [{"name": "answer", "run": "answer | grep 42"}],
    });
    let file = room.plan("packages", json!([ticket]));
    // As if the user had put the project's own programs on their path.
    let path = std::env::var("PATH").unwrap();
    let path = format!("{}:{path}", program.parent().unwrap().display());
    let mut command = room.goal(&["run", &file, "--yes"]);
    let output = command.env("PATH", path).output().unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{said}");
    assert_eq!(room.file("src/answer.txt").as_deref(), Some("41\n"));
}

// ---- from the page ----

type Rows = BTreeMap<u64, Value>;

struct Page {
    program: Child,
    address: String,
    key: String,
    /// The folder that every request is about.
    project: Option<String>,
}

/// `aixlarity ui` in a folder of the room, and the link that it prints.
fn start_page(room: &Room, folder: &str) -> (Child, String) {
    let mut program = room
        .aixlarity()
        .args(["ui", "--no-open"])
        .current_dir(room.0.join(folder))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let lines = BufReader::new(program.stdout.take().unwrap()).lines();
    let link = lines
        .map_while(Result::ok)
        .find(|line| line.contains("#enter="));
    (program, link.expect("a link").trim().to_string())
}

impl Page {
    fn open(room: &Room, folder: &str) -> Self {
        let (program, link) = start_page(room, folder);
        let (address, _) = link.split_once("/#enter=").unwrap();
        let mut page = Self {
            program,
            address: address.strip_prefix("http://").unwrap().to_string(),
            key: String::new(),
            project: None,
        };
        page.enter(&link);
        page
    }

    fn enter(&mut self, link: &str) {
        let (address, rest) = link.split_once("/#enter=").unwrap();
        assert_eq!(address, format!("http://{}", self.address));
        let (code, project) = match rest.split_once("&project=") {
            Some((code, project)) => (code, Some(project.to_string())),
            None => (rest, None),
        };
        let key = self.post("/api/enter", code)["key"].clone();
        self.key = key.as_str().unwrap().to_string();
        self.project = project;
    }

    fn ask(&self, first: &str, body: &str) -> BufReader<TcpStream> {
        let mut stream = TcpStream::connect(&self.address).unwrap();
        let (host, key, length) = (&self.address, &self.key, body.len());
        write!(
            stream,
            "{first} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\n\
             Authorization: Bearer {key}\r\nContent-Length: {length}\r\n\r\n{body}"
        )
        .unwrap();
        let mut answer = BufReader::new(stream);
        let mut line = String::new();
        answer.read_line(&mut line).unwrap();
        assert!(line.starts_with("HTTP/1.1 200"), "{first}: {line}");
        while line != "\r\n" {
            line.clear();
            answer.read_line(&mut line).unwrap();
        }
        answer
    }

    fn post(&self, path: &str, body: &str) -> Value {
        let mut text = String::new();
        self.ask(&format!("POST {path}"), body)
            .read_to_string(&mut text)
            .unwrap();
        serde_json::from_str(&text).unwrap()
    }

    fn try_call(&self, method: &str, params: &Value) -> Value {
        let call = json!({"project": self.project, "method": method, "params": params});
        self.post("/api/call", &call.to_string())
    }

    fn call(&self, method: &str, params: Value) -> Value {
        let answer = self.try_call(method, &params);
        assert!(answer["error"].is_null(), "{method} {params}: {answer}");
        answer["result"].clone()
    }

    fn tell(&self, goal: &str, command: Value) {
        self.call("goals/command", json!({"goal": goal, "command": command}));
    }

    /// Follow the goal as the page does, until it looks like this.
    fn wait_for(&self, goal: &str, what: &str, good: impl Fn(&Value, &Rows) -> bool) -> Rows {
        let about = json!({"project": self.project, "goal": goal}).to_string();
        let news = self.ask("POST /api/follow", &about);
        let patience = Some(Duration::from_secs(60));
        news.get_ref().set_read_timeout(patience).unwrap();
        let mut rows = Rows::new();
        for line in news.lines() {
            let line = line.unwrap_or_else(|_| panic!("nothing new, but not yet: {what}"));
            let news: Value = serde_json::from_str(&line).unwrap_or_default();
            assert!(
                news["error"].is_null() && news["message"]["error"] != true,
                "{news}"
            );
            for row in news["rows"].as_array().into_iter().flatten() {
                rows.insert(row[0].as_u64().unwrap(), row[1].clone());
            }
            if news["goal"].is_object() && good(&news["goal"], &rows) {
                return rows;
            }
        }
        panic!("the program stopped talking before: {what}");
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        let _ = self.program.kill();
        let _ = self.program.wait();
    }
}

#[test]
fn previewing_provider_limits_is_read_only_and_matches_the_cli_in_both_languages() {
    let room = Room::new("preview-quotas");
    let mut page = Page::open(&room, "project");
    page.call("goals/trust", json!({}));
    let limits = json!({"claude":{"usd":4,"workers":2},"codex":{"usd":4,"workers":2}});
    let ticket = |id: &str, executor: &str| {
        json!({
            "id": id, "title": id, "instructions": "check", "executor": executor,
            "mandate":{"write": [id]}, "checks":[{"name":"ok","run":"true"}]
        })
    };
    let spec = json!({
        "title":"preview", "executor":"claude", "team":["codex"],
        "limits":{"budget_usd":8, "workers":2, "quotas":limits},
        "tickets":[ticket("a","claude"),ticket("b","codex")]
    });
    let made = page.call("goals/create", json!({"json":spec.to_string()}));
    let goal = made["goal"]["id"].as_str().unwrap();
    let events = room.events("preview");
    assert!(!events.is_empty());
    let next = json!({"claude":{"usd":0,"workers":2},"codex":{"usd":4,"workers":2}});
    let method = "goals/preview_quotas";
    let response = page.call(method, json!({"goal":goal,"quotas":next}));
    assert_eq!(response["before"]["starts"], 2);
    assert_eq!(response["after"]["starts"], 1);
    assert_eq!(response["changes"][0]["effect"], "wait");
    assert_eq!(response["changes"][0]["ticket"], "a");
    assert_eq!(response["changes"][0]["after"]["reason"], "quota");
    let command = json!({"do":"adjust_quotas","previous":limits,"quotas":next});
    let prefix = &goal[..goal.len() - 1];
    for (method, invalid) in [
        (method, json!({"goal":goal,"quotas":{}})),
        (method, json!({"goal":prefix,"quotas":next})),
        ("goals/command", json!({"goal":prefix,"command":command})),
    ] {
        assert!(page.try_call(method, &invalid)["error"].is_string());
    }
    let args = [
        "quotas",
        "--preview",
        "--goal",
        goal,
        "--quota",
        "claude=0,2",
        "--quota",
        "codex=4,2",
    ];
    for (language, phrase) in [("zh-TW", "改為等候"), ("en", "Now waiting")] {
        let output = room
            .goal(&args)
            .env("AIXLARITY_LANG", language)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(text.contains(phrase));
        assert!(text.contains("0 → 1 · "));
        let output = room
            .goal(&args)
            .env("AIXLARITY_LANG", language)
            .arg("--json")
            .output()
            .unwrap();
        let json: Value = serde_json::from_slice(&output.stdout).unwrap();
        for key in ["sequence", "mode", "before", "after", "changes"] {
            assert_eq!(json[key], response[key], "{key} in {language}");
        }
    }
    assert_eq!(room.events("preview"), events);
    // A guest with a live link must not see or change the owner's proposal.
    page.call(
        "share/address",
        json!({"address":"https://preview.invalid"}),
    );
    let link = page.call("share/link", json!({"guest":true,"goal":goal}));
    let fragment = link["link"]
        .as_str()
        .unwrap()
        .split_once("#enter=")
        .unwrap()
        .1;
    let guest = page.post("/api/enter", fragment.split('&').next().unwrap());
    let owner = std::mem::replace(&mut page.key, guest["key"].as_str().unwrap().to_owned());
    assert!(page.try_call(method, &json!({"goal": goal,"quotas":next}))["error"].is_string());
    page.key = owner;
    page.tell(goal, command.clone());
    let stale = page.try_call("goals/command", &json!({"goal":goal, "command":command}));
    assert!(stale["error"].as_str().unwrap().contains("changed"));
    let status = room.status(goal);
    assert_eq!(status["mode"], "draft");
    assert_eq!(status["running"], false);
    assert_eq!(status["quotas"][0]["usd"], 0.0);
}

#[test]
fn recap_requires_the_owner_and_an_exact_goal_and_sequence() {
    let room = Room::new("recap-access");
    assert!(room
        .command("git")
        .args([
            "remote",
            "add",
            "origin",
            "https://user:example@host.invalid/private/project?test=private"
        ])
        .status()
        .unwrap()
        .success());
    let mut page = Page::open(&room, "project");
    page.call("goals/trust", json!({}));
    let made = page.call("goals/demo", json!({}));
    let goal = made["goal"]["id"].as_str().unwrap();
    let through = made["goal"]["sequence"].as_u64().unwrap();
    let params = json!({"goal": goal, "through": through});
    let deliveries = page.call("goals/deliveries", json!({"goal": goal}));
    assert_eq!(deliveries["sequence"], through);
    assert!(deliveries["messages"].as_array().unwrap().is_empty());
    for invalid in [
        json!({"goal": &goal[..goal.len() - 1]}),
        json!({"goal": goal, "note": 0}),
        json!({"goal": goal, "note": -5}),
        json!({"goal": goal, "note": "1"}),
    ] {
        assert!(page.try_call("goals/deliveries", &invalid)["error"].is_string());
    }
    let methods = ["goals/recap", "goals/recap_seen"];
    for method in methods {
        for invalid in [
            json!({"goal": goal}),
            json!({"goal": goal, "through": -1}),
            json!({"goal": goal, "through": 0}),
            json!({"goal": goal, "through": 1.5}),
            json!({"goal": goal, "through": through.to_string()}),
            json!({"goal": goal, "through": through + 1}),
            // The CLI accepts unambiguous prefixes. A tab needs an exact match.
            json!({"goal": &goal[..goal.len() - 1], "through": through}),
        ] {
            let answer = page.try_call(method, &invalid);
            assert!(answer["error"].is_string(), "{method} {invalid}: {answer}");
        }
    }

    // Exchange the guest code on the same loopback server. No network tunnel
    // is needed to check that a valid guest gets the view but not the owner's cursor.
    page.call("share/address", json!({"address": "https://recap.invalid"}));
    let link = page.call("share/link", json!({"guest": true, "goal": goal}));
    let (_, fragment) = link["link"]
        .as_str()
        .unwrap()
        .split_once("#enter=")
        .unwrap();
    let guest = page.post("/api/enter", fragment.split('&').next().unwrap());
    assert_eq!(guest["guest"], true);
    let owner = std::mem::replace(&mut page.key, guest["key"].as_str().unwrap().to_owned());
    let guest_view = page.call("goals/view", params.clone());
    assert_eq!(guest_view["goal"]["id"], goal);
    assert!(guest_view.get("seen_through").is_none());
    assert!(guest_view.get("origin").is_none());
    assert!(guest_view.get("origin_version").is_none());
    let info = json!({"goal": goal, "with_position": true});
    assert!(page.try_call("goals/view", &info)["error"].is_string());
    let elsewhere = json!({"goal": goal, "current": page.project, "skip": goal});
    let answer = page.try_call("projects/list", &elsewhere);
    assert_eq!(
        answer["error"],
        "You can look at this goal, but not change it"
    );
    assert!(answer.get("result").is_none());
    for method in methods.into_iter().chain(["goals/deliveries"]) {
        let answer = page.try_call(method, &params);
        assert_eq!(
            answer["error"],
            "You can look at this goal, but not change it"
        );
        assert!(answer["result"].is_null());
    }
    page.key = owner;
    assert_eq!(page.call("goals/recap", params.clone())["after"], 0);
    let mine = page.call("goals/view", info.clone());
    assert_eq!(mine["seen_through"], 0);
    assert_eq!(mine["origin"], "host.invalid/private/project");
    assert!(mine["origin_version"].is_string());
    assert!(!mine.to_string().contains("user:example"));
    assert!(!mine.to_string().contains("test=private"));
    page.call("goals/recap_seen", params);
    assert_eq!(page.call("goals/view", info)["seen_through"], through);
}

#[test]
fn unread_activity_is_shared_with_the_cli_but_cannot_answer_requests() {
    let room = Room::new("read-position");
    let page = Page::open(&room, "project");
    page.call("goals/trust", json!({}));
    let path = room.plan(
        "inbox",
        json!([{
            "id":"one", "title":"private title", "mandate":{"write":["app"]},
            "instructions":"ask private-tool private-command\nwrite app/result done",
            "checks":[{"name":"ready","run":"grep -q done app/result"}]
        }]),
    );
    let made = page.call("goals/create", json!({"path":path}));
    let id = made["goal"]["id"].as_str().unwrap();
    let short = &id[..id.len() - 1];
    page.tell(id, json!({"do":"mode","mode":"running"}));
    page.wait_for(id, "permission needed", |v, _| {
        v["running"] == false && v["counts"]["blocked"] == 1
    });
    let events = room.events("inbox");
    let end = events.last().unwrap()["seq"].as_u64().unwrap();
    let read = |args: &[&str], lang: &str| {
        let out = room
            .goal(args)
            .env("AIXLARITY_LANG", lang)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(!text.contains("private"), "{text}");
        text
    };
    let cli = |args: &[&str]| -> Value { serde_json::from_str(&read(args, "en")).unwrap() };
    let other = |skip: &str| {
        page.call(
            "projects/list",
            json!({"current":page.project, "skip":skip}),
        )
    };
    let row = || page.call("projects/list", json!({}))["projects"][0]["activity"][0].clone();
    let unseen = || cli(&["list", "--unread", "--json"])["goals"].clone();
    let recap = || cli(&["recap", "--goal", id, "--json"]);
    let first = row();
    assert_eq!(
        first["unread"],
        json!({"updated":1,"problems":0,"reviews":0,"recovered":0,"integrated":0})
    );
    assert_eq!(unseen(), json!([first]));
    assert!(read(&["list", "--unread"], "zh-TW").contains("1 項任務有動態"));
    assert!(read(&["recap", "--goal", id], "zh-TW").contains("請求授權 ×1"));
    assert!(read(&["recap", "--goal", id], "en").contains(&format!("--through {end} --mark-read")));
    assert_eq!(
        recap(),
        page.call("goals/recap", json!({"goal":id, "through":end}))
    );
    assert_eq!(other(id)["seen_through"], 0);
    assert!(other(short).get("seen_through").is_none());
    for args in [
        vec!["list", "--unread", "--needs-you"],
        vec!["list", "--unread", "--oldest-first"],
        vec!["recap", "--goal", id, "--mark-read"],
        vec!["recap", "--goal", short, "--through", "1", "--mark-read"],
        vec!["recap", "--goal", id, "--through", "0", "--mark-read"],
        vec!["recap", "--goal", id, "--through", "999999", "--mark-read"],
    ] {
        assert!(
            !room.goal(&args).output().unwrap().status.success(),
            "{args:?}"
        );
    }
    assert_eq!(recap()["after"], 0);
    assert_eq!(
        cli(&[
            "recap",
            "--goal",
            id,
            "--through",
            &end.to_string(),
            "--mark-read",
            "--json"
        ]),
        json!({"after":end})
    );
    assert_eq!(other(id)["seen_through"], end);
    assert_eq!(unseen(), json!([]));
    assert!(row().get("unread").is_none());
    assert_eq!(row()["needs"], first["needs"]);
    assert_eq!(recap()["tickets"], json!([]));
    assert_eq!(
        page.call("goals/recap_seen", json!({"goal":id, "through":1}))["after"],
        end
    );
    assert_eq!(room.events("inbox"), events);

    // A bad personal file leaves the actual decision available in both lists.
    let cursor = room.folder("inbox").unwrap().join("seen.json");
    fs::write(&cursor, "private bad cursor").unwrap();
    let broken = row();
    assert_eq!(broken["recap_unavailable"], true);
    assert_eq!(broken["needs"], first["needs"]);
    assert_eq!(unseen(), json!([broken]));
    assert_eq!(
        cli(&["list", "--needs-you", "--json"])["goals"],
        json!([broken])
    );
    assert_eq!(fs::read_to_string(cursor).unwrap(), "private bad cursor");
}

#[test]
fn recap_stays_at_the_displayed_sequence_while_an_agent_works() {
    let room = Room::new("recap-live");
    let page = Page::open(&room, "project");
    page.call("goals/trust", json!({}));
    // Wait for a message, so we can make real HTTP calls while the engine
    // holds its lock. A bounded wait also exposes an accidental lock conflict.
    let file = room.plan(
        "recap",
        json!([{
            "id": "one", "title": "One", "instructions": "hang 20000\nwrite hello.txt ready",
            "mandate": {"write": ["hello.txt"]},
            "checks": [{"name": "ready", "run": "grep -q ready hello.txt"}],
        }]),
    );
    let made = page.call("goals/create", json!({"path": file}));
    let goal = made["goal"]["id"].as_str().unwrap();
    let draft = made["goal"]["sequence"].as_u64().unwrap();
    let recap = |through: u64| page.call("goals/recap", json!({"goal": goal, "through": through}));
    let seen = |through: u64| {
        page.call(
            "goals/recap_seen",
            json!({"goal": goal, "through": through}),
        )
    };
    let view = || page.call("goals/view", json!({"goal": goal}))["goal"].clone();
    page.tell(goal, json!({"do": "mode", "mode": "running"}));
    let screen = std::cell::Cell::new(0);
    page.wait_for(goal, "a working agent", |view, _| {
        screen.set(view["sequence"].as_u64().unwrap());
        view["counts"]["working"] == 1
    });
    let active = screen.get();
    let events = room.events("recap");
    assert_eq!(events.last().unwrap()["seq"], active);
    assert!(active > draft);
    let old = recap(draft);
    assert_eq!(old["through"], draft);
    assert_eq!(old["tickets"], json!([]));
    let progress = recap(active);
    assert_eq!(progress["after"], 0);
    assert_eq!(progress["through"], active);
    assert_eq!(progress["through_at"], events.last().unwrap()["at"]);
    assert_eq!(progress["tickets"][0]["id"], "one");
    assert_eq!(progress["tickets"][0]["started"], 1);
    assert_eq!(seen(active), json!({"after": active}));
    let working = view();
    assert_eq!(working["running"], true);
    assert_eq!(working["sequence"], active);
    assert_eq!(room.events("recap"), events);

    page.tell(goal, json!({"do": "say", "text": "say continue"}));
    page.wait_for(goal, "uninterrupted completion", |view, _| {
        view["state"] == "finished" && view["running"] == false
    });
    let end = view()["sequence"].as_u64().unwrap();
    let finished = recap(end);
    assert_eq!(finished["after"], active);
    assert_eq!(finished["after_at"], progress["through_at"]);
    assert_eq!(finished["through"], end);
    assert_eq!(finished["tickets"][0]["started"], 0);
    assert_eq!(finished["tickets"][0]["integrated"], true);
    assert_eq!(finished["tickets"][0]["interrupted"], 0);

    // Two tabs racing and then a very late click must leave the latest
    // acknowledgment in place, without appending events of their own.
    std::thread::scope(|scope| {
        let older = scope.spawn(|| seen(end - 1));
        assert_eq!(seen(end), json!({"after": end}));
        assert!(older.join().unwrap()["after"].as_u64().unwrap() >= end - 1);
    });
    assert_eq!(seen(active), json!({"after": end}));
    let stale = recap(active);
    assert_eq!(stale["after"], active);
    assert_eq!(stale["through"], active);
    assert_eq!(stale["through_at"], progress["through_at"]);
    assert_eq!(stale["tickets"], json!([]));
    let empty = recap(end);
    assert_eq!(empty["after"], end);
    assert_eq!(empty["tickets"], json!([]));
    assert_eq!(room.events("recap").last().unwrap()["seq"], end);
}

#[test]
fn publishing_checks_the_destination_even_when_the_same_label_is_still_visible() {
    let room = Room::new("send-version");
    let git = |args: &[&str]| {
        let result = room.command("git").args(args).output().unwrap();
        assert!(result.status.success(), "{args:?}");
        String::from_utf8(result.stdout).unwrap()
    };
    git(&["config", "user.name", "Sample"]);
    git(&["config", "user.email", "sample@example.invalid"]);
    let path = room.0.join("example.git");
    let destination = path.to_str().unwrap();
    git(&["init", "--bare", "-q", destination]);
    let old = format!("{destination}?old");
    git(&["remote", "add", "origin", &old]);
    let page = Page::open(&room, "project");
    page.call("goals/trust", json!({}));
    let plan = room.plan(
        "example",
        json!([{
            "id":"one", "title":"Write one line", "mandate":{"write":["notes"]},
            "instructions":"write notes/result done",
            "checks":[{"name":"line","run":"grep -Fx done notes/result"}]
        }]),
    );
    let made = page.call("goals/create", json!({"path":plan}));
    let id = made["goal"]["id"].as_str().unwrap();
    page.tell(id, json!({"do":"mode","mode":"running"}));
    page.wait_for(id, "the result", |view, _| view["state"] == "finished");
    let view = || page.call("goals/view", json!({"goal":id, "with_position":true}));
    let before = view();
    let mut send =
        json!({"goal":id, "origin":before["origin"], "revision":before["goal"]["result_revision"]});
    assert!(page.try_call("goals/publish", &send)["error"].is_string());
    git(&["remote", "set-url", "origin", destination]);
    send["origin_version"] = before["origin_version"].clone();
    let refused = page.try_call("goals/publish", &send);
    assert!(refused["error"]
        .as_str()
        .unwrap()
        .contains("destination changed"));
    assert!(git(&["--git-dir", destination, "for-each-ref"]).is_empty());
    let after = view();
    assert_eq!(before["origin"], after["origin"]);
    assert_eq!(before["goal"]["sequence"], after["goal"]["sequence"]);
    assert_ne!(before["origin_version"], after["origin_version"]);
    send["origin_version"] = after["origin_version"].clone();
    page.call("goals/publish", send);
    assert_eq!(
        git(&[
            "--git-dir",
            destination,
            "show",
            &format!("aixlarity/{id}:notes/result")
        ]),
        "done\n"
    );
    assert_eq!(room.file("notes/result"), None);
}

#[test]
fn work_is_sent_managed_and_tuned_from_the_page() {
    let room = Room::new("page");
    let page = Page::open(&room, "project");
    assert_eq!(page.call("goals/list", json!({}))["trusted"], false);
    assert_eq!(page.call("goals/trust", json!({}))["trusted"], true);

    // Words become a plan.
    let wish = json!({"text": "Say hello\nSay goodbye", "executor": "fake"});
    let made = page.call("goals/plan", wish);
    let goal = made["goal"]["id"].as_str().unwrap();
    let rows = page.wait_for(goal, "a plan", |view, rows| {
        view["state"] == "draft" && rows.len() == 2
    });

    // The user changes it, adds something, and keeps one ticket back.
    let hello = rows[&0]["id"].as_str().unwrap();
    let mut specs = page.call("goals/specs", json!({"goal": goal, "tickets": [hello]}));
    let versions = specs["versions"].clone();
    assert_eq!(versions[0]["ticket"], hello);
    assert!(versions[0]["seq"].is_u64());
    let spec = &mut specs["specs"][0];
    let file = spec["mandate"]["write"][0].as_str().unwrap().to_string();
    spec["instructions"] = json!(format!("ask rm -rf old\nwrite {file} Good morning"));
    let last = json!({
        "id": "last", "title": "Last", "instructions": "write notes/last.md done",
        "depends_on": [hello], "mandate": {"write": ["notes/last.md"]},
        "checks": [{"name": "greeting", "run": format!("grep -q morning {file}")}],
    });
    // An older window cannot smuggle in a blind overwrite with an addition.
    let old = json!({"do":"edit", "edit":{"change":[spec], "add":[last]}});
    let refused = page.try_call("goals/command", &json!({"goal":goal,"command":old}));
    assert!(refused["error"].is_string());
    let revise = json!({"do":"revise", "versions":versions, "changes":[spec], "restart":false});
    page.tell(goal, revise.clone());
    let stale = page.try_call("goals/command", &json!({"goal":goal,"command":revise}));
    assert!(stale["error"].is_string());
    page.tell(goal, json!({"do":"edit", "edit":{"add":[last]}}));
    page.tell(goal, json!({"do": "hold", "tickets": ["last"], "on": true}));
    page.tell(goal, json!({"do": "say", "text": "Keep it short."}));
    page.tell(goal, json!({"do": "workers", "count": 2}));
    page.tell(goal, json!({"do": "mode", "mode": "running"}));

    // An agent asks before it deletes something.
    page.wait_for(goal, "a question", |view, _| {
        view["needs"][0]["kind"] == "approve"
    });
    let view = page.call("goals/view", json!({"goal": goal}))["goal"].clone();
    let item = &view["needs"][0]["items"][0];
    assert_eq!(item["ticket"], hello);
    page.tell(
        goal,
        json!({"do": "answer", "ticket": hello, "call": item["call"], "allowed": true}),
    );

    page.wait_for(goal, "all but the last", |view, rows| {
        view["counts"]["integrated"] == 2 && rows[&2]["held"] == true && view["running"] == false
    });
    let before = page.call("goals/diff", json!({"goal": goal}));
    assert_eq!(before["integrated"], 2);
    assert_eq!(before["truncated"], false);
    let previous = &before["revision"];
    assert!(previous.is_string());
    assert!(before["authors"]["notes/last.md"].is_null());
    page.tell(
        goal,
        json!({"do": "hold", "tickets": ["last"], "on": false}),
    );
    page.wait_for(goal, "the end", |view, _| view["state"] == "finished");

    let current = page.call("goals/diff", json!({"goal": goal, "since": previous}));
    let revision = &current["revision"];
    assert_ne!(previous, revision);
    assert_eq!(current["integrated"], 3);
    assert_eq!(current["recent"]["integrated"], 1);
    assert_eq!(current["recent"]["since"], *previous);
    assert_eq!(current["recent"]["authors"], json!({"notes/last.md":[2]}));
    assert_eq!(current["recent"]["file_index"][0]["name"], "notes/last.md");
    assert_eq!(current["recent"]["file_index"][0]["added"], 1);
    assert_eq!(current["recent"]["file_index"][0]["truncated"], false);
    assert!(current["diff"].as_str().unwrap().contains("+Good morning"));
    let recent = current["recent"]["diff"].as_str().unwrap();
    assert!(recent.contains("+done") && !recent.contains("Good morning"));
    let details = page.call("goals/ticket_diff", json!({"goal":goal, "ticket":"last"}));
    let ticket = room
        .goal(&["ticket", "last", "--goal", goal, "--diff", "--json"])
        .output()
        .unwrap();
    assert!(ticket.status.success());
    let shown: Value = serde_json::from_slice(&ticket.stdout).unwrap();
    assert_eq!(shown["diff"], recent);
    assert_eq!(shown["file_index"], details["file_index"]);
    assert_eq!(details["diff"], recent);
    let view = page.call("goals/view", json!({"goal":goal}));
    assert_eq!(view["goal"]["result_revision"], *revision);
    let invalid = page.try_call("goals/diff", &json!({"goal":goal,"since":"HEAD"}));
    assert!(invalid["error"]
        .as_str()
        .unwrap()
        .contains("does not belong"));
    for method in ["goals/accept", "goals/publish"] {
        for params in [
            json!({"goal":goal}),
            json!({"goal":goal,"revision":null}),
            json!({"goal":goal,"revision":"","origin":"sample"}),
            json!({"goal":goal,"revision":previous,"origin":"sample","partial":true}),
            json!({"goal":&goal[..goal.len()-1],"revision":revision,"origin":"sample"}),
        ] {
            let denied = page.try_call(method, &params);
            assert!(denied["error"].is_string(), "{method} {params}: {denied}");
        }
    }
    let via_cli = room
        .goal(&[
            "diff",
            goal,
            "--since",
            previous.as_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(via_cli.status.success(), "{via_cli:?}");
    let comparison: Value = serde_json::from_slice(&via_cli.stdout).unwrap();
    assert_eq!(comparison["revision"], *revision);
    assert_eq!(comparison["diff"], recent);
    for action in ["accept", "push"] {
        let old = room
            .goal(&[
                action,
                goal,
                "--revision",
                previous.as_str().unwrap(),
                "--partial",
                "--json",
            ])
            .output()
            .unwrap();
        assert!(!old.status.success());
        let denied: Value = serde_json::from_slice(&old.stdout).unwrap();
        assert!(denied["error"].as_str().unwrap().contains("result changed"));
    }
    let unchanged = page.call("goals/view", json!({"goal":goal}));
    assert_eq!(unchanged["goal"]["sequence"], view["goal"]["sequence"]);
    assert_eq!(room.file("notes/last.md"), None);
    // A new budget does not change what was reviewed.
    page.tell(goal, json!({"do":"budget","usd":100}));
    assert_eq!(
        page.call("goals/accept", json!({"goal": goal, "revision":revision}))["files"],
        3
    );
    assert_eq!(room.file("notes/last.md").as_deref(), Some("done\n"));
    assert_eq!(page.call("goals/undo", json!({"goal": goal}))["files"], 3);
    assert_eq!(room.file("notes/last.md"), None);
}

#[test]
fn attention_lists_real_requests_by_impact_or_age_without_exposing_commands() {
    let room = Room::new("attention");
    let page = Page::open(&room, "project");
    page.call("goals/trust", json!({}));
    let create = |name: &str, waiting: usize| {
        let mut items = vec![json!({
            "id":"ask", "title":"private-title", "mandate":{"write":["app"]},
            "instructions":"ask private-tool private-command\nwrite app/result done",
            "checks":[{"name":"ready","run":"grep -q done app/result"}]
        })];
        for i in 0..waiting {
            items.push(json!({
                "id":format!("after{i}"), "title":"another", "depends_on":["ask"],
                "mandate":{"write":[format!("part{i}")]}, "instructions":format!("write part{i} done"),
                "checks":[{"name":"ready","run":format!("grep -q done part{i}")}]
            }));
        }
        let path = room.plan(name, Value::Array(items));
        let made = page.call("goals/create", json!({"path":path}));
        let id = made["goal"]["id"].as_str().unwrap();
        page.tell(id, json!({"do":"mode","mode":"running"}));
        page.wait_for(id, "the request", |v, _| {
            v["running"] == false && v["counts"]["blocked"] == 1
        });
        id.to_owned()
    };
    let older = create("older", 1);
    let bigger = create("bigger", 2);
    let later = create("later", 1);
    // A new instruction is unrelated to the age of the approval.
    page.tell(&older, json!({"do":"say", "text":"private-instruction"}));
    // Let the short-lived runner started by the instruction return to
    // waiting before checking that reading the list changes no records.
    page.wait_for(&older, "the instruction and the same request", |v, _| {
        v["running"] == false && v["has_messages"] == true && v["counts"]["blocked"] == 1
    });
    let before = room.events("older");
    let read = |args: &[&str], language| {
        let output = room
            .goal(&["list", "--needs-you"])
            .args(args)
            .env("AIXLARITY_LANG", language)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let response = String::from_utf8(output.stdout).unwrap();
        assert!(!response.contains("private-"), "{response}");
        response
    };
    let ordered = |args: &[&str]| {
        let report: Value = serde_json::from_str(&read(args, "en")).unwrap();
        assert_eq!(report["unreadable"], json!([]));
        report["goals"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| g["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ordered(&["--json"]),
        [&bigger, &older, &later].map(Clone::clone)
    );
    assert_eq!(
        ordered(&["--oldest-first", "--json"]),
        [&older, &bigger, &later].map(Clone::clone)
    );
    let text = read(&[], "zh-TW");
    assert!(
        text.contains("等你核准")
            && text.contains("影響後續 2 項任務")
            && text.contains("最久已等候")
    );
    let text = read(&["--oldest-first"], "en");
    assert!(text.contains(&format!("aixlarity goal status {older}")));
    assert!(text.contains("Longest wait") && text.contains("Holds up 1 ticket"));
    assert_eq!(before, room.events("older"));
    assert!(!room
        .goal(&["list", "--oldest-first"])
        .output()
        .unwrap()
        .status
        .success());
}

#[test]
fn project_overview_keeps_older_questions_and_refreshes_their_summaries() {
    let room = Room::new("overview");
    let page = Page::open(&room, "project");
    page.call("goals/trust", json!({}));
    let ticket = |id: &str, script: &str, after: &[&str]| {
        json!({
            "id": id, "title": format!("private-title-{id}"),
            "instructions": format!("{script}write {id}.txt done"),
            "depends_on": after, "mandate": {"write": [format!("{id}.txt")]},
            "checks": [{"name": "done", "run": format!("grep -q done {id}.txt")}],
        })
    };
    // Both questions have the same cause. The final ticket waits for both,
    // so summing their individual effects would count that ticket twice.
    let file = room.plan(
        "older",
        json!([
            ticket("one", "ask private-tool private-action-one\n", &[]),
            ticket(
                "two",
                "ask private-tool private-action-two\nhang 30000\n",
                &[]
            ),
            ticket("next", "", &["one"]),
            ticket("last", "", &["next", "two"]),
        ]),
    );
    let made = page.call("goals/create", json!({"path": file}));
    let goal = made["goal"]["id"].as_str().unwrap();
    page.tell(goal, json!({"do": "mode", "mode": "running"}));
    page.wait_for(goal, "both questions", |v, _| {
        v["running"] == false && v["counts"]["blocked"] == 2
    });
    // Store::list orders journals by mtime. Avoid a tie with the new drafts
    // even on a filesystem with a coarse clock.
    fs::File::options()
        .write(true)
        .open(room.folder("older").unwrap().join("journal.jsonl"))
        .unwrap()
        .set_modified(std::time::SystemTime::now() - Duration::from_secs(30))
        .unwrap();

    // Match the complete allowed shape, including for drafts. A summary must
    // never acquire the instructions, question text, reason or call token.
    let summary = |v: &Value, needs: Value| {
        json!({
            "id": v["id"], "title": v["title"], "state": v["state"], "counts": v["counts"],
            "updated_at": v["updated_at"], "running": v["running"], "accepted": v["accepted"],
            "needs": needs,
        })
    };
    let mut drafts = Vec::new();
    for n in 0..5 {
        let file = room.plan(&format!("draft{n}"), json!([ticket("later", "", &[])]));
        let made = page.call("goals/create", json!({"path": file}));
        assert_eq!(made["goal"]["state"], "draft");
        drafts.push(summary(&made["goal"], json!([])));
    }
    let project = || page.call("projects/list", json!({}))["projects"][0].clone();
    let summaries = || page.call("goals/list", json!({"summary": true}));
    let check = |mut needs: Value| {
        let v = page.call("goals/view", json!({"goal": goal}))["goal"].clone();
        for (i, group) in needs.as_array_mut().unwrap().iter_mut().enumerate() {
            if group["kind"] == "approve" {
                let oldest = v["needs"][i]["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|item| item["since"].as_u64().unwrap())
                    .min()
                    .unwrap();
                assert!(oldest > 0);
                group["oldest_since"] = oldest.into();
            }
        }
        let mut row = summary(&v, needs.clone());
        if v["accepted"] != true {
            // All and only the started tickets are waiting, working or
            // integrated in this scenario; there have been no retries.
            let integrated = v["counts"]["integrated"].as_u64().unwrap();
            let updated = integrated
                + v["counts"]["working"].as_u64().unwrap()
                + v["counts"]["blocked"].as_u64().unwrap();
            row["unread"] = json!({"updated":updated,"problems":0,"recovered":0,"reviews":0,"integrated":integrated});
        }
        let p = project();
        assert_eq!(p["goals"], 6);
        assert_eq!(p["unreadable"], 0);
        assert_eq!(p["needs"], needs.as_array().unwrap().len());
        assert_eq!(p["running"], v["running"]);
        if v["accepted"] == true {
            assert_eq!(p["activity"], json!([]));
        } else {
            assert_eq!(p["activity"], json!([row]));
        }
        let list = summaries();
        assert_eq!(list.as_object().unwrap().len(), 1);
        let rows = list["goals"].as_array().unwrap();
        assert_eq!(rows.len(), 6);
        assert!(rows.contains(&row), "missing {row} in {list}");
        assert!(drafts.iter().all(|draft| rows.contains(draft)));
        for response in [p.to_string(), list.to_string()] {
            for marker in [
                "private-tool",
                "private-action",
                "private-title",
                "private-prompt",
            ] {
                assert!(!response.contains(marker));
            }
        }
        v
    };
    let waiting = check(json!([{"kind": "approve", "tickets": 2, "most_held_up": 2}]));
    assert_eq!(waiting["state"], "needs_you");
    let others = |id: &str| {
        let params = json!({"current": page.project, "skip": id});
        page.call("projects/list", params)["projects"][0].clone()
    };
    let omitted = others(goal);
    assert_eq!(omitted["goals"], 5);
    assert_eq!(omitted["needs"], 0);
    assert_eq!(omitted["activity"], json!([]));
    assert_eq!(omitted["unreadable"], 0);
    assert_eq!(others(&goal[..goal.len() - 1]), project());
    let list = summaries();
    assert_eq!(list["goals"][5]["id"], goal);
    assert_eq!(
        page.call("goals/list", json!({"compact": true}))["goals"],
        list["goals"]
    );
    // Old clients get exactly the same object. A phone can ask for the
    // host timestamp beside it, never inside the result or a single row.
    let params = json!({"summary": true});
    assert_eq!(
        page.try_call("goals/list", &params),
        json!({"result": list})
    );
    let call =
        json!({"project": page.project, "method": "goals/list", "params": params, "clock": true});
    let start = aixlarity_core::goals::journal::now_ms();
    let timed = page.post("/api/call", &call.to_string());
    let at = timed["at"].as_u64().unwrap();
    assert!((start..=aixlarity_core::goals::journal::now_ms()).contains(&at));
    assert_eq!(timed, json!({"result": list, "at": at}));
    let other = page.call("goals/list", json!({"summary": true, "skip": goal}));
    assert_eq!(
        other["goals"],
        json!(&list["goals"].as_array().unwrap()[..5])
    );
    let answer = |id: &str| {
        let items = waiting["needs"][0]["items"].as_array().unwrap();
        let item = items.iter().find(|item| item["ticket"] == id).unwrap();
        assert!(item["detail"].as_str().unwrap().contains("private-action"));
        page.tell(
            goal,
            json!({"do": "answer", "ticket": id, "call": item["call"], "allowed": false}),
        );
    };

    // Two idle snapshots with the same group count but different journals.
    // Neither list may retain the old group until the cache expires.
    answer("one");
    page.wait_for(goal, "only one remaining question", |v, _| {
        v["running"] == false && v["counts"]["integrated"] == 2
    });
    check(json!([{"kind": "approve", "tickets": 1, "most_held_up": 1}]));
    answer("two");
    page.wait_for(goal, "work resumed", |v, _| v["counts"]["working"] == 1);
    assert_eq!(check(json!([]))["running"], true);
    assert_eq!(others(goal)["running"], false);
    page.tell(goal, json!({"do": "say", "text": "say private-prompt"}));
    page.wait_for(goal, "ready to accept", |v, _| {
        v["running"] == false && v["state"] == "finished"
    });
    check(json!([{"kind": "accept", "tickets": 0, "most_held_up": 0}]));
    let reviewed = page.call("goals/diff", json!({"goal":goal}));
    page.call(
        "goals/accept",
        json!({"goal": goal, "revision":reviewed["revision"]}),
    );
    assert_eq!(check(json!([]))["accepted"], true);

    // A runner can acquire or lose the lock before writing a single event.
    // Reusing an unchanged journal's summary must still notice both edges.
    let draft = room.folder("draft1").unwrap();
    let lock = fs::File::options()
        .write(true)
        .open(draft.join("lock"))
        .unwrap();
    lock.try_lock().unwrap();
    fs::write(draft.join("owner"), "0").unwrap();
    assert_eq!(project()["running"], true);
    drop(lock);
    assert_eq!(project()["running"], false);

    // A parse error may quote the unreadable journal. Count this goal, but
    // never return the raw error or a previously cached draft in its place.
    let file = room.folder("draft0").unwrap().join("journal.jsonl");
    let original = fs::read(&file).unwrap();
    let bad = json!({"seq": 1, "at": 1, "event": {"type": "private-action"}});
    fs::write(&file, format!("{bad}\n")).unwrap();
    // Looking up the engine lock would clear a stale owner file. Skipping
    // the selected goal must happen before the lock or journal is opened.
    let owner = file.with_file_name("owner");
    fs::write(&owner, "0").unwrap();
    let without_bad = others(drafts[0]["id"].as_str().unwrap());
    assert_eq!(without_bad["unreadable"], 0);
    assert_eq!(without_bad["goals"], 5);
    assert!(owner.exists());
    assert_eq!(others(goal)["unreadable"], 1);
    let p = project();
    assert_eq!(p["goals"], 6);
    assert_eq!(p["unreadable"], 1);
    assert_eq!(p["activity"], json!([]));
    assert!(!p.to_string().contains("private-action"));
    let attention = room
        .goal(&["list", "--needs-you", "--json"])
        .output()
        .unwrap();
    assert!(attention.status.success());
    let attention: Value = serde_json::from_slice(&attention.stdout).unwrap();
    assert_eq!(
        attention,
        json!({"goals": [], "unreadable":[drafts[0]["id"]]})
    );
    let unreadable = json!({"id": drafts[0]["id"], "error": "Cannot read this goal"});
    for list in [
        summaries(),
        page.call("goals/list", json!({"compact": true})),
    ] {
        let rows = list["goals"].as_array().unwrap();
        assert_eq!(rows.len(), 6);
        assert!(rows.contains(&unreadable));
        assert!(!list.to_string().contains("private-action"));
    }
    fs::write(file, original).unwrap();
    assert_eq!(others(goal)["unreadable"], 0);
}

#[test]
fn project_activity_skips_only_the_selected_goal_even_after_forgetting_its_project() {
    let room = Room::new("across");
    let mut page = Page::open(&room, "project");
    let current = room.0.join("project");
    let other = room.0.join("second");
    fs::create_dir(&other).unwrap();
    page.call("goals/trust", json!({}));
    let waiting = |title: &str| {
        let plan = room.plan(
            title,
            json!([{
                "id": "a", "title": "private-title",
                "instructions": "ask private-tool private-action\nwrite a.txt ok",
                "mandate": {"write": ["a.txt"]},
                "checks": [{"name": "done", "run": "grep -q ok a.txt"}]
            }]),
        );
        let made = page.call("goals/create", json!({"path": plan}));
        let id = made["goal"]["id"].as_str().unwrap();
        page.tell(id, json!({"do": "mode", "mode": "running"}));
        page.wait_for(id, "an approval", |v, _| {
            v["running"] == false && v["counts"]["blocked"] == 1
        });
        id.to_owned()
    };
    let selected = waiting("focus");
    let remaining = waiting("remaining");
    let focus = room.folder("focus").unwrap();
    page.call("projects/begin", json!({"path": other}));
    page.project = Some(other.to_str().unwrap().to_string());
    page.call("goals/demo", json!({}));
    // Reproduce the same goal ID in a second workspace without running a
    // second engine. Only the project/goal pair identifies a selected row.
    let workspace = list(&room.0.join("home/.aixlarity/workspaces"))
        .into_iter()
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("second-")
        })
        .unwrap();
    let twin = workspace.join("goals").join(&selected);
    fs::create_dir(&twin).unwrap();
    fs::copy(focus.join("journal.jsonl"), twin.join("journal.jsonl")).unwrap();
    page.project = Some(current.to_str().unwrap().to_string());
    let projects = |params| page.call("projects/list", params)["projects"].clone();
    let params = json!({"current": current, "skip": selected});
    let all = projects(json!({}));
    assert_eq!(all[0]["path"], json!(other));
    assert_eq!(all[0]["activity"][0]["id"], selected);
    assert_eq!(all[1]["needs"], 2);
    assert_eq!(projects(json!({"skip": selected})), all);
    assert_eq!(projects(json!({"current": current})), all);
    let filtered = projects(params.clone());
    assert_eq!(filtered[0], all[0]);
    assert_eq!(filtered[1]["goals"], 1);
    assert_eq!(filtered[1]["needs"], 1);
    assert_eq!(filtered[1]["activity"][0]["id"], remaining);
    assert!(!filtered.to_string().contains("private-"));

    // A deep link to a goal can outlive its entry in Recent. Polling its
    // siblings must not put it back in every other window's project list.
    let forgotten = page.call("projects/forget", json!({"path": current}));
    assert_eq!(forgotten["projects"], json!([all[0]]));
    let linked = projects(params.clone());
    assert_eq!(linked, json!([filtered[1], all[0]]));
    assert_eq!(projects(json!({})), forgotten["projects"]);
    for invalid in [
        json!({"current": current}),
        json!({"current": "project", "skip": selected}),
        json!({"current": room.0.join("unknown"), "skip": selected}),
        json!({"current": current, "skip": &selected[..selected.len()-1]}),
        json!({"current": current, "skip": "unrelated"}),
        json!({"current": other, "skip": "unrelated"}),
    ] {
        assert_eq!(projects(invalid), forgotten["projects"]);
    }
    // The stale journal alone is insufficient if git now finds a different
    // repository in an ancestor of the original workspace.
    fs::rename(current.join(".git"), room.0.join(".git")).unwrap();
    assert_eq!(projects(params), forgotten["projects"]);
}

/// As when somebody clicks the icon of the app: it starts in no project at all.
#[test]
fn projects_are_chosen_on_the_page_and_stay_apart() {
    let room = Room::new("projects");
    let mut page = Page::open(&room, "home");
    assert_eq!(page.project, None);
    assert_eq!(page.call("projects/list", json!({}))["projects"], json!([]));

    // A folder of the user's that is no repository yet, and a copy of one that is.
    let plain = room.0.join("home/plain");
    fs::create_dir_all(&plain).unwrap();
    fs::write(plain.join("notes.txt"), "First\n").unwrap();
    let found = page.call("projects/open", json!({"path": plain}));
    assert_eq!(found["repository"], false);
    let begun = page.call("projects/begin", json!({"path": plain}));
    assert_eq!(begun["repository"], true);
    let from = format!("file://{}", room.0.join("project").display());
    let into = room.0.join("home/copies");
    let copy = page.call("projects/copy", json!({"from": from, "into": into}));
    assert_eq!(copy["path"], json!(into.join("project")));

    // Both have work of their own.
    let mut goals = Vec::new();
    for project in [&begun, &copy] {
        page.project = Some(project["path"].as_str().unwrap().to_string());
        assert_eq!(page.call("goals/trust", json!({}))["trusted"], true);
        let wish = json!({"text": "Say hello", "executor": "fake"});
        let made = page.call("goals/plan", wish);
        let goal = made["goal"]["id"].as_str().unwrap().to_string();
        page.wait_for(&goal, "a plan", |view, _| view["state"] == "draft");
        page.tell(&goal, json!({"do": "mode", "mode": "running"}));
        goals.push(goal);
    }
    for (project, goal) in [&begun, &copy].into_iter().zip(&goals) {
        page.project = Some(project["path"].as_str().unwrap().to_string());
        page.wait_for(goal, "the end", |view, _| view["state"] == "finished");
        let reviewed = page.call("goals/diff", json!({"goal":goal}));
        assert_eq!(
            page.call(
                "goals/accept",
                json!({"goal": goal, "revision":reviewed["revision"]})
            )["files"],
            1
        );
    }
    let of_the_other = page.try_call("goals/view", &json!({"goal": goals[0]}));
    assert!(of_the_other["error"].is_string(), "{of_the_other}");

    let list = page.call("projects/list", json!({}))["projects"].clone();
    let list: Vec<_> = list.as_array().unwrap().iter().collect();
    // The one opened last comes first.
    let names: Vec<_> = list.iter().map(|project| &project["name"]).collect();
    assert_eq!(names, ["project", "plain"]);
    assert!(list.iter().all(|project| project["goals"] == 1), "{list:?}");
    assert_eq!(room.file("README.md").as_deref(), Some("# Project\n"));

    // Started once more somewhere else, it opens the one that runs already.
    let (mut second, link) = start_page(&room, "project");
    assert!(second.wait().unwrap().success());
    page.enter(&link);
    assert_eq!(
        page.project,
        room.0.join("project").to_str().map(Into::into)
    );
}

#[test]
fn an_experiment_can_be_stopped_and_goes_on_where_it_was() {
    use aixlarity_core::locale::text as tr;
    let room = Room::new("measure");
    let lab = room.0.join("lab");
    for (path, text) in [("start/README.md", "# Start\n"), ("hidden/note", "x")] {
        let path = lab.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let ticket = |id: &str| {
        json!({"id": id, "title": id, "instructions": format!("write {id} yes"),
            "mandate": {"write": [id]}, "checks": [{"name": "there", "run": format!("test -f {id}")}]})
    };
    let plan = |total: f64| {
        let experiment = json!({
            "title": "Two files", "executor": "fake", "agents": [2], "rounds": 1,
            "run_usd": 1.0, "total_usd": total, "run_minutes": 1.0,
            "tasks": [{
                "id": "files", "title": "Two files", "project": "start", "hidden": "hidden",
                "wish": "Two files", "alone": "cost 0.4\nwrite a yes\nwrite b yes",
                "tickets": [ticket("a"), ticket("b")],
                "check": {"name": "fine", "run": "true"},
                "judge": [{"name": "a", "run": "grep -q yes a"}, {"name": "b", "run": "grep -q yes b"}],
            }],
        });
        fs::write(lab.join("try.json"), experiment.to_string()).unwrap();
    };
    let measure = |more: &[&str]| {
        let file = lab.join("try.json");
        let mut arguments = vec!["measure", file.to_str().unwrap()];
        arguments.extend(more);
        let output = room.goal(&arguments).output().unwrap();
        let text = |bytes| String::from_utf8_lossy(bytes).into_owned();
        (
            output.status.code(),
            text(&output.stdout),
            text(&output.stderr),
        )
    };

    // Nothing starts without a yes, and it says before what it may cost.
    plan(1.2);
    let (code, _, asked) = measure(&[]);
    assert_eq!(code, Some(3), "{asked}");
    assert!(
        asked.contains(tr("共 2 次，使用 fake", "2 runs with fake"))
            && asked.contains(tr("總預算 US$1.20", "$1.20 for all")),
        "{asked}"
    );
    assert!(!lab.join("results").exists());

    let (code, out, why) = measure(&["--yes"]);
    assert_eq!(code, Some(3), "{out}{why}");
    assert!(
        out.contains(tr("已完成，通過 2/2 項檢查", "done: 2 of 2 parts right"))
            && why.contains("total_usd")
    );

    plan(5.0);
    let (code, out, why) = measure(&["--yes"]);
    assert_eq!(code, Some(0), "{out}{why}");
    assert!(
        !out.contains(tr("第 1/2 次，files", "1 of 2: files"))
            && out.contains(tr("第 2/2 次，files", "2 of 2: files")),
        "that was done already: {out}"
    );
    let report = fs::read_to_string(lab.join("results/try/report.md")).unwrap();
    assert!(report.contains("| team-2 | 1 of 1 | 2 of 2 |"), "{report}");
    let (status, display, _) = measure(&["--report"]);
    assert_eq!(status, Some(0));
    assert!(
        display.contains(tr("| team-2 | 1/1 | 2/2 |", "| team-2 | 1 of 1 | 2 of 2 |")),
        "{display}"
    );
    assert_eq!(
        fs::read_to_string(lab.join("results/try/report.md")).unwrap(),
        report
    );
    assert!(list(&room.0.join("home/.aixlarity/measure")).is_empty());
}
