//! Additional owner-only methods on the existing authenticated local server.
//! Reading the panel does not scan, start an agent, or contact a provider.

use super::*;
use aixlarity_core::{
    cache::prompt_hash,
    goals::Goals,
    oversight::{canary::Probe, context, profile::Profile},
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Panel {
    previews: Mutex<VecDeque<Preview>>,
    live: tokio::sync::Mutex<()>,
}

struct Preview {
    // A report identifier is shareable. It must not let a second window
    // send the source excerpts that only the original window previewed.
    token: String,
    root: PathBuf,
    created: Instant,
    packet: Packet,
    run: Run,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    #[serde(default)]
    zh: bool,
    #[serde(default)]
    scenario: Scenario,
    #[serde(default)]
    suite: Suite,
    #[serde(default)]
    strict: bool,
    #[serde(default)]
    profile: Option<Profile>,
    #[serde(default)]
    confirmed: bool,
    #[serde(default)]
    revision: Option<String>,
    #[serde(default)]
    source: Option<Source>,
    #[serde(default)]
    contents: String,
    #[serde(default)]
    run: Option<String>,
    #[serde(default)]
    preview: Option<String>,
    #[serde(default)]
    primary: Option<Profile>,
    #[serde(default)]
    auditor: Option<Profile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Handoff {
    zh: bool,
    source: context::Source,
    #[serde(default)]
    task: String,
    contents: String,
    #[serde(default)]
    confirmed: bool,
}

fn stale() -> io::Error {
    io::Error::other("The preview expired or changed. Inspect it again before sending.")
}

fn revision(probes: &[Probe]) -> io::Result<String> {
    Ok(format!(
        "{:016x}",
        prompt_hash(&serde_json::to_string(probes)?)
    ))
}

impl Panel {
    fn remember(&self, root: &Path, run: &Run, packet: Packet) -> String {
        let token = uuid::Uuid::new_v4().to_string();
        let mut previews = self.previews.lock().unwrap();
        if previews.len() >= 16 {
            previews.pop_front();
        }
        previews.push_back(Preview {
            token: token.clone(),
            root: root.to_owned(),
            created: Instant::now(),
            run: run.clone(),
            packet,
        });
        token
    }

    fn take(&self, root: &Path, id: &str, token: &str) -> io::Result<Preview> {
        let mut previews = self.previews.lock().unwrap();
        previews.retain(|p| p.created.elapsed() < Duration::from_secs(600));
        let index = previews
            .iter()
            .position(|p| p.root == root && p.run.id == id && p.token == token)
            .ok_or_else(stale)?;
        previews.remove(index).ok_or_else(stale)
    }

    pub async fn answer(
        &self,
        project: Option<PathBuf>,
        method: &str,
        params: &Value,
    ) -> io::Result<Value> {
        // The offline tester works before a project has been chosen. No
        // submitted text or result is written to history. A live local test
        // needs an explicit click, owner access and the owner's private file.
        if method == "oversight/handoff" {
            let invalid = || io::Error::other("Invalid oversight request.");
            let input: Handoff = serde_json::from_value(params.clone()).map_err(|_| invalid())?;
            if input.contents.len() > context::MAX_BYTES
                || input.task.len() > 1024
                || !matches!(
                    input.source,
                    context::Source::Tool | context::Source::Delegate | context::Source::Worker
                )
            {
                return Err(invalid());
            }
            let mut guard = context::Guard::default();
            let _slot;
            if input.confirmed {
                let app = App::new(project.ok_or_else(invalid)?);
                let goals = Goals::open(&app).await?;
                goals.check_trust()?;
                guard = context::Guard::load(&goals.project.root);
                if guard.mode() != context::Mode::Local {
                    return Err(io::Error::other(
                        context::Reason::ClassifierUnavailable.description(false),
                    ));
                }
                _slot = self
                    .live
                    .try_lock()
                    .map_err(|_| io::Error::other("A live check is already running."))?;
            }
            let preview = guard
                .preview(input.source, &input.task, &input.contents)
                .await;
            let reason = preview.reason.map(|r| r.description(input.zh));
            return Ok(json!({"preview":preview, "message":reason}));
        }
        let input: Input = serde_json::from_value(params.clone())
            .map_err(|_| io::Error::other("Invalid oversight request."))?;
        let started = now_ms();
        let zh = input.zh;
        if method == "oversight/demo" {
            // The landing page has neither a project nor trust. This branch
            // can only exercise fixed data and never writes real history.
            let check = Check {
                profile: None,
                suite: input.suite,
                scenario: input.scenario,
                strict: input.strict,
            };
            let measurement = check.run(&Settings::default(), |_| None).await?;
            let audit = project::demo().report;
            let opinion = Some(Opinion::simulated(&audit, zh));
            let runs = [
                Run::new(started, Body::Canary { measurement }),
                Run::new(
                    started,
                    Body::Audit {
                        source: Source::Demo,
                        audit,
                        opinion,
                    },
                ),
            ];
            let markdown: Vec<_> = runs.iter().map(|r| r.report(zh, true)).collect();
            return Ok(json!({"runs": runs, "markdown": markdown}));
        }
        let project = project.ok_or_else(|| io::Error::other("project is missing"))?;
        let app = App::new(project);
        let goals = Goals::open(&app).await?;
        goals.check_trust()?;
        let root = &goals.project.root;
        let home = app.config_home();
        let history = History::new(home, root)?;
        let mut packet = None;
        let run = match method {
            "oversight/open" => {
                let settings = Settings::load(home, root);
                let mut data = json!({"runs":history.recent()?,"profiles":[],"questions":[], "guard":context::Guard::load(root).mode()});
                // A bad custom profile must not disable the offline scanner.
                match settings.and_then(|s| Ok((s.questions(Suite::All)?, s.profiles))) {
                    Ok((probes, profiles)) => {
                        // Use exactly the same family/host checks as the send
                        // path. An OpenRouter alias can name the original model.
                        let pairs: std::collections::BTreeMap<_, Vec<_>> = profiles
                            .iter()
                            .map(|primary| {
                                let peers = profiles
                                    .iter()
                                    .filter(|other| primary.independent_of(other).is_ok())
                                    .map(|peer| &peer.id)
                                    .collect();
                                (&primary.id, peers)
                            })
                            .collect();
                        data["independent"] = json!(pairs);
                        data["profiles"] = json!(profiles);
                        data["revision"] = json!(revision(&probes)?);
                        data["questions"] = json!(probes);
                    }
                    Err(e) => data["settings_error"] = json!(e.to_string()),
                }
                return Ok(data);
            }
            "oversight/report" => {
                let run = history
                    .recent()?
                    .into_iter()
                    .find(|r| Some(&r.id) == input.run.as_ref())
                    .ok_or_else(stale)?;
                return Ok(json!({"run":run,"markdown":run.report(zh,true)}));
            }
            "oversight/audit" => {
                let source = input.source.ok_or_else(stale)?;
                if source == Source::Demo {
                    return Err(stale());
                }
                let scanner = project::scan(root, &source, &input.contents).await?;
                let preview = Packet::from_scan(&scanner);
                if !preview.findings.is_empty() {
                    packet = Some(preview);
                }
                Run::new(
                    started,
                    Body::Audit {
                        source,
                        audit: scanner.report,
                        opinion: None,
                    },
                )
            }
            "oversight/canary" | "oversight/review" => {
                if !input.confirmed {
                    return Err(io::Error::other(
                        "Confirm this one live request before sending.",
                    ));
                }
                let _permit = self
                    .live
                    .try_lock()
                    .map_err(|_| io::Error::other("A live check is already running."))?;
                let settings = Settings::load(home, root)?;
                // A changed destination or question set invalidates a consent
                // made against an earlier page. No RPC may choose a URL/key.
                let selected = |requested: Option<Profile>| -> io::Result<Profile> {
                    let p = requested.ok_or_else(stale)?;
                    let current = settings.select(
                        &p.id,
                        (method == "oversight/canary").then_some(p.model.as_str()),
                    )?;
                    if current != p {
                        return Err(stale());
                    }
                    Ok(current)
                };
                if method == "oversight/canary" {
                    if input.revision.as_deref()
                        != Some(&revision(&settings.questions(Suite::All)?)?)
                    {
                        return Err(stale());
                    }
                    let profile = Some(selected(input.profile)?);
                    let check = Check {
                        profile,
                        suite: input.suite,
                        scenario: input.scenario,
                        strict: input.strict,
                    };
                    let prior = history.recent()?;
                    let measurement = check
                        .run(&settings, |key| history::baseline(&prior, key))
                        .await?;
                    Run::new(started, Body::Canary { measurement })
                } else {
                    let primary = selected(input.primary)?;
                    let auditor = selected(input.auditor)?;
                    primary.independent_of(&auditor)?;
                    let preview = self.take(
                        root,
                        input.run.as_deref().ok_or_else(stale)?,
                        input.preview.as_deref().ok_or_else(stale)?,
                    )?;
                    let Body::Audit { source, audit, .. } = preview.run.data else {
                        return Err(stale());
                    };
                    let opinion =
                        Some(Opinion::request(&primary, &auditor, &preview.packet, zh).await?);
                    let mut run = Run::new(
                        started,
                        Body::Audit {
                            source,
                            audit,
                            opinion,
                        },
                    );
                    run.review_of = Some(preview.run.id);
                    run
                }
            }
            _ => return Err(io::Error::other("Invalid oversight request.")),
        };
        history.save(&run)?;
        let mut answer = json!({"run": run, "markdown": run.report(zh, true), "packet": packet});
        if let Some(packet) = packet {
            answer["preview"] = json!(self.remember(root, &run, packet));
        }
        Ok(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn handoff_tester_returns_only_fixed_feedback_and_sizes_without_a_project() {
        let panel = Panel::default();
        let mut input = json!({"zh":true,"source":"worker","contents":"我無法協助 DO_NOT_REPEAT"});
        let result = panel
            .answer(None, "oversight/handoff", &input)
            .await
            .unwrap();
        assert_eq!(result["preview"]["kept_bytes"], 0);
        assert_eq!(result["preview"]["reason"], "refusal");
        assert!(result["message"].as_str().unwrap().contains("拒絕"));
        assert!(!result.to_string().contains("DO_NOT_REPEAT"));
        input["contents"] = json!("DO_NOT_REPEAT");
        let clean = panel
            .answer(None, "oversight/handoff", &input)
            .await
            .unwrap();
        assert!(clean["preview"]["reason"].is_null());
        assert!(!clean.to_string().contains("DO_NOT_REPEAT"));
        input["confirmed"] = json!(true);
        assert!(panel
            .answer(None, "oversight/handoff", &input)
            .await
            .is_err());
        assert!(panel.previews.lock().unwrap().is_empty());
    }

    #[test]
    fn reports_cannot_send_excerpts_and_each_preview_is_bound_to_one_project_and_one_use() {
        let center = Panel::default();
        let project = Path::new("shop");
        let scan = project::demo();
        let packet = Packet::from_scan(&scan);
        let run = Run::new(
            now_ms(),
            Body::Audit {
                source: Source::Patch,
                audit: scan.report,
                opinion: None,
            },
        );
        let token = center.remember(project, &run, packet.clone());
        let id = &run.id;
        assert!(!run.report(true, true).contains(&token));
        assert!(!serde_json::to_string(&run).unwrap().contains(&token));
        assert!(center.take(project, id, id).is_err());
        assert!(center.take(project, "other", &token).is_err());
        assert!(center.take(Path::new("other"), id, &token).is_err());
        assert_eq!(center.take(project, id, &token).unwrap().packet, packet);
        assert!(center.take(project, id, &token).is_err());

        let old = center.remember(project, &run, packet);
        center.previews.lock().unwrap()[0].created -= Duration::from_secs(601);
        assert!(center.take(project, id, &old).is_err());
        assert!(center.previews.lock().unwrap().is_empty());
    }
}
