//! Ollama native API (LM Studio and generic local endpoints use the OpenAI-compatible adapter).

use super::{AiProvider, AiRequest, AiResponse, ProviderStatus};
use crate::hosting::http as h;
use crate::models::AiProviderConfig;
use crate::security::locality::provider_locality;
use crate::{AppError, Result};
use async_trait::async_trait;
use reqwest::Client;
use serde_json::{json, Value};
use std::time::Instant;
use tokio_util::sync::CancellationToken;

pub struct Ollama {
    cfg: AiProviderConfig,
    base: String,
    client: Client,
}

impl Ollama {
    pub fn new(cfg: AiProviderConfig) -> Result<Self> {
        let base = cfg.endpoint.clone().unwrap_or_else(|| "http://localhost:11434".into()).trim_end_matches('/').to_string();
        let timeout = cfg.options.timeout_secs.unwrap_or(900);
        Ok(Self { client: h::client(timeout)?, cfg, base })
    }
}

#[async_trait]
impl AiProvider for Ollama {
    fn config(&self) -> &AiProviderConfig {
        &self.cfg
    }

    async fn status(&self) -> Result<ProviderStatus> {
        let locality = provider_locality(self.cfg.kind, Some(&self.base));
        let version = match h::send("Ollama", 1, || self.client.get(format!("{}/api/version", self.base))).await {
            Ok(r) => r.json::<Value>().await.ok().and_then(|v| v.get("version").and_then(|x| x.as_str()).map(String::from)),
            Err(e) => {
                return Ok(ProviderStatus { available: false, locality: Some(locality), message: Some(format!("Ollama is not reachable at {}: {e}", self.base)), ..Default::default() })
            }
        };
        let models = self.list_models().await.unwrap_or_default();
        Ok(ProviderStatus { available: true, version, locality: Some(locality), authenticated: None, models, ..Default::default() })
    }

    async fn list_models(&self) -> Result<Vec<String>> {
        let r = h::send("Ollama", 2, || self.client.get(format!("{}/api/tags", self.base))).await?;
        let v: Value = r.json().await?;
        Ok(v.get("models").and_then(|m| m.as_array()).map(|a| a.iter().filter_map(|m| m.get("name").and_then(|x| x.as_str()).map(String::from)).collect()).unwrap_or_default())
    }

    async fn complete(&self, req: &AiRequest, cancel: CancellationToken) -> Result<AiResponse> {
        let model = self.model_for(req).ok_or_else(|| AppError::Invalid("no Ollama model selected".into()))?;
        let mut options = json!({ "num_ctx": self.context_window() });
        if let Some(t) = req.temperature.or(self.cfg.options.temperature) {
            options["temperature"] = json!(t);
        }
        if let Some(m) = req.max_output_tokens.or(self.cfg.options.max_output_tokens) {
            options["num_predict"] = json!(m);
        }
        let mut body = json!({
            "model": model,
            "stream": false,
            "messages": [
                { "role": "system", "content": req.system },
                { "role": "user", "content": req.user }
            ],
            "options": options,
        });
        if req.json {
            body["format"] = json!("json");
        }
        let started = Instant::now();
        let v: Value = tokio::select! {
            r = async {
                let r = h::send("Ollama", 1, || self.client.post(format!("{}/api/chat", self.base)).json(&body)).await?;
                Ok::<Value, AppError>(r.json::<Value>().await?)
            } => r?,
            _ = cancel.cancelled() => return Err(AppError::Cancelled),
        };
        let text = v.pointer("/message/content").and_then(|x| x.as_str()).unwrap_or_default().to_string();
        if text.is_empty() {
            return Err(AppError::Ai("Ollama returned an empty response".into()));
        }
        Ok(AiResponse {
            text,
            model,
            duration: started.elapsed(),
            input_tokens: v.get("prompt_eval_count").and_then(|x| x.as_u64()),
            output_tokens: v.get("eval_count").and_then(|x| x.as_u64()),
        })
    }
}
