//! Remote/HTTP API providers: OpenAI (and any OpenAI-compatible server incl. LM Studio),
//! Anthropic Messages API and Google Gemini API.

use super::{AiProvider, AiRequest, AiResponse, ProviderStatus};
use crate::hosting::http as h;
use crate::models::{AiProviderConfig, ProviderKind};
use crate::security::locality::provider_locality;
use crate::{AppError, Result};
use async_trait::async_trait;
use reqwest::{Client, RequestBuilder};
use serde_json::{json, Value};
use std::time::Instant;
use tokio_util::sync::CancellationToken;

fn apply_headers(mut b: RequestBuilder, cfg: &AiProviderConfig) -> RequestBuilder {
    for (k, v) in &cfg.options.custom_headers {
        b = b.header(k, v);
    }
    b
}

async fn cancellable<T>(cancel: &CancellationToken, fut: impl std::future::Future<Output = Result<T>>) -> Result<T> {
    tokio::select! {
        r = fut => r,
        _ = cancel.cancelled() => Err(AppError::Cancelled),
    }
}

fn require_model(model: Option<String>, provider: &str) -> Result<String> {
    model.ok_or_else(|| AppError::Invalid(format!("no model selected for {provider}")))
}

// ───────────────────────────── OpenAI / compatible ─────────────────────────────

pub struct OpenAiCompatible {
    cfg: AiProviderConfig,
    key: Option<String>,
    base: String,
    client: Client,
}

impl OpenAiCompatible {
    pub fn new(cfg: AiProviderConfig, key: Option<String>) -> Result<Self> {
        let base = cfg
            .endpoint
            .clone()
            .ok_or_else(|| AppError::Invalid("endpoint missing".into()))?
            .trim_end_matches('/')
            .to_string();
        // Accept both ".../v1" and server roots.
        let base = if base.ends_with("/v1") || base.contains("/v1/") || base.ends_with("/openai") { base } else { format!("{base}/v1") };
        let timeout = cfg.options.timeout_secs.unwrap_or(600);
        Ok(Self { client: h::client(timeout)?, cfg, key, base })
    }

    fn req(&self, method: reqwest::Method, path: &str) -> RequestBuilder {
        let mut b = self.client.request(method, format!("{}{}", self.base, path));
        if let Some(k) = &self.key {
            b = b.bearer_auth(k);
        }
        apply_headers(b, &self.cfg)
    }
}

#[async_trait]
impl AiProvider for OpenAiCompatible {
    fn config(&self) -> &AiProviderConfig {
        &self.cfg
    }

    async fn status(&self) -> Result<ProviderStatus> {
        let models = self.list_models().await;
        let locality = provider_locality(self.cfg.kind, self.cfg.endpoint.as_deref());
        Ok(match models {
            Ok(m) => ProviderStatus { available: true, authenticated: Some(true), locality: Some(locality), models: m, ..Default::default() },
            Err(e) => ProviderStatus { available: false, authenticated: matches!(e, AppError::Auth(_)).then_some(false), locality: Some(locality), message: Some(e.to_string()), ..Default::default() },
        })
    }

    async fn list_models(&self) -> Result<Vec<String>> {
        let r = h::send(&self.cfg.name, 2, || self.req(reqwest::Method::GET, "/models")).await?;
        let v: Value = r.json().await?;
        let mut models: Vec<String> = v
            .get("data")
            .and_then(|d| d.as_array())
            .map(|a| a.iter().filter_map(|m| m.get("id").and_then(|x| x.as_str()).map(String::from)).collect())
            .unwrap_or_default();
        models.sort();
        Ok(models)
    }

    async fn complete(&self, req: &AiRequest, cancel: CancellationToken) -> Result<AiResponse> {
        let model = require_model(self.model_for(req), &self.cfg.name)?;
        let mut body = json!({
            "model": model,
            "messages": [
                { "role": "system", "content": req.system },
                { "role": "user", "content": req.user }
            ],
        });
        let max = req.max_output_tokens.or(self.cfg.options.max_output_tokens);
        if self.cfg.kind == ProviderKind::Openai {
            if let Some(m) = max {
                body["max_completion_tokens"] = json!(m);
            }
            if req.json {
                body["response_format"] = json!({ "type": "json_object" });
            }
        } else {
            if let Some(m) = max {
                body["max_tokens"] = json!(m);
            }
            // Many compatible servers (incl. LM Studio) do not accept json_object; rely on the prompt.
        }
        if let Some(t) = req.temperature.or(self.cfg.options.temperature) {
            body["temperature"] = json!(t);
        }
        // Reasoning models only (opt-in per provider): documented `reasoning_effort`.
        if self.cfg.options.send_effort {
            if let Some(e) = req.effort {
                body["reasoning_effort"] = json!(e.as_str());
            }
        }
        let started = Instant::now();
        let v: Value = cancellable(&cancel, async {
            let r = h::send(&self.cfg.name, 2, || self.req(reqwest::Method::POST, "/chat/completions").json(&body)).await?;
            Ok(r.json::<Value>().await?)
        })
        .await?;
        let text = v
            .pointer("/choices/0/message/content")
            .and_then(|x| x.as_str())
            .ok_or_else(|| AppError::Ai(format!("{}: response had no message content", self.cfg.name)))?
            .to_string();
        Ok(AiResponse {
            text,
            model: v.get("model").and_then(|x| x.as_str()).unwrap_or(&model).to_string(),
            duration: started.elapsed(),
            input_tokens: v.pointer("/usage/prompt_tokens").and_then(|x| x.as_u64()),
            output_tokens: v.pointer("/usage/completion_tokens").and_then(|x| x.as_u64()),
        })
    }
}

// ───────────────────────────── Anthropic ─────────────────────────────

pub struct Anthropic {
    cfg: AiProviderConfig,
    key: String,
    base: String,
    client: Client,
}

impl Anthropic {
    pub fn new(cfg: AiProviderConfig, key: String) -> Result<Self> {
        let base = cfg.endpoint.clone().unwrap_or_else(|| "https://api.anthropic.com".into()).trim_end_matches('/').trim_end_matches("/v1").to_string();
        let timeout = cfg.options.timeout_secs.unwrap_or(600);
        Ok(Self { client: h::client(timeout)?, cfg, key, base })
    }
    fn req(&self, method: reqwest::Method, path: &str) -> RequestBuilder {
        let b = self
            .client
            .request(method, format!("{}{}", self.base, path))
            .header("x-api-key", &self.key)
            .header("anthropic-version", "2023-06-01");
        apply_headers(b, &self.cfg)
    }
}

#[async_trait]
impl AiProvider for Anthropic {
    fn config(&self) -> &AiProviderConfig {
        &self.cfg
    }
    async fn status(&self) -> Result<ProviderStatus> {
        Ok(match self.list_models().await {
            Ok(m) => ProviderStatus { available: true, authenticated: Some(true), locality: Some(crate::models::Locality::Remote), models: m, ..Default::default() },
            Err(e) => ProviderStatus { available: false, authenticated: matches!(e, AppError::Auth(_)).then_some(false), locality: Some(crate::models::Locality::Remote), message: Some(e.to_string()), ..Default::default() },
        })
    }
    async fn list_models(&self) -> Result<Vec<String>> {
        let r = h::send("Anthropic", 2, || self.req(reqwest::Method::GET, "/v1/models?limit=100")).await?;
        let v: Value = r.json().await?;
        Ok(v.get("data").and_then(|d| d.as_array()).map(|a| a.iter().filter_map(|m| m.get("id").and_then(|x| x.as_str()).map(String::from)).collect()).unwrap_or_default())
    }
    async fn complete(&self, req: &AiRequest, cancel: CancellationToken) -> Result<AiResponse> {
        let model = require_model(self.model_for(req), "Anthropic")?;
        // The system prompt is stable across chunks and reviews of a project: cache it.
        let mut body = json!({
            "model": model,
            "max_tokens": req.max_output_tokens.or(self.cfg.options.max_output_tokens).unwrap_or(8192),
            "system": [{ "type": "text", "text": req.system, "cache_control": { "type": "ephemeral" } }],
            "messages": [{ "role": "user", "content": req.user }],
        });
        if self.cfg.options.send_effort {
            if let Some(e) = req.effort {
                body["output_config"] = json!({ "effort": e.as_str() });
            }
        }
        if let Some(t) = req.temperature.or(self.cfg.options.temperature) {
            body["temperature"] = json!(t);
        }
        let started = Instant::now();
        let v: Value = cancellable(&cancel, async {
            let r = h::send("Anthropic", 2, || self.req(reqwest::Method::POST, "/v1/messages").json(&body)).await?;
            Ok(r.json::<Value>().await?)
        })
        .await?;
        let text: String = v
            .get("content")
            .and_then(|c| c.as_array())
            .map(|a| a.iter().filter(|b| b.get("type").and_then(|t| t.as_str()) == Some("text")).filter_map(|b| b.get("text").and_then(|t| t.as_str())).collect::<Vec<_>>().join(""))
            .unwrap_or_default();
        if text.is_empty() {
            return Err(AppError::Ai("Anthropic response contained no text".into()));
        }
        Ok(AiResponse {
            text,
            model: v.get("model").and_then(|x| x.as_str()).unwrap_or(&model).to_string(),
            duration: started.elapsed(),
            input_tokens: ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"]
                .iter()
                .filter_map(|k| v.pointer(&format!("/usage/{k}")).and_then(|x| x.as_u64()))
                .reduce(|a, b| a + b),
            output_tokens: v.pointer("/usage/output_tokens").and_then(|x| x.as_u64()),
        })
    }
}

// ───────────────────────────── Google Gemini ─────────────────────────────

pub struct Gemini {
    cfg: AiProviderConfig,
    key: String,
    base: String,
    client: Client,
}

impl Gemini {
    pub fn new(cfg: AiProviderConfig, key: String) -> Result<Self> {
        let base = cfg.endpoint.clone().unwrap_or_else(|| "https://generativelanguage.googleapis.com".into()).trim_end_matches('/').to_string();
        let timeout = cfg.options.timeout_secs.unwrap_or(600);
        Ok(Self { client: h::client(timeout)?, cfg, key, base })
    }
    fn req(&self, method: reqwest::Method, path: &str) -> RequestBuilder {
        let b = self.client.request(method, format!("{}{}", self.base, path)).header("x-goog-api-key", &self.key);
        apply_headers(b, &self.cfg)
    }
}

#[async_trait]
impl AiProvider for Gemini {
    fn config(&self) -> &AiProviderConfig {
        &self.cfg
    }
    async fn status(&self) -> Result<ProviderStatus> {
        Ok(match self.list_models().await {
            Ok(m) => ProviderStatus { available: true, authenticated: Some(true), locality: Some(crate::models::Locality::Remote), models: m, ..Default::default() },
            Err(e) => ProviderStatus { available: false, authenticated: matches!(e, AppError::Auth(_) | AppError::Forbidden(_)).then_some(false), locality: Some(crate::models::Locality::Remote), message: Some(e.to_string()), ..Default::default() },
        })
    }
    async fn list_models(&self) -> Result<Vec<String>> {
        let r = h::send("Gemini", 2, || self.req(reqwest::Method::GET, "/v1beta/models?pageSize=200")).await?;
        let v: Value = r.json().await?;
        Ok(v.get("models")
            .and_then(|d| d.as_array())
            .map(|a| {
                a.iter()
                    .filter(|m| m.get("supportedGenerationMethods").and_then(|s| s.as_array()).map(|s| s.iter().any(|x| x == "generateContent")).unwrap_or(true))
                    .filter_map(|m| m.get("name").and_then(|x| x.as_str()).map(|n| n.trim_start_matches("models/").to_string()))
                    .collect()
            })
            .unwrap_or_default())
    }
    async fn complete(&self, req: &AiRequest, cancel: CancellationToken) -> Result<AiResponse> {
        let model = require_model(self.model_for(req), "Gemini")?;
        let mut gen = json!({});
        if req.json {
            gen["responseMimeType"] = json!("application/json");
        }
        if let Some(m) = req.max_output_tokens.or(self.cfg.options.max_output_tokens) {
            gen["maxOutputTokens"] = json!(m);
        }
        if let Some(t) = req.temperature.or(self.cfg.options.temperature) {
            gen["temperature"] = json!(t);
        }
        let body = json!({
            "systemInstruction": { "parts": [{ "text": req.system }] },
            "contents": [{ "role": "user", "parts": [{ "text": req.user }] }],
            "generationConfig": gen,
        });
        let path = format!("/v1beta/models/{}:generateContent", urlencoding::encode(&model));
        let started = Instant::now();
        let v: Value = cancellable(&cancel, async {
            let r = h::send("Gemini", 2, || self.req(reqwest::Method::POST, &path).json(&body)).await?;
            Ok(r.json::<Value>().await?)
        })
        .await?;
        let text: String = v
            .pointer("/candidates/0/content/parts")
            .and_then(|p| p.as_array())
            .map(|a| a.iter().filter_map(|p| p.get("text").and_then(|t| t.as_str())).collect::<Vec<_>>().join(""))
            .unwrap_or_default();
        if text.is_empty() {
            let reason = v.pointer("/candidates/0/finishReason").or(v.pointer("/promptFeedback/blockReason")).map(|x| x.to_string()).unwrap_or_default();
            return Err(AppError::Ai(format!("Gemini returned no text {reason}")));
        }
        Ok(AiResponse {
            text,
            model,
            duration: started.elapsed(),
            input_tokens: v.pointer("/usageMetadata/promptTokenCount").and_then(|x| x.as_u64()),
            output_tokens: v.pointer("/usageMetadata/candidatesTokenCount").and_then(|x| x.as_u64()),
        })
    }
}
