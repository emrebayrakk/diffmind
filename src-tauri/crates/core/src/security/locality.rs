//! Inference locality verification and privacy-policy enforcement.

use crate::models::{AiProviderConfig, AppSettings, Locality, PrivacyMode, ProviderKind};
use crate::{AppError, Result};
use std::net::IpAddr;

/// Classify an HTTP endpoint. Only loopback addresses count as local. LAN hosts are
/// "unverified" because traffic leaves this machine.
pub fn classify_endpoint(endpoint: &str) -> Locality {
    let Ok(url) = url::Url::parse(endpoint) else {
        return Locality::Unverified;
    };
    match url.host() {
        Some(url::Host::Domain(d)) => {
            let d = d.to_ascii_lowercase();
            if d == "localhost" || d.ends_with(".localhost") {
                Locality::Local
            } else {
                Locality::Remote
            }
        }
        Some(url::Host::Ipv4(ip)) => {
            if ip.is_loopback() {
                Locality::Local
            } else if ip.is_private() || ip.is_link_local() {
                Locality::Unverified
            } else {
                Locality::Remote
            }
        }
        Some(url::Host::Ipv6(ip)) => {
            if IpAddr::V6(ip).is_loopback() {
                Locality::Local
            } else {
                Locality::Unverified
            }
        }
        None => Locality::Unverified,
    }
}

/// Locality for a provider configuration. CLI agents are never "local": Claude Code, Gemini
/// CLI and Codex send prompts to remote model providers even though the executable is local.
pub fn provider_locality(kind: ProviderKind, endpoint: Option<&str>) -> Locality {
    match kind {
        ProviderKind::ClaudeCode | ProviderKind::GeminiCli | ProviderKind::CodexCli => Locality::Remote,
        ProviderKind::GenericCli => Locality::Unverified,
        ProviderKind::Openai | ProviderKind::Anthropic | ProviderKind::Gemini => Locality::Remote,
        ProviderKind::OpenaiCompatible | ProviderKind::Ollama | ProviderKind::LmStudio | ProviderKind::LocalEndpoint => {
            endpoint.map(classify_endpoint).unwrap_or(Locality::Unverified)
        }
    }
}

/// Enforce privacy mode and consent before any source code is sent to a provider.
pub fn ensure_allowed(provider: &AiProviderConfig, settings: &AppSettings) -> Result<()> {
    let loc = provider_locality(provider.kind, provider.endpoint.as_deref());
    if settings.privacy_mode == PrivacyMode::StrictLocal && loc != Locality::Local {
        return Err(AppError::Privacy(format!(
            "Strict Local Inference Mode is on; provider \"{}\" is not a verified local endpoint",
            provider.name
        )));
    }
    if loc != Locality::Local && !settings.remote_consents.iter().any(|id| id == &provider.id) {
        return Err(AppError::Privacy(format!(
            "Provider \"{}\" sends code context to a remote service. Grant consent for it in AI Management before reviewing.",
            provider.name
        )));
    }
    if provider.kind == ProviderKind::GenericCli {
        let ack = provider.options.generic.as_ref().map(|g| g.remote_acknowledged).unwrap_or(false);
        if !ack {
            return Err(AppError::Privacy(format!(
                "Custom CLI \"{}\" requires explicit approval (it cannot be verified as read-only or local)",
                provider.name
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn classifies() {
        assert_eq!(classify_endpoint("http://localhost:11434"), Locality::Local);
        assert_eq!(classify_endpoint("http://127.0.0.1:1234/v1"), Locality::Local);
        assert_eq!(classify_endpoint("http://[::1]:8080"), Locality::Local);
        assert_eq!(classify_endpoint("http://192.168.1.20:11434"), Locality::Unverified);
        assert_eq!(classify_endpoint("https://api.openai.com/v1"), Locality::Remote);
        assert_eq!(classify_endpoint("http://localhost.evil.com"), Locality::Remote);
        assert_eq!(classify_endpoint("not a url"), Locality::Unverified);
    }
    #[test]
    fn cli_agents_are_remote() {
        assert_eq!(provider_locality(ProviderKind::ClaudeCode, None), Locality::Remote);
        assert_eq!(provider_locality(ProviderKind::Ollama, Some("http://localhost:11434")), Locality::Local);
    }
}
