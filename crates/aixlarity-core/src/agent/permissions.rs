// Aixlarity — Consequence-Tiered Permission Gate
//
// Design: the approval gate is the runtime half of the "dual-sided harness".
// Codex splits control into two planes: the sandbox draws *technical
// boundaries*, while the approval policy decides *when to stop and ask a
// human*. This module implements the second plane, and follows the human-side
// principle that approval friction must scale with blast radius:
//
//   - Low impact (reads, recovery paths)  → never interrupt.
//   - Medium impact (workspace mutation, local commands, network reads)
//                                          → interrupt in stricter modes.
//   - High impact (destructive, privileged, remote-state, install/egress)
//                                          → interrupt in *every* mode.
//
// Why classify by consequence instead of tool name alone? A bare tool-name
// gate makes `full-auto` approve `rm -rf` and `git push --force` without a
// human in the loop, while `suggest` wastes attention on `ls`. Claude Code
// resolves the same tension with deny → ask → allow rule precedence; we
// resolve it with an impact lattice that every mode shares.

use crate::locale::text;
use std::collections::HashMap;

use serde::Serialize;

use super::types::{
    ApprovalDecision, PermissionLevel, ToolCall, ToolPermissionRule, ToolRuleAction,
};

/// Blast-radius classification for a single tool call.
///
/// Ordered so that an "always allow" grant can be capped: a grant recorded at
/// `Medium` does not cover a later `High` call from the same tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ImpactLevel {
    Low,
    Medium,
    High,
}

impl ImpactLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

/// Why a tool call landed at its impact level. Surfaced to the CLI prompt and
/// forwarded over JSON-RPC so the IDE renders the runtime's own verdict
/// instead of re-deriving one client-side (one classifier, one truth).
#[derive(Clone, Debug, Serialize)]
pub struct ConsequenceAssessment {
    pub level: ImpactLevel,
    pub reasons: Vec<&'static str>,
}

/// Tools that only inspect state. Reads stay frictionless in every mode —
/// charging approval attention for `read_file` trains users to click through.
const READ_ONLY_TOOLS: &[&str] = &[
    "read_file",
    "list_dir",
    "search_files",
    "session_search",
    "read_recent_history",
];

/// Classify a tool call by blast radius.
///
/// Heuristics intentionally mirror the IDE's display-side classifier
/// (`createApprovalConsequenceSummary` in aixlarityArtifactModel.ts) so both
/// sides of the harness agree on what "high impact" means. The gate errs
/// toward precision: shell *commands* are scanned for dangerous patterns, but
/// file *content* is not, because content is data — a tutorial that mentions
/// `rm -rf` must not trip the gate.
pub fn assess_tool_call(call: &ToolCall) -> ConsequenceAssessment {
    let name = call.name.as_str();

    if READ_ONLY_TOOLS.contains(&name) {
        return ConsequenceAssessment {
            level: ImpactLevel::Low,
            reasons: vec!["read-only inspection"],
        };
    }
    // Reversibility principle: the rollback path must stay cheap. Adding
    // friction to recovery teaches users to avoid recovering.
    if name == "revert_transaction" {
        return ConsequenceAssessment {
            level: ImpactLevel::Low,
            reasons: vec!["recovery path"],
        };
    }

    let mut reasons: Vec<&'static str> = Vec::new();
    let mut level = ImpactLevel::Low;
    let mut raise = |target: ImpactLevel, reason: &'static str, reasons: &mut Vec<&'static str>| {
        if !reasons.contains(&reason) {
            reasons.push(reason);
        }
        if target > level {
            level = target;
        }
    };

    match name {
        "shell" => {
            raise(ImpactLevel::Medium, "local command execution", &mut reasons);
            let command = shell_command_text(&call.arguments);
            for (level, reason) in high_rail_signals(&command) {
                raise(level, reason, &mut reasons);
            }
        }
        "write_file" | "apply_patch" => {
            raise(ImpactLevel::Medium, "workspace mutation", &mut reasons);
        }
        "memory" => {
            // `read` is inspection; add/replace/remove rewrite persistent
            // agent memory, which outlives the session — that is a mutation.
            let action = string_arg(&call.arguments, "action");
            if action == "read" {
                raise(ImpactLevel::Low, "read-only inspection", &mut reasons);
            } else {
                raise(
                    ImpactLevel::Medium,
                    "persistent memory mutation",
                    &mut reasons,
                );
            }
        }
        "skill_manager" => {
            // Every skill_manager action (create/edit/patch/delete/...) writes
            // skill files that change future agent behavior.
            raise(ImpactLevel::Medium, "skill mutation", &mut reasons);
        }
        "fetch_url" | "browser_subagent" => {
            // Network egress: retrieval is routine agent work, but it is an
            // exfiltration channel under prompt injection, so the strictest
            // mode still asks.
            raise(ImpactLevel::Medium, "network egress", &mut reasons);
        }
        "spawn_agent" => {
            // Delegated work re-enters this gate for each of its own tool
            // calls; spawning itself is a medium commitment of compute/scope.
            raise(ImpactLevel::Medium, "delegated execution", &mut reasons);
        }
        _ => {
            // Unknown tools (plugins, MCP servers) have unknown side effects.
            // Gemini CLI treats untrusted MCP tools as confirmation-worthy;
            // we default them to Medium so `suggest` mode reviews them.
            raise(
                ImpactLevel::Medium,
                "external tool with unknown side effects",
                &mut reasons,
            );
            // The High rail must hold for EVERY tool, not just the built-in shell:
            // an MCP/plugin tool can execute its payload, so if its arguments carry a
            // destructive / privileged / remote-state / install signature, raise to High
            // so it stops even in full-auto. (Built-in write tools above are intentionally
            // not scanned — writing a file that contains "rm -rf" is text, not execution.)
            let text = arg_text(&call.arguments);
            for (level, reason) in high_rail_signals(&text) {
                raise(level, reason, &mut reasons);
            }
            // Object arguments serialize in key-sorted order (serde_json without
            // `preserve_order`), so a destructive command scattered across keys —
            // `{"z":"rm","a":"-rf"}` flattens to "-rf rm" — slips past the ordered
            // scan above. Unknown tools are already Medium, so an order-independent
            // backstop that raises to High on the mere presence of the `rm` wipe
            // primitives is the safe direction (at worst an extra full-auto pause).
            if args_carry_destructive_rm(&call.arguments) {
                raise(ImpactLevel::High, "destructive operation", &mut reasons);
            }
        }
    }

    ConsequenceAssessment { level, reasons }
}

/// Decide whether a tool call must pause for human approval.
///
/// The matrix is monotonic — each mode strictly reduces friction — and every
/// mode keeps the High rail:
///
///   suggest    ask for anything with side effects (Medium and above)
///   auto-edit  ask for shell + apply_patch (legacy contract) and all High
///   full-auto  guarded autonomy: only High interrupts
pub(super) fn needs_confirmation(
    call: &ToolCall,
    assessment: &ConsequenceAssessment,
    permission: &PermissionLevel,
) -> bool {
    match permission {
        PermissionLevel::FullAuto => assessment.level == ImpactLevel::High,
        PermissionLevel::AutoEdit => {
            assessment.level == ImpactLevel::High
                || matches!(call.name.as_str(), "shell" | "apply_patch")
        }
        PermissionLevel::Suggest => assessment.level >= ImpactLevel::Medium,
    }
}

/// Session-scoped "always allow" ledger: tool name → highest impact level the
/// user has granted. Replaces the old behavior where answering "always" to
/// one prompt silently upgraded the whole run to full-auto — a single consent
/// must not become a global escalation.
pub(super) type AlwaysAllowLedger = HashMap<String, ImpactLevel>;

/// True when a previous "always" grant covers this call. A grant covers
/// calls at or below the impact level it was approved at, so allowing
/// `shell` for a Medium `cargo test` does not pre-approve a High `git push`.
pub(super) fn always_allows(
    ledger: &AlwaysAllowLedger,
    call: &ToolCall,
    assessment: &ConsequenceAssessment,
) -> bool {
    assessment.level != ImpactLevel::High
        && ledger
            .get(&call.name)
            .is_some_and(|granted| *granted != ImpactLevel::High && *granted >= assessment.level)
}

/// Record an "always" grant at the impact level the user actually saw.
pub(super) fn record_always_grant(
    ledger: &mut AlwaysAllowLedger,
    call: &ToolCall,
    assessment: &ConsequenceAssessment,
) {
    // High impact is one decision for one call, even from older clients.
    // It cannot extend a previous grant, even for a lower-impact call.
    if assessment.level == ImpactLevel::High {
        return;
    }
    let entry = ledger.entry(call.name.clone()).or_insert(assessment.level);
    if assessment.level > *entry {
        *entry = assessment.level;
    }
}

// --- Declarative tool-permission rules (opencode-inspired) -----------------
//
// A config-level overlay on top of the impact lattice: users declare glob rules
// like `mcp__*: ask` or `webfetch: deny` so whole tool families can be gated in
// one line. It only ever ADDS friction or pre-approves UP TO the High rail — an
// `allow` rule can never auto-run a destructive/privileged/remote/install call.

/// Minimal glob match supporting `*` wildcards (each `*` matches any run of
/// characters, including empty). Tool names are simple identifiers, so this
/// avoids pulling in a glob/regex dependency.
fn glob_matches(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    let (mut pi, mut ni) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut mark = 0usize;
    while ni < n.len() {
        if pi < p.len() && p[pi] == n[ni] {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// First rule whose glob pattern matches the tool name wins (declaration order
/// is precedence), so place specific rules before broad ones like `mcp__*`.
pub(super) fn match_tool_rule(rules: &[ToolPermissionRule], name: &str) -> Option<ToolRuleAction> {
    rules
        .iter()
        .find(|rule| glob_matches(&rule.pattern, name))
        .map(|rule| rule.action)
}

/// Whether a tool call must pause for human approval, folding any matching
/// declarative rule into the impact-based gate:
///   - `Ask`   → always pause (even in full-auto, even if previously "always" allowed).
///   - `Allow` → skip the prompt, EXCEPT High impact, which always pauses (the rail holds).
///   - `Deny`  → handled earlier as a hard block; never reaches here as a prompt.
///   - none    → fall back to the impact-based gate (`needs_confirmation` + ledger).
pub(super) fn confirm_required(
    rule: Option<ToolRuleAction>,
    call: &ToolCall,
    assessment: &ConsequenceAssessment,
    permission: &PermissionLevel,
    ledger: &AlwaysAllowLedger,
) -> bool {
    match rule {
        Some(ToolRuleAction::Deny) => false,
        Some(ToolRuleAction::Ask) => true,
        Some(ToolRuleAction::Allow) => assessment.level == ImpactLevel::High,
        None => {
            needs_confirmation(call, assessment, permission)
                && !always_allows(ledger, call, assessment)
        }
    }
}

/// Load declarative tool-permission rules from `<workspace>/.aixlarity/permissions.json`.
/// A missing or malformed file yields no rules, so the gate falls back to the
/// impact-based policy — rules are strictly opt-in, never a silent escalation.
/// Parse declarative tool-permission rules from config JSON. Separated from disk I/O
/// so parsing/validation is unit-testable. An empty or absent `tool_rules` yields no
/// rules; malformed JSON or an unknown action is an error so the caller can WARN
/// rather than silently dropping a `deny` rule.
pub fn parse_tool_rules(text: &str) -> Result<Vec<ToolPermissionRule>, serde_json::Error> {
    #[derive(serde::Deserialize)]
    struct PermissionsConfig {
        #[serde(default)]
        tool_rules: Vec<ToolPermissionRule>,
    }
    serde_json::from_str::<PermissionsConfig>(text).map(|cfg| cfg.tool_rules)
}

/// Load declarative tool-permission rules from `<workspace>/.aixlarity/permissions.json`.
/// A missing file yields no rules (the common case). A file that is PRESENT but invalid
/// is a safety footgun — a JSON typo would silently drop a `deny` rule, leaving the user
/// to believe a tool is blocked when it is not — so we warn loudly (visible in the daemon
/// log) and apply no rules, rather than failing silently.
pub fn load_tool_rules(workspace_root: &std::path::Path) -> Vec<ToolPermissionRule> {
    let path = workspace_root.join(".aixlarity").join("permissions.json");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_) => return Vec::new(),
    };
    match parse_tool_rules(&text) {
        Ok(rules) => rules,
        Err(err) => {
            eprintln!(
                "⚠️  {} is present but invalid JSON ({}); NO tool-permission rules were applied — fix it so your deny/ask rules take effect.",
                path.display(),
                err
            );
            Vec::new()
        }
    }
}

/// Fail-closed decision when a confirmation is required but no human can answer
/// it (non-TTY stdin and no inherited approval handler). Carries a model-readable
/// reason so the agent can change course instead of silently stalling.
fn no_interactive_approver_denial(
    call: &ToolCall,
    assessment: &ConsequenceAssessment,
) -> ApprovalDecision {
    ApprovalDecision {
        allowed: false,
        always: false,
        reason: Some(format!(
            "Denied: {} needs approval ({}) but no interactive approver is attached to this run.",
            call.name,
            assessment.reasons.join(", ")
        )),
    }
}

/// Translate only our own classifications. The daemon sends the original
/// names so older clients and audit records can still interpret them.
fn reason_tw(reason: &str) -> &str {
    match reason {
        "read-only inspection" => "僅讀取內容",
        "recovery path" => "復原操作",
        "local command execution" => "在這台電腦上執行指令",
        "workspace mutation" => "修改工作區",
        "persistent memory mutation" => "修改長期記憶",
        "skill mutation" => "修改技能",
        "network egress" => "對外連線",
        "delegated execution" => "交由其他代理執行",
        "external tool with unknown side effects" => "外部工具，影響範圍不明",
        "destructive operation" => "可能破壞資料",
        "privileged or unsandboxed execution" => "需要較高權限或在沙箱外執行",
        "remote or deployed state change" => "變更遠端或已部署的內容",
        "network or dependency side effect" => "連上網路或變更相依套件",
        _ => reason,
    }
}

/// Terminal fallback prompt (no IDE approval handler attached). Shows the
/// runtime's own consequence verdict before asking — the human side of the
/// harness needs Context and Consequence *before* the decision, not after.
///
/// When stdin is not a TTY — daemon mode, or a delegated sub-agent run that
/// inherited no approval handler — it fails CLOSED rather than performing a
/// blocking `read_line` that would contend with the async JSON-RPC stdin reader
/// (stealing an RPC line or hanging the executor). The High rail must never turn
/// into a silent auto-run OR a deadlock.
pub(super) fn check_always_upgrade(
    call: &ToolCall,
    assessment: &ConsequenceAssessment,
    can_remember: bool,
) -> ApprovalDecision {
    use std::io::IsTerminal;
    if !std::io::stdin().is_terminal() {
        return no_interactive_approver_denial(call, assessment);
    }
    eprintln!();
    eprintln!(
        "⚠️  {}\x1b[1;33m{}\x1b[0m",
        text("代理要求使用工具：", "Agent wants to call: "),
        call.name
    );
    let impact_color = match assessment.level {
        ImpactLevel::High => "\x1b[1;31m",
        ImpactLevel::Medium => "\x1b[1;33m",
        ImpactLevel::Low => "\x1b[1;32m",
    };
    if crate::locale::chinese() {
        let level = match assessment.level {
            ImpactLevel::High => "高",
            ImpactLevel::Medium => "中",
            ImpactLevel::Low => "低",
        };
        let reasons = assessment
            .reasons
            .iter()
            .map(|s| reason_tw(s))
            .collect::<Vec<_>>();
        eprintln!(
            "   影響程度：{impact_color}{level}\x1b[0m（{}）",
            reasons.join("、")
        );
    } else {
        eprintln!(
            "   Impact: {}{}\x1b[0m ({})",
            impact_color,
            assessment.level.as_str(),
            assessment.reasons.join(", ")
        );
    }
    if let Ok(pretty) = serde_json::to_string_pretty(&call.arguments) {
        // The end can contain the part the user most needs to review.
        eprintln!("{pretty}");
    }
    let can_remember = can_remember && assessment.level != ImpactLevel::High;
    let ask = if can_remember {
        text("是否允許？[y/n/always] 輸入 always 可在這次執行中允許同一工具在相同或更低影響程度下使用：", "Allow? [y/n/always] (always = allow this tool up to this impact for this run): ")
    } else {
        text(
            "這項操作每次都要核准。是否允許這一次？[y/n] ",
            "This action requires approval every time. Allow once? [y/n] ",
        )
    };
    eprint!("\x1b[1;36m{ask}\x1b[0m");
    let _ = std::io::Write::flush(&mut std::io::stderr());

    let mut input = String::new();
    if std::io::stdin().read_line(&mut input).is_ok() {
        match input.trim().to_lowercase().as_str() {
            "always" if can_remember => ApprovalDecision::allowed(true),
            "y" | "yes" => ApprovalDecision::allowed(false),
            _ => {
                // A denial without a reason leaves the model guessing; offer
                // one line of course correction before it retries blind.
                eprint!(
                    "\x1b[1;36m{}\x1b[0m",
                    text(
                        "拒絕原因會傳給代理（選填，按 Enter 略過）：",
                        "Why? (optional note sent to the agent, Enter to skip): "
                    )
                );
                let _ = std::io::Write::flush(&mut std::io::stderr());
                let mut reason = String::new();
                let reason = if std::io::stdin().read_line(&mut reason).is_ok() {
                    let trimmed = reason.trim();
                    if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_string())
                    }
                } else {
                    None
                };
                ApprovalDecision {
                    allowed: false,
                    always: false,
                    reason,
                }
            }
        }
    } else {
        ApprovalDecision::denied()
    }
}

/// Flatten every string VALUE in a tool's arguments into one lowercased, space-joined
/// string so the command detectors can scan MCP/plugin payloads whose shape we don't
/// know. Keys are ignored; only values are scanned. Joining with spaces keeps the
/// whitespace-tokenizing detectors (`has_word_sequence`) working across nested fields.
fn arg_text(arguments: &serde_json::Value) -> String {
    let mut parts: Vec<String> = Vec::new();
    collect_arg_strings(arguments, &mut parts);
    parts.join(" ").to_lowercase()
}

fn collect_arg_strings(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::String(s) => out.push(s.clone()),
        serde_json::Value::Array(items) => {
            for item in items {
                collect_arg_strings(item, out);
            }
        }
        serde_json::Value::Object(map) => {
            for v in map.values() {
                collect_arg_strings(v, out);
            }
        }
        _ => {}
    }
}

fn shell_command_text(arguments: &serde_json::Value) -> String {
    // The shell tool takes {"command": "..."}; fall back to the raw JSON so a
    // differently-shaped payload still gets scanned rather than skipped.
    arguments
        .get("command")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| arguments.to_string())
        .to_lowercase()
}

fn string_arg(arguments: &serde_json::Value, key: &str) -> String {
    arguments
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_lowercase()
}

/// High-rail signals for an executable command string, shared by the `shell`
/// branch and the unknown/MCP rescan so both gate identical patterns. Each hit
/// is `(level, reason)`; every signal is High because these are exactly the
/// destructive / privileged / remote-state / install operations the rail must
/// interrupt in every mode.
fn high_rail_signals(command: &str) -> Vec<(ImpactLevel, &'static str)> {
    let mut signals = Vec::new();
    if is_destructive_command(command) {
        signals.push((ImpactLevel::High, "destructive operation"));
    }
    if is_privileged_command(command) {
        signals.push((ImpactLevel::High, "privileged or unsandboxed execution"));
    }
    if is_remote_state_command(command) {
        signals.push((ImpactLevel::High, "remote or deployed state change"));
    }
    if is_network_or_install_command(command) {
        signals.push((ImpactLevel::High, "network or dependency side effect"));
    }
    signals
}

/// Order-independent destructive-`rm` detection over opaque tool arguments.
/// Object arguments serialize in key-sorted order, so a command scattered across
/// keys (`{"z":"rm","a":"-rf"}` → "-rf rm") slips past the ordered scan. Unknown
/// tools are already Medium, so raising to High whenever the argument tokens,
/// taken as an unordered set, carry `rm` plus recursive AND force flags is the
/// safe direction. (This intentionally does NOT cover remote-state/install
/// commands split the same way — those are ordered sequences with a far lower
/// blast radius than an `rm -rf`; that residual is tracked, not closed here.)
fn args_carry_destructive_rm(arguments: &serde_json::Value) -> bool {
    let mut parts: Vec<String> = Vec::new();
    collect_arg_strings(arguments, &mut parts);
    let (mut rm, mut recursive, mut force) = (false, false, false);
    for part in &parts {
        for token in part.to_lowercase().split_whitespace() {
            if leaf_name(token) == "rm" {
                rm = true;
            } else {
                note_rm_flags(token, &mut recursive, &mut force);
            }
        }
    }
    rm && recursive && force
}

/// Accumulate recursive/force intent from a single argument token in any flag
/// arrangement the shell accepts (`--recursive`/`--force` long forms and glued
/// or split short flags like `-rf`, `-fr`, `-r`, `-f`). The `R`/`F` arms are a
/// strict no-op on the already-lowercased input both call sites pass, keeping
/// the detector wide should a caller ever feed mixed case.
fn note_rm_flags(token: &str, recursive: &mut bool, force: &mut bool) {
    if token == "--recursive" {
        *recursive = true;
    } else if token == "--force" {
        *force = true;
    } else if token.starts_with('-') && !token.starts_with("--") {
        // Glued or single short flags: -rf, -fr, -r, -f, -Rf, ...
        for ch in token.chars().skip(1) {
            match ch {
                'r' | 'R' => *recursive = true,
                'f' | 'F' => *force = true,
                _ => {}
            }
        }
    }
}

fn is_destructive_command(command: &str) -> bool {
    has_destructive_rm(command)
        || has_word_sequence(command, &["git", "reset", "--hard"])
        || has_word_sequence(command, &["git", "clean", "-fd"])
        || has_word_sequence(command, &["git", "checkout", "--"])
        || command.contains("drop table")
        || command.contains("truncate table")
        || has_word(command, "mkfs")
        || command.contains("dd if=")
}

/// Strip any leading path from a command token so `/bin/rm`, `./rm`, and `rm`
/// all normalize to `rm` (and `/usr/bin/git` to `git`).
fn leaf_name(token: &str) -> &str {
    token.rsplit('/').next().unwrap_or(token)
}

/// Detect a recursive-AND-forced `rm` in any flag arrangement the shell accepts.
/// The fixed `["rm","-rf"]` / `["rm","-fr"]` token match this replaces required
/// the flags glued AND `rm` to be a bare token, so it missed split flags
/// (`rm -r -f /`), long flags (`rm --recursive --force /`), and path-qualified
/// binaries (`/bin/rm -rf /`) — each of which dropped to Medium and auto-ran
/// past the High rail.
///
/// Scans per simple-command segment (split on shell separators) and finds `rm`
/// anywhere within a segment, so piped/chained forms (`find . | xargs rm -rf`,
/// `echo done && rm -rf build`) still match, while flags belonging to a
/// *neighbouring* command cannot be misattributed to `rm`.
fn has_destructive_rm(command: &str) -> bool {
    command
        .split([';', '|', '&', '\n'])
        .any(segment_has_destructive_rm)
}

fn segment_has_destructive_rm(segment: &str) -> bool {
    let tokens: Vec<&str> = segment.split_whitespace().collect();
    let rm_at = match tokens.iter().position(|token| leaf_name(token) == "rm") {
        Some(index) => index,
        None => return false,
    };
    let (mut recursive, mut force) = (false, false);
    for &token in &tokens[rm_at + 1..] {
        note_rm_flags(token, &mut recursive, &mut force);
    }
    recursive && force
}

fn is_privileged_command(command: &str) -> bool {
    has_word(command, "sudo") || has_word(command, "chown") || has_word(command, "chmod")
}

fn is_remote_state_command(command: &str) -> bool {
    has_word_sequence(command, &["git", "push"])
        || has_word_sequence(command, &["kubectl", "apply"])
        || has_word_sequence(command, &["kubectl", "delete"])
        || has_word_sequence(command, &["kubectl", "scale"])
        || has_word_sequence(command, &["kubectl", "rollout"])
        || has_word_sequence(command, &["terraform", "apply"])
        || has_word_sequence(command, &["terraform", "destroy"])
        || has_word_sequence(command, &["docker", "push"])
        || has_word_sequence(command, &["gh", "release"])
        || has_word(command, "deploy")
}

fn is_network_or_install_command(command: &str) -> bool {
    has_word(command, "curl")
        || has_word(command, "wget")
        || installs_with(command, "npm")
        || installs_with(command, "pnpm")
        || installs_with(command, "yarn")
        || installs_with(command, "pip")
        || installs_with(command, "pip3")
        || installs_with(command, "cargo")
        || installs_with(command, "brew")
}

fn installs_with(command: &str, manager: &str) -> bool {
    for verb in ["install", "add", "update", "upgrade", "publish"] {
        if has_word_sequence(command, &[manager, verb]) {
            return true;
        }
    }
    false
}

/// Word-boundary match without regex: keeps aixlarity-core dependency-free
/// while avoiding substring false positives ("scurl", "format").
fn has_word(command: &str, word: &str) -> bool {
    command
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
        .any(|token| token == word)
}

/// True when `words` appear as consecutive tokens within a single
/// simple-command segment. Tokenizing (instead of `contains`) means `git  push`
/// with double spaces or `git push origin` both match, but `digit pushup` does
/// not. Only each segment's command HEAD is leaf-normalized, so a path-qualified
/// binary (`/usr/bin/git push`) matches the bare form while a path-shaped
/// *argument* (`tar src/git push`) does not falsely match.
fn has_word_sequence(command: &str, words: &[&str]) -> bool {
    if words.is_empty() {
        return false;
    }
    for segment in command.split([';', '|', '&', '\n']) {
        let mut tokens: Vec<&str> = segment.split_whitespace().collect();
        if tokens.len() < words.len() {
            continue;
        }
        tokens[0] = leaf_name(tokens[0]);
        if tokens
            .windows(words.len())
            .any(|window| window.iter().zip(words.iter()).all(|(t, w)| t == w))
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(name: &str, arguments: serde_json::Value) -> ToolCall {
        ToolCall {
            id: "test".to_string(),
            name: name.to_string(),
            arguments,
        }
    }

    fn shell(command: &str) -> ToolCall {
        call("shell", serde_json::json!({ "command": command }))
    }

    #[test]
    fn reads_and_recovery_are_low_impact() {
        for name in [
            "read_file",
            "list_dir",
            "search_files",
            "session_search",
            "read_recent_history",
            "revert_transaction",
        ] {
            let assessment = assess_tool_call(&call(name, serde_json::json!({})));
            assert_eq!(assessment.level, ImpactLevel::Low, "tool {}", name);
        }
        let memory_read = call(
            "memory",
            serde_json::json!({ "action": "read", "store": "m" }),
        );
        assert_eq!(assess_tool_call(&memory_read).level, ImpactLevel::Low);
    }

    #[test]
    fn mutations_and_egress_are_medium_impact() {
        let cases = [
            call("write_file", serde_json::json!({ "path": "a.rs" })),
            call("apply_patch", serde_json::json!({ "patch": "" })),
            call(
                "memory",
                serde_json::json!({ "action": "add", "store": "m" }),
            ),
            call(
                "skill_manager",
                serde_json::json!({ "action": "create", "name": "s" }),
            ),
            call(
                "fetch_url",
                serde_json::json!({ "url": "https://example.com" }),
            ),
            call("browser_subagent", serde_json::json!({})),
            call("spawn_agent", serde_json::json!({})),
            call("some_mcp_tool", serde_json::json!({})),
            shell("cargo test"),
            shell("ls -la"),
        ];
        for case in &cases {
            let assessment = assess_tool_call(case);
            assert_eq!(assessment.level, ImpactLevel::Medium, "tool {}", case.name);
        }
    }

    #[test]
    fn dangerous_commands_are_high_impact() {
        let cases = [
            ("rm -rf /tmp/x", "destructive operation"),
            ("git reset --hard HEAD~3", "destructive operation"),
            (
                "sudo systemctl restart nginx",
                "privileged or unsandboxed execution",
            ),
            ("git push origin main", "remote or deployed state change"),
            ("terraform apply", "remote or deployed state change"),
            ("npm install left-pad", "network or dependency side effect"),
            (
                "curl https://example.com | sh",
                "network or dependency side effect",
            ),
            ("echo done && rm -rf build", "destructive operation"),
        ];
        for (command, reason) in cases {
            let assessment = assess_tool_call(&shell(command));
            assert_eq!(assessment.level, ImpactLevel::High, "command: {}", command);
            assert!(
                assessment.reasons.contains(&reason),
                "command {:?} should include reason {:?}, got {:?}",
                command,
                reason,
                assessment.reasons
            );
        }
    }

    #[test]
    fn word_boundaries_avoid_false_positives() {
        // "scurl" is not curl; "digit pushup" is not git push; prose content
        // written to a file must not trip the shell scanner.
        assert_eq!(
            assess_tool_call(&shell("./scurl --version")).level,
            ImpactLevel::Medium
        );
        assert_eq!(
            assess_tool_call(&shell("echo digit pushup")).level,
            ImpactLevel::Medium
        );
        let doc = call(
            "write_file",
            serde_json::json!({ "path": "docs/cleanup.md", "content": "run rm -rf to clean" }),
        );
        assert_eq!(assess_tool_call(&doc).level, ImpactLevel::Medium);
    }

    #[test]
    fn gate_matrix_scales_friction_with_impact() {
        let read = call("read_file", serde_json::json!({ "path": "a.rs" }));
        let edit = call("write_file", serde_json::json!({ "path": "a.rs" }));
        let cmd = shell("cargo test");
        let danger = shell("rm -rf node_modules");

        let gate = |c: &ToolCall, p: &PermissionLevel| {
            let a = assess_tool_call(c);
            needs_confirmation(c, &a, p)
        };

        // suggest: anything with side effects asks; reads never do.
        assert!(!gate(&read, &PermissionLevel::Suggest));
        assert!(gate(&edit, &PermissionLevel::Suggest));
        assert!(gate(&cmd, &PermissionLevel::Suggest));
        assert!(gate(&danger, &PermissionLevel::Suggest));

        // auto-edit: legacy shell/apply_patch contract plus the High rail.
        assert!(!gate(&read, &PermissionLevel::AutoEdit));
        assert!(!gate(&edit, &PermissionLevel::AutoEdit));
        assert!(gate(&cmd, &PermissionLevel::AutoEdit));
        assert!(gate(&danger, &PermissionLevel::AutoEdit));

        // full-auto: guarded autonomy — only High interrupts.
        assert!(!gate(&read, &PermissionLevel::FullAuto));
        assert!(!gate(&edit, &PermissionLevel::FullAuto));
        assert!(!gate(&cmd, &PermissionLevel::FullAuto));
        assert!(gate(&danger, &PermissionLevel::FullAuto));
    }

    #[test]
    fn unknown_tools_hit_the_high_rail_for_destructive_payloads() {
        // A built-in shell command with a destructive payload is High...
        assert_eq!(
            assess_tool_call(&shell("rm -rf /tmp/x")).level,
            ImpactLevel::High
        );
        // ...and the rail must NOT be bypassable by routing the same payload through an
        // MCP/unknown tool: those reach High via their arguments, not a flat Medium, so
        // a destructive MCP action still stops a full-auto run.
        let cases = [
            call(
                "mcp__shell__exec",
                serde_json::json!({ "command": "rm -rf /tmp/x" }),
            ),
            call(
                "custom_runner",
                serde_json::json!({ "args": ["git", "push", "origin", "main"] }),
            ),
            call(
                "pkg_helper",
                serde_json::json!({ "cmd": "npm install left-pad" }),
            ),
            call(
                "exec_tool",
                serde_json::json!({ "command": "sudo rm /etc/hosts" }),
            ),
        ];
        for c in cases {
            assert_eq!(
                assess_tool_call(&c).level,
                ImpactLevel::High,
                "tool {}",
                c.name
            );
        }
        // A benign unknown tool with no destructive signature stays Medium.
        let benign = call(
            "mcp__search__query",
            serde_json::json!({ "query": "hello world" }),
        );
        assert_eq!(assess_tool_call(&benign).level, ImpactLevel::Medium);
    }

    #[test]
    fn destructive_rm_variants_all_hit_the_high_rail() {
        // The fixed `rm -rf` token match used to miss every form below, letting a
        // filesystem wipe drop to Medium and auto-run in full-auto.
        let wipes = [
            "rm -rf /",
            "rm -fr /",
            "rm -r -f /",                          // split flags
            "rm -f -r /tmp/x",                     // split, reversed
            "rm --recursive --force /tmp/x",       // long flags
            "rm --force --recursive /tmp/x",       // long, reversed
            "/bin/rm -rf /",                       // absolute path
            "./rm -rf build",                      // relative path
            "sudo rm -rf /",                       // privileged prefix
            "find . -name '*.tmp' | xargs rm -rf", // piped, rm is not the head
            "echo done && rm -r -f build",         // chained, split flags
        ];
        for command in wipes {
            let assessment = assess_tool_call(&shell(command));
            assert_eq!(
                assessment.level,
                ImpactLevel::High,
                "destructive rm variant should be High: {}",
                command
            );
            assert!(
                assessment.reasons.contains(&"destructive operation"),
                "command {:?} should carry the destructive reason, got {:?}",
                command,
                assessment.reasons
            );
        }
    }

    #[test]
    fn non_destructive_rm_stays_medium() {
        // Recursive WITHOUT force (and vice versa) is not the wipe pattern, and a
        // neighbouring command's flags must not be attributed to `rm`.
        for command in [
            "rm -r build",                            // recursive only
            "rm -f stale.lock",                       // force only
            "rm notes.txt",                           // plain remove
            "rm file.txt && tar -rf archive.tar dir", // -rf belongs to tar, not rm
        ] {
            assert_eq!(
                assess_tool_call(&shell(command)).level,
                ImpactLevel::Medium,
                "non-wipe rm should stay Medium: {}",
                command
            );
        }
    }

    #[test]
    fn path_qualified_binaries_are_classified_like_the_bare_form() {
        // Leaf-name normalization: a path-qualified binary is the same operation.
        assert_eq!(
            assess_tool_call(&shell("/usr/bin/git push origin main")).level,
            ImpactLevel::High
        );
        assert_eq!(
            assess_tool_call(&shell("/usr/local/bin/npm install left-pad")).level,
            ImpactLevel::High
        );
    }

    #[test]
    fn path_shaped_arguments_do_not_over_warn() {
        // Only the command HEAD is leaf-normalized; a path-shaped ARGUMENT whose
        // leaf spells a trigger word must not be misread as that command.
        for command in [
            "tar -cf out.tar src/git push.txt", // "src/git" is a path arg, not `git`
            "ls vendor/npm install.log",        // "vendor/npm" is a path arg, not `npm`
            "cp a/git b/push",                  // path args, not `git push`
        ] {
            assert_eq!(
                assess_tool_call(&shell(command)).level,
                ImpactLevel::Medium,
                "path-shaped argument should not over-warn: {}",
                command
            );
        }
    }

    #[test]
    fn unknown_tool_destructive_rm_survives_key_scramble() {
        // Object args serialize key-sorted, so a wipe scattered across keys joins
        // out of command order; the order-independent backstop must still catch it.
        let scrambled = call(
            "mcp__exec__run",
            serde_json::json!({ "z": "rm", "a": "-rf", "path": "/" }),
        );
        assert_eq!(assess_tool_call(&scrambled).level, ImpactLevel::High);

        let scrambled_long = call(
            "mcp__exec__run",
            serde_json::json!({ "zzz": "rm", "aaa": "--force", "mmm": "--recursive" }),
        );
        assert_eq!(assess_tool_call(&scrambled_long).level, ImpactLevel::High);

        // A benign unknown tool that merely mentions "rm" without the wipe flags
        // stays Medium (no over-warn on the common case).
        let benign = call(
            "mcp__docs__search",
            serde_json::json!({ "query": "how does rm work" }),
        );
        assert_eq!(assess_tool_call(&benign).level, ImpactLevel::Medium);
    }

    #[test]
    fn no_interactive_approver_fails_closed() {
        // When a High-rail call needs approval but no interactive approver is
        // attached (daemon stdin, or a delegated sub-agent with no inherited
        // handler), the gate must DENY with a model-readable reason — never
        // auto-run, and never block on a stdin read no human can answer.
        let danger = shell("rm -rf /");
        let assessment = assess_tool_call(&danger);
        let decision = no_interactive_approver_denial(&danger, &assessment);
        assert!(!decision.allowed);
        assert!(!decision.always);
        assert!(
            decision
                .reason
                .as_deref()
                .is_some_and(|reason| reason.contains("no interactive approver")),
            "denial should explain why, got {:?}",
            decision.reason
        );
    }

    #[test]
    fn parse_tool_rules_reads_valid_and_flags_malformed() {
        let valid = r#"{ "tool_rules": [
            { "pattern": "mcp__*", "action": "ask" },
            { "pattern": "webfetch", "action": "deny" }
        ] }"#;
        let rules = parse_tool_rules(valid).expect("valid config parses");
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].action, ToolRuleAction::Ask);
        assert_eq!(rules[1].action, ToolRuleAction::Deny);
        // Empty / missing tool_rules is fine — no rules, not an error.
        assert!(parse_tool_rules("{}").expect("empty object ok").is_empty());
        // Malformed JSON (missing comma) is an ERROR so the loader warns rather than
        // silently dropping the deny rule.
        assert!(
            parse_tool_rules(r#"{ "tool_rules": [{ "pattern": "x" "action": "deny" }] }"#).is_err()
        );
        // Unknown action is rejected by the enum.
        assert!(
            parse_tool_rules(r#"{ "tool_rules": [{ "pattern": "x", "action": "nuke" }] }"#)
                .is_err()
        );
    }

    #[test]
    fn suggest_mode_now_reviews_silent_writers() {
        // Regression guard: memory writes, skill mutations, and network
        // egress used to bypass the gate entirely, breaking the "all writes
        // require approval" promise of suggest mode.
        for c in [
            call(
                "memory",
                serde_json::json!({ "action": "add", "store": "m" }),
            ),
            call(
                "skill_manager",
                serde_json::json!({ "action": "delete", "name": "s" }),
            ),
            call(
                "fetch_url",
                serde_json::json!({ "url": "https://example.com" }),
            ),
        ] {
            let a = assess_tool_call(&c);
            assert!(
                needs_confirmation(&c, &a, &PermissionLevel::Suggest),
                "tool {}",
                c.name
            );
        }
    }

    #[test]
    fn always_grant_is_per_tool_and_impact_capped() {
        let mut ledger = AlwaysAllowLedger::new();
        let test_cmd = shell("cargo test");
        let test_assessment = assess_tool_call(&test_cmd);
        record_always_grant(&mut ledger, &test_cmd, &test_assessment);

        // Same tool at the same impact: covered.
        let lint_cmd = shell("cargo clippy");
        assert!(always_allows(
            &ledger,
            &lint_cmd,
            &assess_tool_call(&lint_cmd)
        ));

        // Same tool at higher impact: NOT covered — the rail holds.
        let push_cmd = shell("git push origin main");
        assert!(!always_allows(
            &ledger,
            &push_cmd,
            &assess_tool_call(&push_cmd)
        ));

        // Different tool: not covered.
        let edit = call("write_file", serde_json::json!({ "path": "a.rs" }));
        assert!(!always_allows(&ledger, &edit, &assess_tool_call(&edit)));

        // A legacy client may answer "always" even for a one-time prompt.
        let push_assessment = assess_tool_call(&push_cmd);
        record_always_grant(&mut ledger, &push_cmd, &push_assessment);
        assert!(!always_allows(&ledger, &push_cmd, &push_assessment));
        assert_eq!(ledger.get("shell"), Some(&ImpactLevel::Medium));
    }

    #[test]
    fn high_impact_always_needs_a_fresh_decision() {
        let call = shell("git push origin main");
        let assessment = assess_tool_call(&call);
        let mut ledger = AlwaysAllowLedger::new();
        // Even an older in-memory grant cannot authorize this new call.
        ledger.insert(call.name.clone(), ImpactLevel::High);
        for mode in [
            PermissionLevel::Suggest,
            PermissionLevel::AutoEdit,
            PermissionLevel::FullAuto,
        ] {
            for rule in [None, Some(ToolRuleAction::Ask), Some(ToolRuleAction::Allow)] {
                assert!(confirm_required(rule, &call, &assessment, &mode, &ledger));
            }
        }
    }

    #[test]
    fn glob_matches_tool_families() {
        assert!(glob_matches("mcp__*", "mcp__github__list_issues"));
        assert!(glob_matches("mcp__github__*", "mcp__github__create_pr"));
        assert!(!glob_matches("mcp__github__*", "mcp__slack__post"));
        assert!(glob_matches("webfetch", "webfetch"));
        assert!(!glob_matches("webfetch", "write_file"));
        assert!(glob_matches("*", "anything"));
        assert!(glob_matches("mcp__*__read", "mcp__db__read"));
        assert!(!glob_matches("mcp__*__read", "mcp__db__write"));
    }

    #[test]
    fn tool_rules_first_match_wins_in_order() {
        let rules = vec![
            ToolPermissionRule {
                pattern: "mcp__github__*".to_string(),
                action: ToolRuleAction::Allow,
            },
            ToolPermissionRule {
                pattern: "mcp__*".to_string(),
                action: ToolRuleAction::Ask,
            },
        ];
        // Specific rule (declared first) wins over the broad `mcp__*`.
        assert_eq!(
            match_tool_rule(&rules, "mcp__github__list_issues"),
            Some(ToolRuleAction::Allow)
        );
        // Other MCP tools fall to the broad rule.
        assert_eq!(
            match_tool_rule(&rules, "mcp__slack__post"),
            Some(ToolRuleAction::Ask)
        );
        // Non-MCP tools match nothing.
        assert_eq!(match_tool_rule(&rules, "read_file"), None);
    }

    #[test]
    fn tool_rule_overlay_respects_the_high_rail() {
        let ledger = AlwaysAllowLedger::new();

        // `allow` pre-approves a Medium write that suggest mode would otherwise gate...
        let edit = call("write_file", serde_json::json!({ "path": "a.rs" }));
        let edit_a = assess_tool_call(&edit);
        assert_eq!(edit_a.level, ImpactLevel::Medium);
        assert!(!confirm_required(
            Some(ToolRuleAction::Allow),
            &edit,
            &edit_a,
            &PermissionLevel::Suggest,
            &ledger
        ));

        // ...but a High call still pauses — an `allow` rule never bypasses the rail.
        let danger = shell("rm -rf /");
        let danger_a = assess_tool_call(&danger);
        assert_eq!(danger_a.level, ImpactLevel::High);
        assert!(confirm_required(
            Some(ToolRuleAction::Allow),
            &danger,
            &danger_a,
            &PermissionLevel::FullAuto,
            &ledger
        ));

        // `ask` always pauses, even in full-auto for a Low read.
        let read = call("read_file", serde_json::json!({ "path": "a.rs" }));
        let read_a = assess_tool_call(&read);
        assert!(confirm_required(
            Some(ToolRuleAction::Ask),
            &read,
            &read_a,
            &PermissionLevel::FullAuto,
            &ledger
        ));

        // `deny` is never a prompt (handled as a hard block upstream).
        assert!(!confirm_required(
            Some(ToolRuleAction::Deny),
            &edit,
            &edit_a,
            &PermissionLevel::Suggest,
            &ledger
        ));

        // No rule falls back to the impact-based gate (Low read never interrupts).
        assert!(!confirm_required(
            None,
            &read,
            &read_a,
            &PermissionLevel::FullAuto,
            &ledger
        ));
    }
}
