//! Typed Tamra 2.0 settings with automatic backward-compatible migration from v1 SQLite values.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{ErrorCode, TamraError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AppTheme {
    #[default]
    StudioLight,
    StudioDark,
    WarmPaper,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AppLanguage {
    #[default]
    Auto,
    En,
    Th,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub mode: String, // "local" | "api"
    pub local_model_id: Option<String>,
    pub local_context: String,
    pub api_preset: String,
    pub api_provider: String,
    pub api_model: String,
    pub api_base_url: String,
    pub language: AppLanguage,
    pub theme: AppTheme,
    pub accent: String,
    pub text_size: String,
    pub spacing: String,
    pub ask_before_delete: bool,
    pub mcp_enabled: bool,
    pub auto_update: bool,
    pub memory_evict_secs: u64,
    pub export_paper: String,
    pub export_orientation: String,
    pub export_margin_mm: i64,
    pub export_font_pt: i64,
    pub export_org: String,
    pub export_note: String,
    pub export_logo: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: "local".into(),
            local_model_id: None,
            local_context: "auto".into(),
            api_preset: "anthropic".into(),
            api_provider: "anthropic".into(),
            api_model: "claude-sonnet-4-6".into(),
            api_base_url: "https://api.anthropic.com".into(),
            language: AppLanguage::Auto,
            theme: AppTheme::StudioLight,
            accent: "indigo".into(),
            text_size: "default".into(),
            spacing: "comfortable".into(),
            ask_before_delete: true,
            mcp_enabled: false,
            auto_update: true,
            memory_evict_secs: 300,
            export_paper: "a4".into(),
            export_orientation: "portrait".into(),
            export_margin_mm: 20,
            export_font_pt: 11,
            export_org: String::new(),
            export_note: String::new(),
            export_logo: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SettingsPatch {
    pub mode: Option<String>,
    pub local_model_id: Option<Option<String>>,
    pub local_context: Option<String>,
    pub api_preset: Option<String>,
    pub api_provider: Option<String>,
    pub api_model: Option<String>,
    pub api_base_url: Option<String>,
    pub language: Option<AppLanguage>,
    pub theme: Option<AppTheme>,
    pub accent: Option<String>,
    pub text_size: Option<String>,
    pub spacing: Option<String>,
    pub ask_before_delete: Option<bool>,
    pub mcp_enabled: Option<bool>,
    pub auto_update: Option<bool>,
    pub memory_evict_secs: Option<u64>,
    pub export_paper: Option<String>,
    pub export_orientation: Option<String>,
    pub export_margin_mm: Option<i64>,
    pub export_font_pt: Option<i64>,
    pub export_org: Option<String>,
    pub export_note: Option<String>,
    pub export_logo: Option<bool>,
}

impl Settings {
    /// Load settings from raw SQLite JSON map, transparently mapping v1 keys/values:
    /// - `theme: "light"` -> `StudioLight`, `"dark"` -> `StudioDark`
    /// - `accent: "orange"` -> `"rust"`
    /// - legacy unverified default `api_model: "claude-sonnet-5-5"` -> `"claude-sonnet-4-6"`
    pub fn from_raw_map(raw: &BTreeMap<String, Value>) -> Self {
        let mut s = Self::default();
        if let Some(v) = raw.get("mode").and_then(Value::as_str) {
            if v == "local" || v == "api" {
                s.mode = v.to_string();
            }
        }
        if let Some(v) = raw.get("local_model_id") {
            s.local_model_id = v.as_str().filter(|x| !x.is_empty()).map(str::to_string);
        }
        if let Some(v) = raw.get("local_context").and_then(Value::as_str) {
            if ["auto", "8192", "16384", "32768", "65536"].contains(&v) {
                s.local_context = v.to_string();
            }
        }
        if let Some(v) = raw.get("api_preset").and_then(Value::as_str) {
            if !v.is_empty() {
                s.api_preset = v.to_string();
            }
        }
        if let Some(v) = raw.get("api_provider").and_then(Value::as_str) {
            if !v.is_empty() {
                s.api_provider = v.to_string();
            }
        }
        if let Some(v) = raw.get("api_model").and_then(Value::as_str) {
            if v == "claude-sonnet-5-5" {
                s.api_model = "claude-sonnet-4-6".into();
            } else if !v.is_empty() {
                s.api_model = v.to_string();
            }
        }
        if let Some(v) = raw.get("api_base_url").and_then(Value::as_str) {
            s.api_base_url = v.to_string();
        }
        if let Some(v) = raw.get("language").and_then(Value::as_str) {
            s.language = match v {
                "en" => AppLanguage::En,
                "th" => AppLanguage::Th,
                _ => AppLanguage::Auto,
            };
        }
        if let Some(v) = raw.get("theme").and_then(Value::as_str) {
            s.theme = match v {
                "dark" | "studio_dark" => AppTheme::StudioDark,
                "warm_paper" => AppTheme::WarmPaper,
                _ => AppTheme::StudioLight,
            };
        }
        if let Some(v) = raw.get("accent").and_then(Value::as_str) {
            let mapped = if v == "orange" { "rust" } else { v };
            if ["indigo", "rust", "green", "blue", "purple", "slate"].contains(&mapped) {
                s.accent = mapped.to_string();
            }
        }
        if let Some(v) = raw.get("text_size").and_then(Value::as_str) {
            if ["small", "default", "large"].contains(&v) {
                s.text_size = v.to_string();
            }
        }
        if let Some(v) = raw.get("spacing").and_then(Value::as_str) {
            if ["comfortable", "compact"].contains(&v) {
                s.spacing = v.to_string();
            }
        }
        if let Some(v) = raw.get("ask_before_delete").and_then(Value::as_bool) {
            s.ask_before_delete = v;
        }
        if let Some(v) = raw.get("mcp_enabled").and_then(Value::as_bool) {
            s.mcp_enabled = v;
        }
        if let Some(v) = raw.get("auto_update").and_then(Value::as_bool) {
            s.auto_update = v;
        }
        if let Some(v) = raw.get("memory_evict_secs").and_then(Value::as_u64) {
            s.memory_evict_secs = v.clamp(30, 3600);
        }
        if let Some(v) = raw.get("export_paper").and_then(Value::as_str) {
            if v == "a4" || v == "letter" {
                s.export_paper = v.to_string();
            }
        }
        if let Some(v) = raw.get("export_orientation").and_then(Value::as_str) {
            if v == "portrait" || v == "landscape" {
                s.export_orientation = v.to_string();
            }
        }
        if let Some(v) = raw.get("export_margin_mm").and_then(Value::as_i64) {
            s.export_margin_mm = v.clamp(10, 40);
        }
        if let Some(v) = raw.get("export_font_pt").and_then(Value::as_i64) {
            s.export_font_pt = v.clamp(9, 16);
        }
        if let Some(v) = raw.get("export_org").and_then(Value::as_str) {
            s.export_org = v.chars().take(200).collect();
        }
        if let Some(v) = raw.get("export_note").and_then(Value::as_str) {
            s.export_note = v.chars().take(500).collect();
        }
        if let Some(v) = raw.get("export_logo").and_then(Value::as_bool) {
            s.export_logo = v;
        }
        s
    }

    pub fn validate_and_diff(&self, patch: &SettingsPatch) -> Result<BTreeMap<String, Value>, TamraError> {
        let mut out = BTreeMap::new();
        if let Some(mode) = &patch.mode {
            if mode != "local" && mode != "api" {
                return Err(TamraError::with_detail(ErrorCode::InvalidSettings, "mode must be local or api"));
            }
            out.insert("mode".into(), json!(mode));
        }
        if let Some(lm) = &patch.local_model_id {
            out.insert("local_model_id".into(), json!(lm));
        }
        if let Some(ctx) = &patch.local_context {
            if !["auto", "8192", "16384", "32768", "65536"].contains(&ctx.as_str()) {
                return Err(TamraError::with_detail(ErrorCode::InvalidSettings, "invalid local_context"));
            }
            out.insert("local_context".into(), json!(ctx));
        }
        if let Some(preset) = &patch.api_preset {
            out.insert("api_preset".into(), json!(preset));
        }
        if let Some(provider) = &patch.api_provider {
            out.insert("api_provider".into(), json!(provider));
        }
        if let Some(model) = &patch.api_model {
            if model.trim().is_empty() {
                return Err(TamraError::with_detail(ErrorCode::InvalidSettings, "api_model cannot be empty"));
            }
            out.insert("api_model".into(), json!(model.trim()));
        }
        if let Some(url) = &patch.api_base_url {
            if !url.is_empty() && !url.starts_with("http://") && !url.starts_with("https://") {
                return Err(TamraError::with_detail(ErrorCode::InvalidSettings, "api_base_url must be http(s)"));
            }
            out.insert("api_base_url".into(), json!(url.trim()));
        }
        if let Some(lang) = patch.language {
            out.insert("language".into(), serde_json::to_value(lang).unwrap());
        }
        if let Some(theme) = patch.theme {
            out.insert("theme".into(), serde_json::to_value(theme).unwrap());
        }
        if let Some(accent) = &patch.accent {
            if !["indigo", "rust", "green", "blue", "purple", "slate"].contains(&accent.as_str()) {
                return Err(TamraError::with_detail(ErrorCode::InvalidSettings, "invalid accent"));
            }
            out.insert("accent".into(), json!(accent));
        }
        if let Some(ts) = &patch.text_size {
            out.insert("text_size".into(), json!(ts));
        }
        if let Some(sp) = &patch.spacing {
            out.insert("spacing".into(), json!(sp));
        }
        if let Some(v) = patch.ask_before_delete {
            out.insert("ask_before_delete".into(), json!(v));
        }
        if let Some(v) = patch.mcp_enabled {
            out.insert("mcp_enabled".into(), json!(v));
        }
        if let Some(v) = patch.auto_update {
            out.insert("auto_update".into(), json!(v));
        }
        if let Some(v) = patch.memory_evict_secs {
            if !(30..=3600).contains(&v) {
                return Err(TamraError::with_detail(ErrorCode::InvalidSettings, "memory_evict_secs out of range"));
            }
            out.insert("memory_evict_secs".into(), json!(v));
        }
        if let Some(v) = &patch.export_paper {
            out.insert("export_paper".into(), json!(v));
        }
        if let Some(v) = &patch.export_orientation {
            out.insert("export_orientation".into(), json!(v));
        }
        if let Some(v) = patch.export_margin_mm {
            if !(10..=40).contains(&v) {
                return Err(TamraError::with_detail(ErrorCode::InvalidSettings, "export_margin_mm must be 10..40"));
            }
            out.insert("export_margin_mm".into(), json!(v));
        }
        if let Some(v) = patch.export_font_pt {
            if !(9..=16).contains(&v) {
                return Err(TamraError::with_detail(ErrorCode::InvalidSettings, "export_font_pt must be 9..16"));
            }
            out.insert("export_font_pt".into(), json!(v));
        }
        if let Some(v) = &patch.export_org {
            out.insert("export_org".into(), json!(v.chars().take(200).collect::<String>()));
        }
        if let Some(v) = &patch.export_note {
            out.insert("export_note".into(), json!(v.chars().take(500).collect::<String>()));
        }
        if let Some(v) = patch.export_logo {
            out.insert("export_logo".into(), json!(v));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_v1_theme_accent_and_model_defaults() {
        let mut raw = BTreeMap::new();
        raw.insert("theme".into(), json!("dark"));
        raw.insert("accent".into(), json!("orange"));
        raw.insert("api_model".into(), json!("claude-sonnet-5-5"));
        raw.insert("language".into(), json!("th"));
        let s = Settings::from_raw_map(&raw);
        assert_eq!(s.theme, AppTheme::StudioDark);
        assert_eq!(s.accent, "rust");
        assert_eq!(s.api_model, "claude-sonnet-4-6");
        assert_eq!(s.language, AppLanguage::Th);
    }
}
