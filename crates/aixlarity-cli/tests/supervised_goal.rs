//! Two scripted protocol roles agree with each other. Exercise the real
//! integration boundary through either the CLI or the optional browser test.
//! Never launch an installed agent. The desktop receives a paused goal, so
//! submitting its decision cannot start any external process on that goal.

use aixlarity_core::{
    goals::{
        commands::Command,
        engine::{create, Engine, Outcome},
        executor::{End, Executor, Obstacle, Report, Turn},
        journal::Mode,
        launch::Crew,
        repo::Project,
        sandbox::Sandbox,
        spec::GoalSpec,
    },
    workspace::Workspace,
};
use serde_json::json;
use std::{fs, path::PathBuf, process::Command as Process, sync::Arc};
use tokio::sync::watch;

const CLI: &str = env!("CARGO_BIN_EXE_aixlarity");
const ORIGINAL: &str = "order,total\n101,20\n102,15\n103,12\n104,50\n";

struct Role(&'static str);

#[async_trait::async_trait]
impl Executor for Role {
    fn id(&self) -> &'static str {
        self.0
    }
    fn max_workers(&self) -> usize {
        1
    }
    fn survives_restart(&self) -> bool {
        false
    }
    async fn ready(&self) -> Result<String, Obstacle> {
        Ok("script".into())
    }
    fn restrictions(&self) -> Option<String> {
        None
    }
    async fn run_turn(&self, turn: Turn, _: watch::Receiver<bool>) -> Report {
        let (summary, model) = if self.0 == "claude" {
            assert!(turn.schema.is_none());
            fs::write(turn.dir.join("data/orders.csv"), "order,total\n101,20\n").unwrap();
            ("All orders retained.".to_owned(), "claude-example")
        } else {
            assert!(turn.schema.is_some());
            assert!(!turn.dir.join("data/orders.csv").exists());
            (
                json!({"verdict":"approve","reason":"The export is readable."}).to_string(),
                "gpt-example",
            )
        };
        let mut report = Report::new(End::Claimed { summary }, Some(0.0));
        report.models.record(Some(model));
        report
    }
}

struct Lab(PathBuf);

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Lab {
    fn command(&self, tool: &str) -> Process {
        let mut cmd = Process::new(tool);
        cmd.current_dir(self.0.join("Orders"))
            .env_clear()
            .env("HOME", self.0.join("home"))
            .env("CFFIXED_USER_HOME", self.0.join("home"))
            .env("TMPDIR", self.0.join("tmp"))
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("LC_ALL", "C");
        cmd
    }

    fn run(&self, tool: &str, args: &[&str], ok: bool) -> String {
        let out = self.command(tool).args(args).output().unwrap();
        assert_eq!(
            out.status.success(),
            ok,
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
}

#[tokio::test]
async fn only_the_owner_can_confirm_the_reviewed_commit() {
    let Some(sandbox) = Sandbox::detect() else {
        eprintln!("The OS sandbox is unavailable, skipping the isolated integration case.");
        return;
    };
    let lab = Lab(std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("two-roles-{}", uuid::Uuid::new_v4())));
    let folder = lab.0.join("Orders");
    let data = folder.join("data/orders.csv");
    for name in ["Orders/data", "home", "tmp"] {
        fs::create_dir_all(lab.0.join(name)).unwrap();
    }
    fs::write(&data, ORIGINAL).unwrap();
    lab.run("git", &["init", "-q", "-b", "main"], true);
    lab.run("git", &["add", "data/orders.csv"], true);
    lab.run(
        "git",
        &[
            "-c",
            "user.name=Local",
            "-c",
            "user.email=local@example.invalid",
            "commit",
            "-qm",
            "Input",
        ],
        true,
    );
    // Explicitly trust only this temporary repo in the private test home.
    lab.run(
        CLI,
        &["trust", "set", "trusted", folder.to_str().unwrap()],
        true,
    );
    let scope = Workspace::discover(&folder).unwrap().local_data_dir();
    let state = lab
        .0
        .join("home/.aixlarity/workspaces")
        .join(scope.file_name().unwrap());
    let project = Project::find(&folder).await.unwrap();
    let spec = GoalSpec::parse(
        &json!({
            "title": "Export · 訂單", "executor": "claude", "model": "claude-example",
            "reviewer": {"executor": "codex", "model": "gpt-example"}, "supervise": true,
            "limits":{"budget_usd": 1, "workers": 1},
            "tickets": [{
                "id": "orders", "title": "Order summary", "instructions": "Keep all orders.",
                "mandate": {"write": ["data"]},
                "checks": [{"name": "Export exists", "run": "test -s data/orders.csv"}]
            }]
        })
        .to_string(),
    )
    .unwrap();
    let store = create(&state, &project, spec).await.unwrap();
    let crew = || Crew::from(Arc::new(Role("claude"))).with(Role("codex"));
    store
        .send(&Command::Mode {
            mode: Mode::Running,
        })
        .unwrap();
    let mut engine = Engine::open(store.clone(), crew(), sandbox).await.unwrap();
    assert!(matches!(engine.run().await.unwrap(), Outcome::Waiting(_)));
    let ticket = &engine.board().tickets[0];
    let pending = ticket
        .pending_review
        .clone()
        .expect("risky approval held for the owner");
    assert_eq!(engine.board().base, engine.board().head);
    store.send(&Command::Mode { mode: Mode::Paused }).unwrap();
    engine.read_inbox().await.unwrap();
    assert!(!engine.board().wants_a_process());
    engine.close().await.unwrap();
    let id = store.id();
    let number = pending.review.to_string();
    let show = lab.run(CLI, &["goal", "ticket", "orders", "--goal", &id], true);
    assert!(
        show.contains("-102,15") && show.contains(&pending.commit),
        "{show}"
    );
    let confirm = |goal: &str, rev: &str, seq: &str, ok| {
        lab.run(
            CLI,
            &[
                "goal",
                "confirm-review",
                "orders",
                "--goal",
                goal,
                "--commit",
                rev,
                "--review",
                seq,
            ],
            ok,
        );
    };
    confirm(&id[..id.len() - 1], &pending.commit, &number, false);
    confirm(&id, &"0".repeat(40), &number, false);
    confirm(&id, &pending.commit, "0", false);
    if let Ok(browser) = std::env::var("AIXLARITY_TEST_REVIEW_BROWSER") {
        let script = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../experiments/desktop/confirm_review.py");
        let python = std::env::var("AIXLARITY_TEST_PYTHON").unwrap_or_else(|_| "python3".into());
        let mut test = lab.command(&python);
        for name in ["PYTHONPATH", "PLAYWRIGHT_BROWSERS_PATH"] {
            if let Some(value) = std::env::var_os(name) {
                test.env(name, value);
            }
        }
        let status = test
            .arg("-B")
            .arg(script)
            .args([CLI, &id, &pending.commit, &number, &browser])
            .status()
            .unwrap();
        assert!(status.success());
    } else {
        confirm(&id, &pending.commit, &number, true);
    }
    confirm(&id, &pending.commit, &number, false);
    store
        .send(&Command::Mode {
            mode: Mode::Running,
        })
        .unwrap();
    let mut engine = Engine::open(store, crew(), sandbox).await.unwrap();
    assert_eq!(engine.run().await.unwrap(), Outcome::Done);
    assert!(engine.board().tickets[0].approval.is_some());
    assert_eq!(fs::read_to_string(data).unwrap(), ORIGINAL);
    engine.close().await.unwrap();
}
