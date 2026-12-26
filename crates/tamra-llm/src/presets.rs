//! Zero-jargon cloud and local-server provider presets with verified context windows.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Anthropic,
    OpenaiCompat,
    Gemini,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetModel {
    pub id: String,
    pub label: String,
    pub context_window: u32,
    pub supports_thinking: bool,
    pub recommended: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderPreset {
    pub id: String,
    pub label: String,
    pub kind: ProviderKind,
    pub base_url: String,
    pub requires_api_key: bool,
    pub is_local_server: bool,
    pub key_help_url: Option<String>,
    pub models: Vec<PresetModel>,
}

pub fn cloud_presets() -> Vec<ProviderPreset> {
    vec![
        ProviderPreset {
            id: "anthropic".into(),
            label: "Anthropic Claude".into(),
            kind: ProviderKind::Anthropic,
            base_url: "https://api.anthropic.com".into(),
            requires_api_key: true,
            is_local_server: false,
            key_help_url: Some("https://console.anthropic.com/settings/keys".into()),
            models: vec![
                PresetModel {
                    id: "claude-sonnet-4-6".into(),
                    label: "Claude Sonnet 4.6 (Balanced)".into(),
                    context_window: 200_000,
                    supports_thinking: true,
                    recommended: true,
                },
                PresetModel {
                    id: "claude-opus-4-6".into(),
                    label: "Claude Opus 4.6 (Deep Reasoning)".into(),
                    context_window: 200_000,
                    supports_thinking: true,
                    recommended: false,
                },
                PresetModel {
                    id: "claude-haiku-4-5".into(),
                    label: "Claude Haiku 4.5 (Fast)".into(),
                    context_window: 200_000,
                    supports_thinking: false,
                    recommended: false,
                },
            ],
        },
        ProviderPreset {
            id: "openai".into(),
            label: "OpenAI".into(),
            kind: ProviderKind::OpenaiCompat,
            base_url: "https://api.openai.com/v1".into(),
            requires_api_key: true,
            is_local_server: false,
            key_help_url: Some("https://platform.openai.com/api-keys".into()),
            models: vec![
                PresetModel {
                    id: "gpt-4.1".into(),
                    label: "GPT-4.1 (High Precision)".into(),
                    context_window: 1_000_000,
                    supports_thinking: false,
                    recommended: true,
                },
                PresetModel {
                    id: "gpt-4.1-mini".into(),
                    label: "GPT-4.1 mini (Fast & Low Cost)".into(),
                    context_window: 1_000_000,
                    supports_thinking: false,
                    recommended: false,
                },
                PresetModel {
                    id: "o4-mini".into(),
                    label: "o4-mini (Reasoning)".into(),
                    context_window: 200_000,
                    supports_thinking: true,
                    recommended: false,
                },
            ],
        },
        ProviderPreset {
            id: "gemini".into(),
            label: "Google Gemini".into(),
            kind: ProviderKind::Gemini,
            base_url: "https://generativelanguage.googleapis.com".into(),
            requires_api_key: true,
            is_local_server: false,
            key_help_url: Some("https://aistudio.google.com/apikey".into()),
            models: vec![
                PresetModel {
                    id: "gemini-2.5-pro".into(),
                    label: "Gemini 2.5 Pro (Long Context & Thai)".into(),
                    context_window: 1_000_000,
                    supports_thinking: true,
                    recommended: true,
                },
                PresetModel {
                    id: "gemini-2.5-flash".into(),
                    label: "Gemini 2.5 Flash (Fast)".into(),
                    context_window: 1_000_000,
                    supports_thinking: true,
                    recommended: false,
                },
            ],
        },
        ProviderPreset {
            id: "openrouter".into(),
            label: "OpenRouter".into(),
            kind: ProviderKind::OpenaiCompat,
            base_url: "https://openrouter.ai/api/v1".into(),
            requires_api_key: true,
            is_local_server: false,
            key_help_url: Some("https://openrouter.ai/keys".into()),
            models: vec![PresetModel {
                id: "anthropic/claude-sonnet-4".into(),
                label: "Claude Sonnet 4 (via OpenRouter)".into(),
                context_window: 200_000,
                supports_thinking: false,
                recommended: true,
            }],
        },
        ProviderPreset {
            id: "ollama".into(),
            label: "Ollama (Local Server)".into(),
            kind: ProviderKind::OpenaiCompat,
            base_url: "http://localhost:11434/v1".into(),
            requires_api_key: false,
            is_local_server: true,
            key_help_url: None,
            models: vec![PresetModel {
                id: "qwen3:8b".into(),
                label: "Qwen3 8B (Local)".into(),
                context_window: 32_768,
                supports_thinking: true,
                recommended: true,
            }],
        },
        ProviderPreset {
            id: "lmstudio".into(),
            label: "LM Studio (Local Server)".into(),
            kind: ProviderKind::OpenaiCompat,
            base_url: "http://localhost:1234/v1".into(),
            requires_api_key: false,
            is_local_server: true,
            key_help_url: None,
            models: vec![PresetModel {
                id: "local-model".into(),
                label: "Loaded LM Studio Model".into(),
                context_window: 32_768,
                supports_thinking: false,
                recommended: true,
            }],
        },
    ]
}

pub fn find_preset(id: &str) -> Option<ProviderPreset> {
    cloud_presets().into_iter().find(|p| p.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_include_all_major_providers_with_valid_urls() {
        let presets = cloud_presets();
        let ids: Vec<&str> = presets.iter().map(|p| p.id.as_str()).collect();
        for required in ["anthropic", "openai", "gemini", "openrouter", "ollama", "lmstudio"] {
            assert!(ids.contains(&required), "missing preset {required}");
        }
        for preset in presets {
            assert!(
                preset.base_url.starts_with("https://") || preset.base_url.starts_with("http://")
            );
            assert!(!preset.models.is_empty());
            assert!(preset.models.iter().all(|m| m.context_window >= 8_192));
        }
    }
}
