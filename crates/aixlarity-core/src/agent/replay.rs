//! Rebuild Antigravity-style paired tool messages from a local session.
//! An old transcript predates these protections. Drop a whole contaminated
//! turn so a later answer cannot repeat its contents or leave dangling calls.
use super::{AgentEvent, AgentMessage, ToolCall};
use crate::oversight::context::{scan, scan_value, Guard, Reason, Source};
use crate::session::SessionTurnRecord;

pub(super) async fn checked_turn(
    session_turn: &SessionTurnRecord,
    guard: &Guard,
) -> Result<Vec<AgentMessage>, Reason> {
    // Previously blocked turns must not be reclassified, sent to a local
    // service, or reconstructed into a partially valid tool conversation.
    if let Some(reason) = session_turn.events.iter().find_map(|event| match event {
        AgentEvent::ContextGuarded { source, reason, .. } if *source != Source::History => {
            Some(*reason)
        }
        _ => None,
    }) {
        return Err(reason);
    }
    let mut messages = Vec::new();
    if let Some(final_answer) = &session_turn.final_response {
        scan(final_answer)?;
    }
    // Use `input` (the user's actual request) rather than `prompt`
    // (the full assembled system prompt).  Injecting the entire
    // system prompt for every historical turn would waste enormous
    // token budget and confuse the new model with stale instructions.
    messages.push(AgentMessage {
        role: "user".to_string(),
        content: session_turn.input.clone(),
        tool_calls: None,
        tool_call_id: None,
        attachments: None,
    });

    for i in 0..session_turn.events.len() {
        let event = &session_turn.events[i];
        match event {
            AgentEvent::AssistantMessage { content, turn, .. } => {
                scan(content)?;
                // Look ahead to gather all ToolCallRequested for
                // this exact LLM turn so we can attach them to the
                // assistant message (required by every provider).
                let mut tool_calls_for_turn = Vec::new();
                for later in &session_turn.events[i + 1..] {
                    match later {
                        AgentEvent::ToolCallRequested {
                            call_id,
                            tool_name,
                            arguments,
                            turn: t,
                        } if *t == *turn => {
                            scan(call_id)?;
                            scan(tool_name)?;
                            scan_value(arguments)?;
                            tool_calls_for_turn.push(ToolCall {
                                id: call_id.clone(),
                                name: tool_name.clone(),
                                arguments: arguments.clone(),
                            });
                        }
                        // Stop scanning when the next LLM turn begins.
                        AgentEvent::TurnStarted { turn: t, .. } if *t > *turn => break,
                        _ => {}
                    }
                }

                messages.push(AgentMessage {
                    role: "assistant".to_string(),
                    content: content.clone(),
                    tool_calls: if tool_calls_for_turn.is_empty() {
                        None
                    } else {
                        Some(tool_calls_for_turn)
                    },
                    tool_call_id: None,
                    attachments: None,
                });
            }
            AgentEvent::ToolCallCompleted {
                call_id, result, ..
            } => {
                scan(call_id)?;
                let projected = guard.tool(&session_turn.input, result.clone()).await?;
                messages.push(AgentMessage::tool(call_id.clone(), projected.to_string()));
            }
            AgentEvent::ToolCallDenied { call_id, .. } => {
                scan(call_id)?;
                messages.push(AgentMessage::tool(
                    call_id.clone(),
                    serde_json::json!({"error": "User denied this tool call"}).to_string(),
                ));
            }
            _ => {}
        }
    }
    Ok(messages)
}
