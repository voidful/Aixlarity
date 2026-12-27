//! Test the binary in two languages without changing the test runner's locale.
//! Names deliberately collide with status messages. Only the surrounding labels
//! may change. No command here can start an executor or contact a model.
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use uuid::Uuid;

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        let home = Self(std::env::temp_dir().join(format!("aix-i18n-{}", Uuid::new_v4())));
        let config = home.0.join(".aixlarity");
        fs::create_dir_all(&config).unwrap();
        fs::create_dir(home.0.join("project")).unwrap();
        fs::write(config.join("active-provider.txt"), "trusted\n").unwrap();
        fs::write(
            config.join("providers.conf"),
            r#"[provider "trusted"]
family = "openai"
api_base = "https://test.invalid"
label = "ran out of time"
best_for = "read-only"
model = "untrusted"
"#,
        )
        .unwrap();
        home
    }

    fn run(&self, language: &str, args: &[&str]) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_aixlarity"));
        cmd.env_clear()
            .current_dir(self.0.join("project"))
            .env("HOME", &self.0)
            .env("USERPROFILE", &self.0)
            .env("AIXLARITY_LANG", language)
            .env("LC_ALL", if language == "en" { "zh_TW.UTF-8" } else { "C" })
            .env("NO_COLOR", "1");
        for name in ["PATH", "SystemRoot", "TEMP", "TMP", "TMPDIR"] {
            if let Some(value) = std::env::var_os(name) {
                cmd.env(name, value);
            }
        }
        cmd.args(args).output().unwrap()
    }

    fn stdout(&self, lang: &str, args: &[&str]) -> String {
        let out = self.run(lang, args);
        assert!(out.status.success(), "{args:?} {out:?}");
        assert!(out.stderr.is_empty(), "{args:?} {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn switching_an_untrusted_workspace_explains_the_refusal_without_falling_back() {
    let home = Home::new();
    let args = ["providers", "use", "engine-openai-codex"];
    for (language, text) in [
        ("zh-TW", "尚未信任這個工作區，無法在這裡切換服務商。"),
        (
            "en",
            "workspace-scoped provider switching is blocked for untrusted workspaces",
        ),
    ] {
        let result = home.run(language, &args);
        let error = String::from_utf8(result.stderr).unwrap();
        assert!(!result.status.success());
        assert!(error.contains(text), "{error}");
        assert!(!home
            .0
            .join("project/.aixlarity/active-provider.txt")
            .exists());
        assert_eq!(
            fs::read_to_string(home.0.join(".aixlarity/active-provider.txt")).unwrap(),
            "trusted\n"
        );
    }
}

#[test]
fn invalid_goal_files_help_the_reader_but_keep_the_wire_error_intact() {
    let home = Home::new();
    let project = home.0.join("project");
    fs::write(
        project.join("錯誤.json"),
        "{\n  \"title\": \"商品📍\",\n  \"tickets\": false\n}",
    )
    .unwrap();
    fs::write(project.join("位元組.json"), [0xff, 0xfe]).unwrap();
    // Exercise the file reader, past the earlier Git and trust checks.
    for args in [
        &["init", "-q"][..],
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=local@example.invalid",
            "commit",
            "-qm",
            "empty",
            "--allow-empty",
        ],
    ] {
        let result = Command::new("git")
            .args(args)
            .current_dir(&project)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", home.0.join("no-global-config"))
            .env("HOME", &home.0)
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
    }
    // Only the empty temporary test folder is trusted. None of these inputs
    // parses as a goal, so no executor or paid model can run.
    home.stdout("en", &["trust", "set", "trusted"]);
    for (name, expected) in [
        ("找不到的檔案.json", "找不到「找不到的檔案.json」"),
        ("位元組.json", "不是有效的 UTF-8 文字檔"),
        ("錯誤.json", "這裡需要陣列，目前填的是布林值 false。"),
    ] {
        let args = ["goal", "run", name];
        let tw = home.run("zh-TW", &args);
        let en = home.run("en", &args);
        assert!(!tw.status.success() && !en.status.success());
        let message = String::from_utf8(tw.stderr).unwrap();
        assert!(
            message.starts_with("錯誤：") && message.contains(expected),
            "{message}"
        );
        if name == "錯誤.json" {
            assert!(message.contains("JSON 第 3 行"), "{message}");
        }
        for style in ["--json", "--jsonl"] {
            let args = [style, "goal", "run", name];
            let machine = home.run("zh-TW", &args);
            assert!(
                !machine.status.success() && machine.stderr.is_empty(),
                "{machine:?}"
            );
            assert_eq!(machine.stdout, home.run("en", &args).stdout);
            let payload: serde_json::Value = serde_json::from_slice(&machine.stdout).unwrap();
            assert_eq!(
                format!("error: {}", payload["error"].as_str().unwrap()),
                String::from_utf8_lossy(&en.stderr).trim_end()
            );
        }
    }
}

#[test]
fn changing_locale_preserves_machine_output_prompts_and_raw_names() {
    let home = Home::new();
    let args = ["providers", "show", "trusted"];
    let tw = home.stdout("zh-Hant-TW", &args);
    assert!(
        tw.contains("識別碼：trusted")
            && tw.contains("名稱：ran out of time")
            && tw.contains("模型：untrusted"),
        "{tw}"
    );
    let en = home.stdout("en", &args);
    assert!(
        en.contains("ran out of time") && !en.contains("服務商"),
        "{en}"
    );
    for args in [
        &["--json", "overview"][..],
        &["--json", "providers", "list"],
        &["--json", "providers", "show", "trusted"],
        &["--json", "trust", "status"],
        &["--json", "checkpoints", "list"],
        &["--json", "sessions", "list"],
        &[
            "--json",
            "exec",
            "--plan",
            "--no-session",
            "--no-prompt",
            "--sandbox",
            "read-only",
            "destructive operation",
        ],
        &[
            "--jsonl",
            "exec",
            "--plan",
            "--no-session",
            "--no-prompt",
            "--sandbox",
            "read-only",
            "destructive operation",
        ],
    ] {
        let tw = home.stdout("zh-TW", args);
        assert_eq!(tw, home.stdout("en", args), "{args:?}");
        assert!(!tw.trim().is_empty());
        for line in tw.lines() {
            serde_json::from_str::<serde_json::Value>(line).unwrap();
        }
        if args[1] == "exec" {
            assert!(
                tw.contains("destructive operation") && tw.contains("read-only"),
                "{tw}"
            );
        }
    }
}

#[test]
fn a_saved_plan_stays_the_same_after_reading_it_in_another_language() {
    let home = Home::new();
    let preview = home.stdout(
        "zh_TW.UTF-8",
        &[
            "exec",
            "--plan",
            "--sandbox",
            "read-only",
            "destructive operation",
        ],
    );
    assert!(
        preview.contains("沙箱：唯讀（read-only）") && preview.contains("destructive operation"),
        "{preview}"
    );
    let list = ["--json", "sessions", "list"];
    let before = home.stdout("en", &list);
    let data: serde_json::Value = serde_json::from_str(&before).unwrap();
    let session = &data["sessions"][0];
    assert_eq!(session["latest_summary"], "destructive operation");
    let id = session["id"].as_str().unwrap();
    let show = ["--json", "sessions", "show", id];
    let original = home.stdout("en", &show);
    let path = home.0.join(".aixlarity").join("sessions").join(id);
    let turn = path.join("turns").join("0001.txt");
    let bytes = fs::read(&turn).unwrap();
    assert!(home
        .stdout("zh-TW", &["sessions", "list"])
        .contains("destructive operation"));
    assert_eq!(home.stdout("zh-TW", &show), original);
    assert_eq!(home.stdout("zh-TW", &list), before);
    assert_eq!(fs::read(turn).unwrap(), bytes);
}

#[test]
fn warnings_keep_the_field_name_and_an_invalid_sandbox_fails_closed() {
    let home = Home::new();
    fs::write(home.0.join(".aixlarity/providers.conf"), "[provider \"missing\"]\nfamily = \"openai\"\n[provider \"unknown\"]\nfamily = \"missing\"\n").unwrap();
    let out = home.run("zh-TW", &["providers", "list"]);
    let warning = String::from_utf8(out.stderr).unwrap();
    assert!(
        warning.contains("未填寫 api_base")
            && warning.contains("未填寫 family")
            && warning.contains("「unknown」"),
        "{warning}"
    );
    let out = home.run("zh-TW", &["exec", "--plan", "--sandbox", "唯讀", "test"]);
    let error = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(
        error.contains("唯讀") && error.contains("read-only") && error.contains("錯誤："),
        "{error}"
    );
    assert!(out.stdout.is_empty());
}
