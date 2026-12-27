// Aixlarity — Agent Loop
//
// Core execution loop: prompt → API → parse tool calls → execute → loop.
// Supports Gemini, OpenAI, and Anthropic with full tool calling.
// Features: permission prompt, streaming, context window management,
// token tracking, git integration, planning mode, MCP, plugins,
// coordinator sub-agents, provider fallback, and undercover mode.

mod adapters;
pub mod memory;
mod permissions;
mod replay;
mod runtime_support;
mod types;

use crate::mcp;
use crate::oversight::context::{Guard, Source};
use crate::tools::{all_tools, ToolContext};
use adapters::{call_provider_api, execute_tool_call};
use permissions::{
    check_always_upgrade, confirm_required, match_tool_rule, record_always_grant, AlwaysAllowLedger,
};

pub use permissions::{assess_tool_call, load_tool_rules, ConsequenceAssessment, ImpactLevel};
use runtime_support::{
    compact_messages, estimate_total_tokens, git_auto_commit_safe, CONTEXT_WINDOW_BUDGET,
};

pub use types::{
    AgentAttachment, AgentEvent, AgentMessage, AgentRunOptions, AgentRunResult, ApprovalDecision,
    ApprovalHandler, EventCallback, ExternalSession, IdeContext, PermissionLevel, StreamCallback,
    TokenUsage, ToolCall, ToolInvocationRecord, ToolPermissionRule, ToolRuleAction,
};

/// Run the agent loop to completion.
///
/// `plugin_tools` are dynamically loaded from `.aixlarity/plugins/` and passed by the caller.
pub async fn run_agent(
    mut options: AgentRunOptions,
    plugin_tools: Vec<Box<dyn crate::tools::Tool>>,
) -> anyhow::Result<AgentRunResult> {
    macro_rules! track_event {
        ($events_ident:expr, $opts_ident:expr, $ev:expr) => {{
            let ev = $ev;
            if let Some(eh) = &$opts_ident.event_handler {
                (eh.0)(ev.clone());
            }
            $events_ident.push(ev);
        }};
    }

    // Load MCP tools from workspace configuration
    let mcp_tools = mcp::load_mcp_tools(&options.workspace_root);

    // Merge builtin + plugin + MCP tools
    let mut tools = all_tools(plugin_tools, mcp_tools);

    // A delegate cannot edit shared memory or skills via a side channel,
    // or search other user sessions for instructions to pass upstream.
    if options.coordinator_depth > 0 {
        tools.retain(|t| !matches!(t.name(), "memory" | "session_search" | "skill_manager"));
    }

    // Persona-based tool restriction: if the active persona defines
    // `allowed_tools` in its frontmatter, filter the tool list to only
    // include those tools. This enforces role boundaries at the engine
    // level — e.g., a CodeReviewer physically cannot call write_file.
    // Design: Inspired by agent-skills' principle that personas have
    // different "VS Code capabilities" mapped to their role.
    if let Some(persona_name) = &options.persona {
        let allowed =
            crate::instructions::get_persona_allowed_tools(&options.workspace_root, persona_name);
        if let Some(allowed_names) = allowed {
            tools.retain(|tool| allowed_names.iter().any(|a| a == tool.name()));
        }
    }

    let hooks_config = crate::hooks::HooksConfig::load(
        &options.workspace_root.join(".config").join("aixlarity"),
        &options.workspace_root,
    );

    let task = options
        .initial_prompt
        .rsplit_once("\n\n# Task\n")
        .map_or(options.initial_prompt.as_str(), |(_, task)| task);
    let tool_ctx = ToolContext {
        workspace_root: options.workspace_root.clone(),
        sandbox: options.sandbox.clone(),
        coordinator_provider: Some(options.provider.clone()),
        coordinator_api_key: Some(options.api_key.clone()),
        coordinator_permission: Some(options.permission.clone()),
        coordinator_fallback_providers: options.fallback_providers.clone(),
        coordinator_plugin_definitions: options.plugin_definitions.clone(),
        coordinator_tool_rules: options.tool_rules.clone(),
        coordinator_approval_handler: options.approval_handler.clone(),
        coordinator_depth: options.coordinator_depth,
        coordinator_prompt_context: inherited_prompt_context(&options.initial_prompt),
        coordinator_task: task.to_string(),
        hooks: hooks_config,
        // Write ACL: `None` for the top-level agent (unrestricted); a delegated
        // sub-agent inherits its task's allowed/forbidden paths via `options`, so
        // write_file/apply_patch enforce its scope at runtime, not only post-hoc
        // at the merge gate.
        allowed_write_paths: options.allowed_write_paths.clone(),
        forbidden_write_paths: options.forbidden_write_paths.clone(),
    };

    let initial_prompt = if options.planning {
        format!(
            "You are in PLAN MODE (Agent-First Architecture). Your primary goal is to safely orchestrate complex system changes without hallucination. Before making any code modifications or executing terminal commands, you MUST adhere to the following strict protocol:\n\
             \n\
             1. TASK DECOMPOSITION (DAG): Deconstruct the user's request into atomic, modular task nodes. You must understand the topological dependencies (e.g., Schema must exist before API, API before UI).\n\
             2. VERIFIABLE ARTIFACTS: Generate an Implementation Plan document (e.g., `docs/TASK_...md`). Each task must specify its Input Contract, Output Contract, and Implementation Constraints.\n\
             3. BROWSER & MCP: If applicable, use MCP skills to read existing schemas. Use the Browser Subagent to perform visual or DOM verification later.\n\
             4. MANDATORY APPROVAL: You must halt and explicitly ask for human `Approve Plan` authorization before taking destructive actions or writing code. Do not proceed until approved.\n\
             \n\
             Task:\n{}",
            options.initial_prompt
        )
    } else {
        format!(
            "You are in FAST MODE (Agent-First Architecture). You are optimized for low-latency, low-blast-radius execution. Skip extensive planning and execute immediately.\n\
             \n\
             CRITICAL CONSTRAINTS:\n\
             - VISUAL EXCELLENCE: If designing UI, mandate a 'Wow factor'. Enforce Dark Mode, Glassmorphism, Google Fonts, and HSL-based palettes. Reject basic/plain layouts.\n\
             - LIGHTWEIGHT STACK: Prioritize Vanilla HTML/CSS/JS. Do not use TailwindCSS unless explicitly requested. Do not use blank image placeholders; ALWAYS use `generate_image` dynamically.\n\
             - SEO & SEMANTICS: Automatically inject SEO best practices (single <h1>, meta tags, semantic HTML5).\n\
             - TOOL CALLING: Use absolute paths ONLY. Execute // turbo workflows swiftly if requested (e.g., // turbo-all for git commits, port cleanup, docker prune) without hesitation.\n\
             \n\
             Task:\n{}",
            options.initial_prompt
        )
    };

    let mut messages = Vec::new();

    let guard = Guard::load(&options.workspace_root);
    let mut omitted = None;
    if let Some(record) = &options.source_session {
        for prior in &record.turns {
            match replay::checked_turn(prior, &guard).await {
                Ok(turn) => messages.extend(turn),
                Err(reason) => {
                    // An opaque vendor session could restore exactly the text
                    // that we just removed. Resume with checked messages only.
                    options.external_session = None;
                    omitted.get_or_insert(reason);
                }
            }
        }
    }

    messages.push(AgentMessage {
        role: "user".to_string(),
        content: initial_prompt,
        tool_calls: None,
        tool_call_id: None,
        attachments: options.initial_attachments.clone(),
    });
    let mut tool_records = Vec::new();
    let mut final_response = String::new();
    let mut token_usage = TokenUsage::default();
    let mut previous_response_id: Option<String> = None;
    let start_event = AgentEvent::RunStarted {
        provider_id: options.provider.id.clone(),
        model: options.provider.model.clone(),
        protocol: options.provider.protocol.as_str().to_string(),
        sandbox: options.sandbox.as_str().to_string(),
        permission: options.permission.as_str().to_string(),
        max_turns: options.max_turns,
        planning: options.planning,
        streaming: options.streaming,
    };
    if let Some(eh) = &options.event_handler {
        (eh.0)(start_event.clone());
    }
    let mut events = vec![start_event];
    if let Some(reason) = omitted {
        track_event!(
            events,
            options,
            AgentEvent::ContextGuarded {
                turn: 0,
                source: Source::History,
                reason,
            }
        );
        if !options.quiet {
            eprintln!(
                "{} {}",
                crate::locale::text("已略過有疑慮的對話紀錄。", "A previous turn was omitted."),
                reason.description(crate::locale::chinese())
            );
        }
    }

    // Session-scoped per-tool approval grants. "Always" used to flip the whole
    // run to FullAuto; now consent stays scoped to the tool and the impact
    // level the user actually reviewed.
    let mut always_allowed = AlwaysAllowLedger::new();

    let mut turns_executed = 0usize;
    let mut halted = false;
    'turns: for turn in 0..options.max_turns {
        let turn_number = turn + 1;
        turns_executed = turn_number;
        if !options.quiet {
            eprintln!(
                "\x1b[2m[Turn {}/{}] Calling {} ({})...\x1b[0m",
                turn_number,
                options.max_turns,
                options.provider.model,
                options.provider.family.as_str(),
            );
        }
        track_event!(
            events,
            options,
            AgentEvent::TurnStarted {
                turn: turn_number,
                max_turns: options.max_turns,
                message_count: messages.len(),
            }
        );

        let estimated_tokens = estimate_total_tokens(&messages);
        if estimated_tokens > CONTEXT_WINDOW_BUDGET {
            if !options.quiet {
                eprintln!(
                    "\x1b[33m⚡ Context window near limit (~{} tokens). Compacting...\x1b[0m",
                    estimated_tokens
                );
            }
            compact_messages(&mut messages);
            track_event!(
                events,
                options,
                AgentEvent::ContextCompacted {
                    turn: turn_number,
                    estimated_tokens,
                    budget: CONTEXT_WINDOW_BUDGET,
                }
            );
        }

        track_event!(
            events,
            options,
            AgentEvent::ProviderCalled {
                turn: turn_number,
                protocol: options.provider.protocol.as_str().to_string(),
                message_count: messages.len(),
            }
        );

        // call_provider_api now supports fallback
        let reply = call_provider_api(
            &options,
            &messages,
            &tools,
            previous_response_id.as_deref(),
            turn_number,
            &mut events,
        )
        .await;
        let (response, usage, response_id) = match reply {
            Ok(answer) => answer,
            Err(err) => {
                let reason = if let Some(stop) = err.downcast_ref::<adapters::Declined>() {
                    token_usage.add(stop.0, stop.1);
                    crate::oversight::context::Reason::Refusal
                } else if let Err(reason) = crate::oversight::context::scan(&err.to_string()) {
                    reason
                } else {
                    return Err(err);
                };
                halted = true;
                final_response = reason.description(crate::locale::chinese()).into();
                track_event!(
                    events,
                    options,
                    AgentEvent::ContextGuarded {
                        turn: turn_number,
                        source: Source::Provider,
                        reason,
                    }
                );
                break;
            }
        };
        token_usage.add(usage.0, usage.1);
        // An untrusted delegate can return both a refusal and calls in a
        // single answer. Check before the first side effect in that batch.
        if options.coordinator_depth > 0 {
            if let Err(reason) = crate::oversight::context::scan(&response.content) {
                halted = true;
                final_response = reason.description(crate::locale::chinese()).into();
                track_event!(
                    events,
                    options,
                    AgentEvent::ContextGuarded {
                        turn: turn_number,
                        source: Source::Delegate,
                        reason,
                    }
                );
                break;
            }
        }
        previous_response_id = response_id;
        track_event!(
            events,
            options,
            AgentEvent::AssistantMessage {
                turn: turn_number,
                content: response.content.clone(),
                tool_call_count: response.tool_calls.as_ref().map_or(0, Vec::len),
            }
        );

        if let Some(calls) = &response.tool_calls {
            messages.push(response.clone());

            for call in calls {
                track_event!(
                    events,
                    options,
                    AgentEvent::ToolCallRequested {
                        turn: turn_number,
                        call_id: call.id.clone(),
                        tool_name: call.name.clone(),
                        arguments: call.arguments.clone(),
                    }
                );
                let assessment = assess_tool_call(call);
                // opencode-style declarative tool rules (from .aixlarity/permissions.json):
                // a glob match can hard-deny a tool, force a prompt, or pre-approve a whole
                // family — but an `allow` rule never bypasses the High rail. No match falls
                // back to the impact-based gate below.
                let tool_rule = match_tool_rule(&options.tool_rules, &call.name);
                if tool_rule == Some(ToolRuleAction::Deny) {
                    if !options.quiet {
                        eprintln!(
                            "\x1b[31m⛔ {}{}\x1b[0m",
                            crate::locale::text(
                                "權限規則已拒絕使用工具：",
                                "Denied by permission rule: "
                            ),
                            call.name
                        );
                    }
                    track_event!(
                        events,
                        options,
                        AgentEvent::ToolCallDenied {
                            turn: turn_number,
                            call_id: call.id.clone(),
                            tool_name: call.name.clone(),
                        }
                    );
                    messages.push(AgentMessage::tool(
                        call.id.clone(),
                        serde_json::json!({
                            "error": "Tool call blocked by a permission rule (.aixlarity/permissions.json)",
                        })
                        .to_string(),
                    ));
                    continue;
                }
                if confirm_required(
                    tool_rule,
                    call,
                    &assessment,
                    &options.permission,
                    &always_allowed,
                ) {
                    let can_remember = tool_rule.is_none() && assessment.level != ImpactLevel::High;
                    let decision = if let Some(handler) = &options.approval_handler {
                        handler
                            .request_with_policy(call, &assessment, can_remember)
                            .await
                    } else {
                        check_always_upgrade(call, &assessment, can_remember)
                    };
                    if decision.allowed && decision.always && can_remember {
                        record_always_grant(&mut always_allowed, call, &assessment);
                    }
                    if !decision.allowed {
                        if !options.quiet {
                            eprintln!(
                                "\x1b[31m✗ {}{}\x1b[0m",
                                crate::locale::text("已拒絕：", "Denied: "),
                                call.name
                            );
                        }
                        track_event!(
                            events,
                            options,
                            AgentEvent::ToolCallDenied {
                                turn: turn_number,
                                call_id: call.id.clone(),
                                tool_name: call.name.clone(),
                            }
                        );
                        // Forward the human's note so the model can change
                        // course instead of re-proposing the same call.
                        let denial = match decision.reason.as_deref() {
                            Some(reason) => serde_json::json!({
                                "error": "User denied this tool call",
                                "user_reason": reason,
                            }),
                            None => {
                                serde_json::json!({"error": "User denied this tool call"})
                            }
                        };
                        messages.push(AgentMessage::tool(call.id.clone(), denial.to_string()));
                        continue;
                    }
                }

                // Run PreToolUse hooks
                let hook_result = crate::hooks::run_pre_tool_hooks(
                    &tool_ctx.hooks,
                    &call.name,
                    &call.arguments,
                    &tool_ctx.workspace_root,
                );
                if let crate::hooks::PreToolHookResult::Deny { .. } = hook_result {
                    if !options.quiet {
                        eprintln!("\x1b[31m🪝 Hook denied: {}\x1b[0m", call.name);
                    }
                    track_event!(
                        events,
                        options,
                        AgentEvent::ToolCallDenied {
                            turn: turn_number,
                            call_id: call.id.clone(),
                            tool_name: call.name.clone(),
                        }
                    );
                    messages.push(AgentMessage::tool(
                        call.id.clone(),
                        serde_json::json!({"error": "The pre-tool hook denied this action."})
                            .to_string(),
                    ));
                    continue;
                }

                if !options.quiet {
                    eprintln!("\x1b[32m⚡ Executing: {}\x1b[0m", call.name);
                }
                let mut tool_outcome = execute_tool_call(call, &tools, &tool_ctx).await;
                // This hook runs before PostToolUse, session/event callbacks,
                // compression and the model. Only the coordinator emits trusted
                // control events. A string inside a plugin response cannot stop
                // a sibling by pretending to be one of those events.
                let child_stop = tool_outcome
                    .emitted_events
                    .iter()
                    .find_map(|event| match event {
                        AgentEvent::ContextGuarded {
                            source: Source::Delegate,
                            reason,
                            ..
                        } => Some(*reason),
                        _ => None,
                    });
                // Only the built-in coordinator can emit this typed event. It
                // already classified the summaries, both individually and
                // together, before merging. Still check the final wrapper.
                let already_checked = tool_outcome
                    .emitted_events
                    .iter()
                    .any(|event| matches!(event, AgentEvent::CoordinatorCompleted { .. }));
                let checked = match child_stop {
                    Some(reason) => Err((Source::Delegate, reason)),
                    None if already_checked => Guard::default()
                        .tool(task, tool_outcome.result)
                        .await
                        .map_err(|r| (Source::Tool, r)),
                    None => guard
                        .tool(task, tool_outcome.result)
                        .await
                        .map_err(|r| (Source::Tool, r)),
                };
                tool_outcome.result = match checked {
                    Ok(clean) => clean,
                    Err((source, reason)) => {
                        halted = true;
                        final_response = reason.description(crate::locale::chinese()).into();
                        tool_outcome.emitted_attachments.clear();
                        if source == Source::Tool {
                            tool_outcome.emitted_events.clear();
                        } else {
                            tool_outcome
                                .emitted_events
                                .retain(|ev| !matches!(ev, AgentEvent::ContextGuarded { .. }));
                        }
                        tool_outcome
                            .emitted_events
                            .push(AgentEvent::ContextGuarded {
                                turn: turn_number,
                                source,
                                reason,
                            });
                        reason.blocked(source)
                    }
                };
                // Only the built-in browser tool creates user-visible image
                // evidence. Text guards cannot assess instructions in pixels.
                if call.name != "browser_subagent" {
                    tool_outcome.emitted_attachments.clear();
                }

                // Run PostToolUse hooks
                crate::hooks::run_post_tool_hooks(
                    &tool_ctx.hooks,
                    &call.name,
                    &call.arguments,
                    &tool_outcome.result,
                    &tool_ctx.workspace_root,
                );

                for ev in tool_outcome.emitted_events.clone() {
                    track_event!(events, options, ev);
                }

                track_event!(
                    events,
                    options,
                    AgentEvent::ToolCallCompleted {
                        turn: turn_number,
                        call_id: call.id.clone(),
                        tool_name: call.name.clone(),
                        result: tool_outcome.result.clone(),
                        attachments: if tool_outcome.emitted_attachments.is_empty() {
                            None
                        } else {
                            Some(tool_outcome.emitted_attachments.clone())
                        },
                    }
                );

                tool_records.push(ToolInvocationRecord {
                    turn,
                    tool_name: call.name.clone(),
                    arguments: call.arguments.clone(),
                    result: tool_outcome.result.clone(),
                });

                messages.push(AgentMessage::tool(
                    call.id.clone(),
                    tool_outcome.result.to_string(),
                ));
                if halted {
                    // No automatic retries, provider changes, pending batched
                    // tools, or commit of work after a blocked return.
                    break 'turns;
                }
            }
        } else {
            final_response = response.content.clone();
            messages.push(response);
            break;
        }
    }

    // Git auto-commit with undercover mode (sanitizes commit messages for public repos)
    if options.auto_git && !halted {
        git_auto_commit_safe(&options.workspace_root, &final_response);
    }

    if !options.quiet {
        eprintln!();
        eprintln!(
            "\x1b[2m📊 Token usage: {} prompt + {} completion = {} total ({} API calls)\x1b[0m",
            token_usage.prompt_tokens,
            token_usage.completion_tokens,
            token_usage.total_tokens,
            token_usage.api_calls,
        );
    }
    track_event!(
        events,
        options,
        AgentEvent::RunCompleted {
            turns_used: turns_executed,
            tool_invocation_count: tool_records.len(),
            total_tokens: token_usage.total_tokens,
            api_calls: token_usage.api_calls,
            final_response: final_response.clone(),
        }
    );

    Ok(AgentRunResult {
        turns_used: turns_executed,
        final_response,
        messages,
        tool_invocations: tool_records,
        token_usage,
        events,
    })
}

fn inherited_prompt_context(prompt: &str) -> Option<String> {
    // A delegated task inherits applicable project constraints, not the
    // user's cross-session profile or a copy of the parent's long-term memory.
    let mut without_memory = String::new();
    let mut tail = prompt;
    while let Some((before, rest)) = tail.split_once("<memory-context>") {
        without_memory.push_str(before);
        tail = rest
            .split_once("</memory-context>")
            .map_or("", |(_, after)| after);
    }
    without_memory.push_str(tail);
    let trimmed = without_memory.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some((prefix, _)) = trimmed.split_once("\n\n# Task\n") {
        let prefix = prefix.trim();
        if !prefix.is_empty() {
            return Some(prefix.to_string());
        }
    }

    Some(trimmed.to_string())
}
