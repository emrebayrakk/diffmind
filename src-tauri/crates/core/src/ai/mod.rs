//! AI provider integrations: CLI agents, remote APIs and local inference servers.

pub mod api;
pub mod cli;
pub mod local;

use crate::models::{AiProviderConfig, Locality, ProviderKind};
use crate::{AppError, Result};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub struct AiRequest {
    pub system: String,
    pub user: String,
    pub model: Option<String>,
    pub max_output_tokens: Option<u32>,
    pub temperature: Option<f64>,
    /// Ask for a JSON object where the provider supports it.
    pub json: bool,
    /// Desired reasoning effort; passed only to providers with a documented parameter.
    pub effort: Option<crate::review::effort::Effort>,
}

#[derive(Debug, Clone)]
pub struct AiResponse {
    pub text: String,
    pub model: String,
    pub duration: Duration,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    pub available: bool,
    pub installed: Option<bool>,
    pub executable_path: Option<String>,
    pub version: Option<String>,
    /// Some(true/false) when a documented, non-sensitive status command exists; None = unknown.
    pub authenticated: Option<bool>,
    pub auth_detail: Option<String>,
    pub locality: Option<Locality>,
    pub message: Option<String>,
    pub models: Vec<String>,
}

#[async_trait]
pub trait AiProvider: Send + Sync {
    fn config(&self) -> &AiProviderConfig;
    async fn status(&self) -> Result<ProviderStatus>;
    async fn list_models(&self) -> Result<Vec<String>>;
    async fn complete(&self, req: &AiRequest, cancel: CancellationToken) -> Result<AiResponse>;

    fn timeout(&self) -> Duration {
        Duration::from_secs(self.config().options.timeout_secs.unwrap_or(600).clamp(10, 3600))
    }
    fn model_for(&self, req: &AiRequest) -> Option<String> {
        req.model.clone().filter(|m| !m.trim().is_empty()).or_else(|| self.config().model.clone())
    }
    /// Approximate context window in tokens (used to budget chunks).
    fn context_window(&self) -> u32 {
        self.config().options.context_window.unwrap_or(match self.config().kind {
            ProviderKind::Ollama | ProviderKind::LmStudio | ProviderKind::LocalEndpoint => 8192,
            ProviderKind::OpenaiCompatible => 32_000,
            _ => 128_000,
        })
    }
}

pub type SharedAi = Arc<dyn AiProvider>;

/// Build a provider. `api_key` comes from the vault and stays inside the adapter.
pub fn build(cfg: AiProviderConfig, api_key: Option<String>) -> Result<SharedAi> {
    Ok(match cfg.kind {
        ProviderKind::Openai | ProviderKind::OpenaiCompatible | ProviderKind::LmStudio | ProviderKind::LocalEndpoint => {
            Arc::new(api::OpenAiCompatible::new(cfg, api_key)?)
        }
        ProviderKind::Anthropic => Arc::new(api::Anthropic::new(cfg, api_key.ok_or_else(|| AppError::Auth("Anthropic API key missing".into()))?)?),
        ProviderKind::Gemini => Arc::new(api::Gemini::new(cfg, api_key.ok_or_else(|| AppError::Auth("Gemini API key missing".into()))?)?),
        ProviderKind::Ollama => Arc::new(local::Ollama::new(cfg)?),
        ProviderKind::ClaudeCode | ProviderKind::GeminiCli | ProviderKind::CodexCli | ProviderKind::GenericCli => Arc::new(cli::CliAgent::new(cfg)),
    })
}

/// Extract the first complete JSON object from model text (handles ```json fences and prose).
pub fn extract_json_object(text: &str) -> Option<&str> {
    let t = text.trim();
    if let Some(start) = t.find("```") {
        let after = &t[start + 3..];
        let after = after.strip_prefix("json").or_else(|| after.strip_prefix("JSON")).unwrap_or(after);
        if let Some(end) = after.find("```") {
            let inner = after[..end].trim();
            if inner.starts_with('{') {
                return Some(inner);
            }
        }
    }
    let bytes = t.as_bytes();
    let start = t.find('{')?;
    let (mut depth, mut in_str, mut esc) = (0i32, false, false);
    for (i, &b) in bytes.iter().enumerate().skip(start) {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&t[start..=i]);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extracts_json() {
        assert_eq!(extract_json_object("Here:\n```json\n{\"a\":1}\n```\nbye"), Some("{\"a\":1}"));
        assert_eq!(extract_json_object("noise {\"a\":{\"b\":\"}\"}} tail"), Some("{\"a\":{\"b\":\"}\"}}"));
        assert_eq!(extract_json_object("no json"), None);
    }
}
