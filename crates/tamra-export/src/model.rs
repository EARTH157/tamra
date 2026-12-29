use chrono::Utc;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Docx,
    Pdf,
    Typst,
    Markdown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportPageSettings {
    #[serde(default = "default_paper")]
    pub paper: String, // "a4" | "letter"
    #[serde(default = "default_orientation")]
    pub orientation: String, // "portrait" | "landscape"
    #[serde(default = "default_margin")]
    pub margin_mm: u16,
    #[serde(default = "default_font_pt")]
    pub font_pt: u16,
}

fn default_paper() -> String {
    "a4".into()
}
fn default_orientation() -> String {
    "portrait".into()
}
fn default_margin() -> u16 {
    20
}
fn default_font_pt() -> u16 {
    11
}

impl Default for ExportPageSettings {
    fn default() -> Self {
        Self {
            paper: default_paper(),
            orientation: default_orientation(),
            margin_mm: default_margin(),
            font_pt: default_font_pt(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportHeader {
    #[serde(default)]
    pub org: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportSource {
    pub n: i64,
    pub file: String,
    #[serde(default)]
    pub label: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportDraftItem {
    pub sentence: String,
    pub verdict: String,
    #[serde(default)]
    pub explanation: String,
    #[serde(default)]
    pub cited_sources: Vec<i64>,
    #[serde(default)]
    pub number_warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportDocument {
    #[serde(default = "default_lang")]
    pub language: String, // "en" | "th"
    pub title: String,
    #[serde(default)]
    pub question: String,
    pub answer: String,
    #[serde(default = "default_date")]
    pub generated_at: String,
    #[serde(default = "default_version")]
    pub app_version: String,
    #[serde(default)]
    pub page: ExportPageSettings,
    #[serde(default)]
    pub header: ExportHeader,
    #[serde(default)]
    pub sources: Vec<ExportSource>,
    #[serde(default)]
    pub draft_verdicts: Vec<ExportDraftItem>,
}

fn default_lang() -> String {
    "en".into()
}
fn default_date() -> String {
    Utc::now().format("%Y-%m-%d").to_string()
}
fn default_version() -> String {
    env!("CARGO_PKG_VERSION").into()
}

impl ExportDocument {
    pub fn footer_text(&self) -> String {
        if self.language == "th" {
            format!("สร้างด้วย Tamra {} · {}", self.app_version, self.generated_at)
        } else {
            format!("Made with Tamra {} · {}", self.app_version, self.generated_at)
        }
    }

    pub fn is_thai(&self) -> bool {
        self.language == "th"
    }
}

#[derive(Debug, Clone)]
pub struct ExportArtifact {
    pub filename: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}
