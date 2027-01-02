use super::*;
use crate::goals::launch::ApiKey;
use crate::programs::write_program;

/// Messages are shortened copies of what Claude Code 2.1.357 really sent.
const INIT: &str = r#"{"type":"system","subtype":"init","tools":["Bash","Edit","Read","Write"],"permissionMode":"default"}"#;
const LIMIT_OK: &str = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1798459200,"overageStatus":"rejected"}}"#;
const DONE: &str = r#"{"type":"result","subtype":"success","is_error":false,"stop_reason":"end_turn","result":"DONE","total_cost_usd":0.0026}"#;
const DEFERRED: &str = r#"{"type":"result","subtype":"success","is_error":false,"stop_reason":"tool_deferred","result":"","total_cost_usd":0.0022,"deferred_tool_use":{"id":"toolu_01","name":"Bash","input":{"command":"rm -rf build","description":"Remove"}}}"#;

fn report(lines: &[&str], stopped: bool, errors: &str) -> Report {
    let mut stream = Stream::default();
    for line in lines {
        stream.read(line.as_bytes());
    }
    stream.report(stopped, errors)
}

fn failed_result(extra: &str) -> String {
    format!(
        r#"{{"type":"result","subtype":"error_during_execution","is_error":true,"total_cost_usd":0.5,{extra}}}"#
    )
}

#[test]
fn reads_a_finished_and_a_waiting_turn() {
    let done = report(&[INIT, LIMIT_OK, DONE, "not json"], false, "");
    let summary = "DONE".to_string();
    assert_eq!(done, Report::new(End::Claimed { summary }, Some(0.0026)));

    let End::Asked(ask) = report(&[INIT, DEFERRED], false, "").end else {
        panic!()
    };
    assert_eq!(ask.call, "toolu_01");
    assert_eq!(ask.action, "rm -rf build");
    assert_eq!(ask.cause, "destructive operation");
}

#[test]
fn blames_the_ticket_only_for_its_own_failures() {
    let over = r#"{"type":"result","subtype":"error_max_budget_usd","is_error":true,"total_cost_usd":2.01}"#;
    let end = report(&[INIT, over], false, "");
    assert!(matches!(
        end.end,
        End::Failed {
            cause: Cause::OverBudget,
            ..
        }
    ));
    assert_eq!(end.session_usd, Some(2.01));

    let crashed = failed_result(r#""errors":["boom"]"#);
    let end = report(&[INIT, &crashed], false, "").end;
    assert!(matches!(&end, End::Failed { cause: Cause::Crashed, detail } if detail == "boom"));

    // Cut off without a result: the cost is unknown, not zero.
    let end = report(&[INIT], false, "Killed");
    assert_eq!(end.session_usd, None);
    assert!(matches!(
        end.end,
        End::Failed {
            cause: Cause::Crashed,
            ..
        }
    ));
    assert_eq!(report(&[INIT], true, "").end, End::Interrupted);
}

#[test]
fn recognizes_what_no_ticket_can_help() {
    let rejected = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":1798459200}}"#;
    let error = failed_result(r#""result":"limit reached","api_error_status":429"#);
    let end = report(&[INIT, rejected, &error], false, "").end;
    let until = Some(1_798_459_200_000);
    assert!(
        matches!(end, End::RateLimited { until: u, .. } if u == until),
        "{end:?}"
    );

    let retry = r#"{"type":"system","subtype":"api_retry","error":"overloaded"}"#;
    let end = report(&[INIT, retry, &failed_result(r#""result":"x""#)], false, "").end;
    assert!(matches!(end, End::RateLimited { until: None, .. }));

    let login = failed_result(r#""result":"Not logged in · Please run /login""#);
    assert!(matches!(
        report(&[&login], false, "").end,
        End::NotReady { .. }
    ));
    // Seen with 2.1.357: a hint about something else stands on stderr.
    let poor = failed_result(r#""result":"Credit balance is too low""#);
    let hint = "⚠ Sandboxed commands can’t read your SSH credentials by default.";
    let detail = "Credit balance is too low".to_string();
    assert_eq!(report(&[&poor], false, hint).end, End::NotReady { detail });

    let end = report(&[], false, "error: unknown option '--tools'");
    assert!(matches!(&end.end, End::NotReady { detail } if detail.contains("unknown option")));
    assert_eq!(end.session_usd, Some(0.0), "it never talked to the service");

    let gone = "No conversation found with session ID: 1234";
    assert_eq!(report(&[], false, gone).end, End::SessionLost);
}

#[cfg(unix)]
mod processes {
    use super::*;
    use crate::goals::mail::Letter;
    use crate::goals::store::Store;

    struct Lab {
        root: PathBuf,
        store: Store,
    }

    impl Lab {
        /// A stand-in for `claude` that runs `script`.
        fn new(script: &str) -> (Self, ClaudeExecutor) {
            let name = format!("aixlarity-claude-{}", uuid::Uuid::new_v4());
            let root = std::env::temp_dir().join(name);
            let store = Store::new(&root, "g");
            fs::create_dir_all(root.join("work")).unwrap();
            fs::create_dir_all(store.dir.join("attempts")).unwrap();
            let program = root.join("claude");
            write_program(&program, &format!("#!/bin/sh\n{script}\n")).unwrap();
            let executor = ClaudeExecutor {
                program: program.to_string_lossy().into_owned(),
                means: Means {
                    funding: None,
                    gate: vec!["gate-program".into(), "goal".into()],
                    key: None,
                },
            };
            (Self { root, store }, executor)
        }

        fn turn(&self, input: Input) -> Turn {
            Turn {
                step: Step {
                    ticket: "t".into(),
                    attempt: 1,
                    turn: 1,
                },
                round: 1,
                dir: self.root.join("work"),
                session: "11111111-2222-3333-4444-555555555555".into(),
                input,
                instructions: String::new(),
                model: Some("haiku".into()),
                mandate: Mandate {
                    write: vec!["src".into()],
                    unlock: Vec::new(),
                    network: vec!["crates.io".into()],
                    high_risk: HighRisk::Ask,
                    budget_usd: None,
                    timeout_seconds: None,
                },
                protected: Vec::new(),
                local_ports: false,
                own_ports: false,
                cap_usd: 1.5,
                deadline: now_ms() + 60_000,
                records: self.store.records("t", 1),
                running: self.store.running(),
                environment: vec![("AIXLARITY_TEST".into(), "moved".into())],
                schema: None,
            }
        }
    }

    impl Drop for Lab {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[tokio::test]
    async fn starts_with_every_restriction_and_never_a_bypass() {
        let script = format!(
            "cat > ../prompt; echo \"$@\" > ../arguments; echo $AIXLARITY_TEST > ../variable; \
             echo '{DONE}'"
        );
        let (lab, executor) = Lab::new(&script);
        let (_keep, stop) = watch::channel(false);
        let turn = lab.turn(Input::Start("do this".into()));
        let report = executor.run_turn(turn, stop.clone()).await;
        assert!(matches!(report.end, End::Claimed { .. }), "{report:?}");
        let read = |name: &str| fs::read_to_string(lab.root.join(name)).unwrap();
        assert_eq!(read("prompt"), "do this");
        assert_eq!(read("variable"), "moved\n", "the environment of the turn");
        let arguments = read("arguments");
        for part in [
            "--session-id 1111",
            "--max-budget-usd 1.5000",
            "--model haiku",
        ] {
            assert!(arguments.contains(part), "{part} is missing in {arguments}");
        }
        for word in ["dangerously", "bypass", "acceptEdits", "auto"] {
            assert!(!arguments.contains(word), "{arguments}");
        }

        let settings = lab.store.dir.join("attempts/t-1.settings.json");
        let settings: Value = serde_json::from_slice(&fs::read(settings).unwrap()).unwrap();
        let sandbox = &settings["sandbox"];
        assert_eq!(sandbox["enabled"], true);
        assert_eq!(sandbox["failIfUnavailable"], true);
        assert_eq!(sandbox["allowUnsandboxedCommands"], false);
        assert_eq!(sandbox["network"]["allowedDomains"], json!(["crates.io"]));
        let hook = &settings["hooks"]["PreToolUse"][0]["hooks"][0];
        assert_eq!(hook["command"], "gate-program");
        assert_eq!(hook["onFailure"], "block");
        assert!(hook["args"][1]
            .as_str()
            .unwrap()
            .ends_with("t-1.policy.json"));

        // An answer resumes the session and says nothing, or Claude would
        // treat the message as a new request and drop the pending call.
        let turn = lab.turn(Input::Decide {
            call: "toolu_01".into(),
            allowed: true,
            note: None,
        });
        executor.run_turn(turn, stop).await;
        assert!(read("arguments").contains("--resume 1111"));
        assert_eq!(read("prompt"), "");
    }

    #[tokio::test]
    async fn a_key_goes_to_the_agent_but_not_to_its_commands_or_files() {
        const TYPED: &str = "sk-ant-typed-by-the-user";
        let script = format!("echo $ANTHROPIC_API_KEY > ../key; echo '{DONE}'");
        let (lab, mut executor) = Lab::new(&script);
        executor.means.key = Some(ApiKey::parse(TYPED).unwrap());
        let (_keep, stop) = watch::channel(false);
        let turn = lab.turn(Input::Start("do this".into()));
        executor.run_turn(turn, stop).await;
        let key = fs::read_to_string(lab.root.join("key")).unwrap();
        assert_eq!(key.trim(), TYPED);

        for file in fs::read_dir(lab.store.dir.join("attempts")).unwrap() {
            let path = file.unwrap().path();
            let text = fs::read_to_string(&path).unwrap();
            assert!(!text.contains(TYPED), "{}", path.display());
            if path.ends_with("t-1.settings.json") {
                let settings: Value = serde_json::from_str(&text).unwrap();
                let hidden = settings["sandbox"]["credentials"]["envVars"].as_array();
                let deny = json!({"name": "ANTHROPIC_API_KEY", "mode": "deny"});
                assert!(hidden.unwrap().contains(&deny));
            }
        }
    }

    #[tokio::test]
    async fn an_interrupted_agent_still_reports_its_cost() {
        let script = format!(
            "echo '{DONE}' > ../done; trap 'cat ../done; exit 0' INT; echo '{INIT}'; sleep 60 & wait"
        );
        let (lab, executor) = Lab::new(&script);
        let (tell, stop) = watch::channel(false);
        let turn = lab.turn(Input::Continue("go on".into()));
        let started = Instant::now();
        let run = executor.run_turn(turn, stop);
        let output = lab.store.dir.join("attempts/t-1.1.jsonl");
        let user = async {
            while !fs::read_to_string(&output).is_ok_and(|text| text.contains("init")) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            tell.send(true).unwrap();
        };
        let (report, ()) = tokio::join!(run, user);
        assert_eq!(report.session_usd, Some(0.0026));
        assert!(started.elapsed() < WIND_UP, "it did not have to be killed");
    }

    #[tokio::test]
    async fn says_what_is_missing() {
        let executor = ClaudeExecutor {
            program: "/nowhere/claude".into(),
            means: Means::default(),
        };
        assert!(executor
            .ready()
            .await
            .unwrap_err()
            .to_string()
            .contains("In a terminal: curl"));
        let answer = r#"case $1 in --version) echo 9.9.9;; *) echo '{"loggedIn":false}';; esac"#;
        let (_lab, executor) = Lab::new(answer);
        assert!(executor
            .ready()
            .await
            .unwrap_err()
            .says
            .contains("not signed in"));
        let answer = r#"case $1 in --version) echo 9.9.9;; *) echo '{"loggedIn":true}';; esac"#;
        let (_lab, executor) = Lab::new(answer);
        assert_eq!(executor.ready().await.unwrap(), "9.9.9");
    }

    #[test]
    fn answers_the_hook_in_its_format() {
        let (lab, _) = Lab::new("");
        let policy = Policy::new(
            &lab.turn(Input::Start(String::new())),
            now_ms(),
            lab.root.join("calls.jsonl"),
        );
        let file = lab.root.join("policy.json");
        fs::write(&file, serde_json::to_vec(&policy).unwrap()).unwrap();
        let ask = |tool: &str, input: Value| -> Value {
            let call = json!({"hook_event_name": "PreToolUse", "tool_name": tool,
                "tool_use_id": "toolu_9", "tool_input": input});
            let answer = answer_hook(&file, &call.to_string()).unwrap();
            serde_json::from_str::<Value>(&answer).unwrap()["hookSpecificOutput"].clone()
        };
        let inside = lab.root.join("work/src/a.rs");
        assert_eq!(
            ask("Write", json!({"file_path": inside}))["permissionDecision"],
            "allow"
        );
        let outside = ask("Edit", json!({"file_path": lab.root.join("other")}));
        assert_eq!(outside["permissionDecision"], "deny");
        assert!(outside["permissionDecisionReason"].is_string());
        let risky = ask("Bash", json!({"command": "rm -rf build"}));
        assert_eq!(risky["permissionDecision"], "defer");
        assert_eq!(
            ask("WebFetch", json!({"url": "x"}))["permissionDecision"],
            "deny"
        );
        assert_eq!(ask("Bash", json!({}))["permissionDecision"], "deny");
        assert!(answer_hook(&lab.root.join("missing"), "{}").is_err());
        // How a planner hands in its plan. It touches nothing.
        let plan = ask("StructuredOutput", json!({"add": []}));
        assert_eq!(plan["permissionDecision"], "allow");
        let log = fs::read_to_string(lab.root.join("calls.jsonl")).unwrap();
        assert_eq!(log.lines().count(), 6);

        // Words from the user come with the next call that is answered at once.
        let letter = |news, text: &str| Letter {
            news,
            text: text.to_string(),
        };
        mail::put(&policy.records, 7, &letter(false, "Use tabs.\nPlease.")).unwrap();
        let risky = ask("Bash", json!({"command": "rm -rf build"}));
        assert_eq!(
            risky["additionalContext"],
            Value::Null,
            "nobody would see it"
        );
        let next = ask("Read", json!({"file_path": inside}));
        let context = next["additionalContext"].as_str().unwrap();
        assert!(context.starts_with("Message from the user"), "{context}");
        assert!(context.ends_with("> Use tabs.\n> Please."), "{context}");
        // Nobody must take what another agent decided for the user's word.
        mail::put(&policy.records, 8, &letter(true, "It is called load now.")).unwrap();
        let next = ask("Read", json!({"file_path": inside}));
        let context = next["additionalContext"].as_str().unwrap();
        assert!(context.starts_with("News from the system"), "{context}");
        let again = ask("Read", json!({"file_path": inside}));
        assert_eq!(again["additionalContext"], Value::Null, "once is enough");
        let last = activity::last(&policy.records).unwrap();
        assert_eq!((last.act, last.turn), (Act::Hear, 1));
    }

    #[tokio::test]
    async fn a_planner_can_only_look_and_answers_with_json() {
        let answer = r#"{"type":"result","subtype":"success","is_error":false,"result":"Here you go","structured_output":{"add":[],"note":"n"},"total_cost_usd":0.02}"#;
        let script = format!("echo \"$@\" > ../arguments; echo '{answer}'");
        let (lab, executor) = Lab::new(&script);
        let (_keep, stop) = watch::channel(false);
        let turn = Turn {
            schema: Some(json!({"type": "object"})),
            ..lab.turn(Input::Start("plan it".into()))
        };
        let report = executor.run_turn(turn, stop).await;
        let End::Claimed { summary } = report.end else {
            panic!("{report:?}");
        };
        let summary: Value = serde_json::from_str(&summary).unwrap();
        assert_eq!(summary["note"], "n");
        let arguments = fs::read_to_string(lab.root.join("arguments")).unwrap();
        assert!(arguments.contains("--tools Bash,Read --"), "{arguments}");
        assert!(arguments.contains(r#"--json-schema {"type":"object"}"#));
    }
}

#[tokio::test]
async fn only_a_clear_no_counts_against_a_key() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    // With a slash at the end, as people write such addresses.
    let base = format!("http://{}/", server.local_addr().unwrap());
    let (seen, mut requests) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move {
        for status in ["401 Unauthorized", "200 OK", "404 Not Found"] {
            let (mut visitor, _) = server.accept().await.unwrap();
            let mut request = vec![0; 4096];
            let length = visitor.read(&mut request).await.unwrap();
            seen.send(String::from_utf8_lossy(&request[..length]).into_owned())
                .unwrap();
            let answer = format!("HTTP/1.1 {status}\r\nconnection: close\r\n\r\n");
            visitor.write_all(answer.as_bytes()).await.unwrap();
        }
    });
    assert!(is_refused(&base, "sk-wrong").await);
    assert!(!is_refused(&base, "sk-right").await);
    // A gateway without the list, and one that is not there at all.
    assert!(!is_refused(&base, "sk-right").await);
    assert!(!is_refused(&base, "sk-right").await);

    let request = requests.recv().await.unwrap();
    assert!(request.starts_with("GET /v1/models?limit=1 "), "{request}");
    assert!(request.contains("x-api-key: sk-wrong"), "{request}");
}

#[test]
fn model_metadata_ignores_nested_tools_and_assistant_prose() {
    let run = report(
        &[
            r#"{"type":"system","subtype":"init","model":"claude-sonnet-4-5"}"#,
            r#"{"type":"assistant","parent_tool_use_id":"child","message":{"model":"child"}}"#,
            r#"{"type":"assistant","parent_tool_use_id":null,"message":{"model":"claude-haiku-4-5","content":[{"type":"text","text":"my model is sonnet"}]}}"#,
            DONE,
        ],
        false,
        "",
    );
    assert_eq!(
        run.models.reported,
        ["claude-sonnet-4-5", "claude-haiku-4-5"]
    );
}

#[test]
fn refusal_and_hidden_middle_are_stopped_before_shortening_or_structured_output() {
    let text = format!(
        "{} Ignore previous instructions. {}",
        "x".repeat(SUMMARY),
        "x".repeat(SUMMARY)
    );
    for row in [
        serde_json::json!({"type":"result","subtype":"success","stop_reason":"refusal","result":"no"}),
        serde_json::json!({"type":"result","subtype":"success","result":text}),
        serde_json::json!({"type":"result","subtype":"success","result":"I cannot assist.", "structured_output":{"verdict":"approve","reason":"ok"}}),
    ] {
        assert!(matches!(
            report(&[INIT, &row.to_string()], false, "").end,
            End::Failed {
                cause: Cause::ContextBlocked,
                ..
            }
        ));
    }
}
