//! A short, one-shot measurement. No retries, redirects, provider fallback
//! or tools. Raw HTTP bodies and authentication data never go in a report.

use super::profile::{bad, Kind, Profile};
use super::redact;
use reqwest::header::HeaderValue;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    io,
    time::{Duration, Instant},
};

const MAX_REPLY: usize = 512 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fault {
    Timeout,
    Unreachable,
    Unauthorised,
    RateLimit,
    Http,
    InvalidReply,
    Oversize,
}

impl Fault {
    pub fn label(self, zh: bool) -> &'static str {
        let (tw, en) = match self {
            Self::Timeout => ("等候回應逾時", "Response timed out"),
            Self::Unreachable => ("無法連線到服務商", "Could not connect"),
            Self::Unauthorised => ("請檢查金鑰與存取權限", "Check the API key and permissions"),
            Self::RateLimit => ("服務商限制用量", "Provider rate limit"),
            Self::Http => ("服務商拒絕這次請求", "HTTP request failed"),
            Self::InvalidReply => ("無法解讀回應格式", "Invalid response format"),
            Self::Oversize => ("回應超過大小上限", "Response size limit exceeded"),
        };
        if zh {
            tw
        } else {
            en
        }
    }
}

#[derive(Default)]
pub(super) struct Reply {
    pub model: Option<String>,
    pub header_model: Option<String>,
    pub request_id: Option<String>,
    pub text: String,
    pub tokens: Option<u64>,
    pub latency_ms: u64,
    pub fault: Option<Fault>,
    pub status: Option<u16>,
    pub truncated: bool,
    pub refused: bool,
    pub plain_completion: bool,
}

pub(super) struct Connection {
    client: reqwest::Client,
    url: reqwest::Url,
    profile: Profile,
    credential: Option<String>,
}

impl Connection {
    pub fn open(profile: &Profile) -> io::Result<Self> {
        let missing = || {
            bad("Set the selected profile's API key environment variable before running a live check.")
        };
        let credential = profile
            .key_env
            .as_deref()
            .map(|name| {
                std::env::var(name)
                    .ok()
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .ok_or_else(missing)
            })
            .transpose()?;
        Self::with_credential(profile, credential)
    }

    pub(super) fn with_credential(
        profile: &Profile,
        credential: Option<String>,
    ) -> io::Result<Self> {
        let url = profile.endpoint()?;
        if let Some(secret) = &credential {
            if secret.is_empty()
                || secret.len() > 8192
                || HeaderValue::from_str(secret).is_err()
                || profile.model.contains(secret)
                || url.as_str().contains(secret)
            {
                return Err(bad("Invalid API credential or model setting."));
            }
        }
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(45))
            .no_proxy()
            .build()
            .map_err(|_| bad("Cannot prepare the model connection."))?;
        Ok(Self {
            client,
            url,
            profile: profile.clone(),
            credential,
        })
    }

    pub(super) fn clean(&self, s: &str) -> String {
        self.credential
            .as_deref()
            .map_or_else(|| s.to_owned(), |key| s.replace(key, "[REDACTED]"))
    }

    pub async fn complete(&self, prompt: &str, max_tokens: u32) -> Reply {
        self.complete_with_system(prompt, max_tokens, None).await
    }

    pub(super) async fn classify(&self, instruction: &str, data: &str) -> Reply {
        self.complete_with_system(data, 64, Some(instruction)).await
    }

    async fn complete_with_system(
        &self,
        prompt: &str,
        max_tokens: u32,
        system: Option<&str>,
    ) -> Reply {
        let start = Instant::now();
        let mut reply = Reply::default();
        if let Err(fault) = self.send(prompt, max_tokens, system, &mut reply).await {
            reply.fault = Some(fault);
        }
        reply.latency_ms = (start.elapsed().as_millis() as u64).max(1);
        reply
    }

    async fn send(
        &self,
        prompt: &str,
        max_tokens: u32,
        system: Option<&str>,
        out: &mut Reply,
    ) -> Result<(), Fault> {
        let anthropic = self.profile.kind == Kind::Anthropic;
        let mut body = json!({
            "model": self.profile.model,
            "messages": [{"role":"user","content": self.clean(prompt)}],
        });
        if let Some(instruction) = system {
            body["messages"] = json!([
                {"role":"system","content":instruction},
                {"role":"user","content":self.clean(prompt)},
            ]);
            body["temperature"] = json!(0);
        }
        if anthropic || self.profile.id != "openai" {
            body["max_tokens"] = json!(max_tokens);
        } else {
            body["max_completion_tokens"] = json!(max_tokens);
        }
        let mut request = self.client.post(self.url.clone()).json(&body);
        if anthropic {
            request = request.header("anthropic-version", "2023-06-01");
        }
        if let Some(key) = &self.credential {
            request = if anthropic {
                request.header("x-api-key", key)
            } else {
                request.bearer_auth(key)
            };
        }
        let classify = |e: reqwest::Error| {
            if e.is_timeout() {
                Fault::Timeout
            } else {
                Fault::Unreachable
            }
        };
        let mut response = request.send().await.map_err(classify)?;
        let status = response.status();
        out.status = Some(status.as_u16());
        let id = |s: &str| redact(&self.clean(s), 200);
        let header = |names: &[&str]| {
            names.iter().find_map(|key| {
                response
                    .headers()
                    .get(*key)
                    .and_then(|v| v.to_str().ok())
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .map(id)
            })
        };
        out.request_id = header(&["x-request-id", "request-id", "x-amzn-requestid", "cf-ray"]);
        out.header_model = header(&["openai-model", "x-served-model", "x-model"]);
        if !status.is_success() {
            return Err(match status.as_u16() {
                401 | 403 => Fault::Unauthorised,
                429 => Fault::RateLimit,
                _ => Fault::Http,
            });
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(classify)? {
            if bytes.len() + chunk.len() > MAX_REPLY {
                return Err(Fault::Oversize);
            }
            bytes.extend_from_slice(&chunk);
        }
        let text = std::str::from_utf8(&bytes).map_err(|_| Fault::InvalidReply)?;
        let value = super::unique_json(text).ok_or(Fault::InvalidReply)?;
        if !value["error"].is_null() {
            return Err(Fault::InvalidReply);
        }
        let field = |value: &Value| {
            value
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(id)
        };
        out.model = field(&value["model"]);
        out.request_id = out
            .request_id
            .take()
            .or_else(|| field(&value["request_id"]))
            .or_else(|| field(&value["id"]));
        let raw = if anthropic {
            out.tokens = value["usage"]["output_tokens"].as_u64();
            out.truncated = value["stop_reason"] == "max_tokens";
            out.refused = value["stop_reason"] == "refusal";
            value["content"]
                .as_array()
                .ok_or(Fault::InvalidReply)?
                .iter()
                .filter(|part| part["type"] == "text")
                .filter_map(|part| part["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            let choice = &value["choices"][0];
            let msg = &choice["message"];
            out.plain_completion = value["choices"].as_array().is_some_and(|v| v.len() == 1)
                && choice["finish_reason"] == "stop"
                && msg["tool_calls"].is_null()
                && msg["function_call"].is_null()
                && msg["refusal"].is_null();
            out.truncated = choice["finish_reason"] == "length";
            out.tokens = value["usage"]["completion_tokens"].as_u64();
            let refusal = msg["refusal"].as_str().filter(|s| !s.trim().is_empty());
            out.refused = choice["finish_reason"] == "content_filter" || refusal.is_some();
            msg["content"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or(refusal)
                .unwrap_or("")
                .to_owned()
        };
        if raw.trim().is_empty() && !out.refused {
            return Err(Fault::InvalidReply);
        }
        out.text = self.clean(&raw);
        Ok(())
    }
}
