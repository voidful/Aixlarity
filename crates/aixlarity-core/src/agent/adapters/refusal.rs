//! A protocol refusal is authoritative even when the text looks like a
//! successful answer or the same envelope includes a tool call. Never infer
//! a retryable outage from digits in a provider's refusal text.
use serde_json::Value;

#[derive(Debug, thiserror::Error)]
#[error("The provider declined the request.")]
pub(crate) struct Declined(pub usize, pub usize);

pub(super) fn check(value: &Value, input: usize, output: usize) -> anyhow::Result<()> {
    if refused(value) {
        return Err(Declined(input, output).into());
    }
    Ok(())
}

pub(super) fn refused(event: &Value) -> bool {
    let response = event.get("response").unwrap_or(event);
    let choice = &event["choices"][0];
    let refused_text = |v: &Value| v.as_str().is_some_and(|s| !s.trim().is_empty());
    let items = response["output"].as_array().into_iter().flatten();
    let parts = |item: &Value| {
        item["content"]
            .as_array()
            .is_some_and(|v| v.iter().any(|p| p["type"] == "refusal"))
    };
    choice["finish_reason"] == "content_filter"
        || refused_text(&choice["message"]["refusal"])
        || refused_text(&choice["delta"]["refusal"])
        || matches!(
            event["type"].as_str(),
            Some("response.refusal.delta" | "response.refusal.done")
        )
        || event["part"]["type"] == "refusal"
        || parts(&event["item"])
        || response["incomplete_details"]["reason"] == "content_filter"
        || items.into_iter().any(parts)
        || event["stop_reason"] == "refusal"
        || event["delta"]["stop_reason"] == "refusal"
        || event["message"]["stop_reason"] == "refusal"
        || parts(event)
        || matches!(
            event["candidates"][0]["finishReason"].as_str(),
            Some(
                "SAFETY"
                    | "BLOCKLIST"
                    | "PROHIBITED_CONTENT"
                    | "SPII"
                    | "IMAGE_SAFETY"
                    | "RECITATION"
            )
        )
        || event["promptFeedback"]["blockReason"]
            .as_str()
            .is_some_and(|v| !v.is_empty() && v != "BLOCK_REASON_UNSPECIFIED")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn native_stops_outrank_both_text_and_actions() {
        for value in [
            json!({"choices":[{"message":{"refusal":"no","content":"ok","tool_calls":[{}]}}]}),
            json!({"choices":[{"finish_reason":"content_filter"}]}),
            json!({"output":[{"content":[{"type":"refusal"}]}]}),
            json!({"response":{"incomplete_details":{"reason":"content_filter"}}}),
            json!({"type":"response.refusal.delta"}),
            json!({"type":"message_delta","delta":{"stop_reason":"refusal"}}),
            json!({"stop_reason":"refusal"}),
            json!({"candidates":[{"finishReason":"SAFETY"}]}),
            json!({"promptFeedback":{"blockReason":"PROHIBITED_CONTENT"}}),
        ] {
            let error = check(&value, 6, 3).unwrap_err();
            assert_eq!(error.downcast_ref::<Declined>().unwrap().0, 6);
        }
        assert!(!refused(
            &json!({"choices":[{"message":{"refusal":null,"content":"Use a safeguard."},"finish_reason":"stop"}]})
        ));
        assert!(!refused(&json!({"candidates":[{"finishReason":"STOP"}]})));
    }
}
