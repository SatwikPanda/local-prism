use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TexEngine {
    #[default]
    PdfLaTeX,
    XeLaTeX,
    LuaLaTeX,
}

impl TexEngine {
    pub fn label(self) -> &'static str {
        match self {
            Self::PdfLaTeX => "pdfLaTeX",
            Self::XeLaTeX => "XeLaTeX",
            Self::LuaLaTeX => "LuaLaTeX",
        }
    }

    pub fn command_name(self) -> &'static str {
        match self {
            Self::PdfLaTeX => "pdflatex",
            Self::XeLaTeX => "xelatex",
            Self::LuaLaTeX => "lualatex",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    List,
    Grid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortField {
    Name,
    Created,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Files,
    Chats,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolsTab {
    ProjectInfo,
    Versions,
    Comments,
    Logs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentFilter {
    All,
    Open,
    Resolved,
}

impl CommentFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All Comments",
            Self::Open => "Open Comments",
            Self::Resolved => "Resolved Comments",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ZoomLevel {
    Fit,
    Percent(u32),
}

impl ZoomLevel {
    #[allow(dead_code)]
    pub fn label(self) -> String {
        match self {
            Self::Fit => "Zoom to fit".to_string(),
            Self::Percent(p) => format!("{p}%"),
        }
    }

    pub fn scale_factor(self) -> f32 {
        match self {
            Self::Fit => 1.0,
            Self::Percent(p) => (p as f32) / 100.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageSize {
    #[default]
    Letter,
    A4,
    A3,
    A5,
    Legal,
}

impl PageSize {
    pub fn label(self) -> &'static str {
        match self {
            Self::Letter => "US Letter",
            Self::A4 => "A4",
            Self::A3 => "A3",
            Self::A5 => "A5",
            Self::Legal => "US Legal",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Letter => "Letter",
            Self::A4 => "A4",
            Self::A3 => "A3",
            Self::A5 => "A5",
            Self::Legal => "Legal",
        }
    }

    /// Physical dimensions in PDF points (1/72 inch): (width_pt, height_pt).
    pub fn dimensions_pt(self) -> (f32, f32) {
        match self {
            Self::Letter => (612.0, 792.0),
            Self::A4 => (595.3, 841.9),
            Self::A3 => (841.9, 1190.6),
            Self::A5 => (419.5, 595.3),
            Self::Legal => (612.0, 1008.0),
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Letter => "8.5 × 11 in",
            Self::A4 => "210 × 297 mm",
            Self::A3 => "297 × 420 mm",
            Self::A5 => "148 × 210 mm",
            Self::Legal => "8.5 × 14 in",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewLayout {
    #[default]
    Segmented,
    Continuous,
}

impl PreviewLayout {
    pub fn label(self) -> &'static str {
        match self {
            Self::Segmented => "Segmented pages",
            Self::Continuous => "Continuous",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Segmented => "Pages",
            Self::Continuous => "Continuous",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenTab {
    File(String),
    Chat(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChatRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: ChatRole,
    pub content: String,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatThread {
    pub id: String,
    pub title: String,
    pub created_at: DateTime<Utc>,
    pub messages: Vec<ChatMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionSnapshot {
    pub id: String,
    pub number: usize,
    pub label: String,
    pub created_at: DateTime<Utc>,
    pub author: String,
    pub files_snapshot: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommentItem {
    pub id: String,
    pub file: String,
    pub line: usize,
    pub author: String,
    pub body: String,
    pub resolved: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticSeverity {
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticItem {
    pub severity: DiagnosticSeverity,
    pub file: String,
    pub line: usize,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocumentStats {
    pub words: usize,
    pub words_in_text: usize,
    pub words_in_headers: usize,
    pub words_outside_text: usize,
    pub num_headers: usize,
    pub num_figures: usize,
    pub num_math_inlines: usize,
    pub num_math_displayed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineEntry {
    pub title: String,
    pub level: u8,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub tex_engine: TexEngine,
    pub active_main_file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectMeta {
    pub versions: Vec<VersionSnapshot>,
    pub comments: Vec<CommentItem>,
    pub chats: Vec<ChatThread>,
}

impl Default for ProjectMeta {
    fn default() -> Self {
        Self {
            versions: Vec::new(),
            comments: Vec::new(),
            chats: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProjectData {
    pub summary: ProjectSummary,
    pub files: Vec<String>,
    pub meta: ProjectMeta,
}

pub fn format_relative_time(dt: DateTime<Utc>) -> String {
    let secs = (Utc::now() - dt).num_seconds().max(0);
    if secs < 60 {
        "Just now".to_string()
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 86_400 {
        format!("{}h", secs / 3600)
    } else if secs < 86_400 * 30 {
        format!("{}d", secs / 86_400)
    } else {
        dt.format("%b %-d, %Y").to_string()
    }
}

pub fn format_relative_long(dt: DateTime<Utc>) -> String {
    let secs = (Utc::now() - dt).num_seconds().max(0);
    if secs < 60 {
        "just now".to_string()
    } else if secs < 3600 {
        let m = secs / 60;
        if m == 1 {
            "1 minute ago".to_string()
        } else {
            format!("{m} minutes ago")
        }
    } else if secs < 86_400 {
        let h = secs / 3600;
        if h == 1 {
            "1 hour ago".to_string()
        } else {
            format!("{h} hours ago")
        }
    } else {
        dt.format("%b %-d, %Y").to_string()
    }
}

pub fn is_image_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".webp")
}
