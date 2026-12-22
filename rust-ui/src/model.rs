use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EngineMode {
    /// Use built-in pure-Rust engine first; fall back to local `markitdown` CLI if unsupported or scanned.
    #[default]
    Auto,
    /// Use built-in pure-Rust engine only (zero external dependencies).
    BuiltinOnly,
    /// Always invoke local Python `markitdown` CLI for 100% upstream parity.
    ExternalOnly,
}

impl EngineMode {
    pub const ALL: [EngineMode; 3] = [Self::Auto, Self::BuiltinOnly, Self::ExternalOnly];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "自动（Rust 优先，CLI 兜底）",
            Self::BuiltinOnly => "仅内置 Rust 引擎",
            Self::ExternalOnly => "仅外部 markitdown CLI",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Auto => "自动混合",
            Self::BuiltinOnly => "纯 Rust",
            Self::ExternalOnly => "外部 CLI",
        }
    }

    pub fn from_cli(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" | "hybrid" => Some(Self::Auto),
            "builtin" | "rust" | "native" => Some(Self::BuiltinOnly),
            "external" | "cli" | "python" | "markitdown" => Some(Self::ExternalOnly),
            _ => None,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Auto => 0,
            Self::BuiltinOnly => 1,
            Self::ExternalOnly => 2,
        }
    }

    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::BuiltinOnly,
            2 => Self::ExternalOnly,
            _ => Self::Auto,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EngineUsed {
    BuiltinRust,
    ExternalMarkItDown,
}

impl EngineUsed {
    pub fn label(self) -> &'static str {
        match self {
            Self::BuiltinRust => "内置 Rust",
            Self::ExternalMarkItDown => "外部 markitdown CLI",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConvertOptions {
    pub engine_mode: EngineMode,
    /// Strip `<nav>`, `<footer>`, `<aside>` boilerplate from HTML pages.
    pub strip_nav: bool,
    /// Optional custom path to the `markitdown` CLI executable.
    pub external_cli_path: String,
    /// Timeout for external CLI execution in seconds.
    pub external_timeout_secs: u64,
    /// Maximum recursion depth for `.zip` archives.
    pub max_zip_depth: usize,
    /// Include HTML comments such as slide numbers (`<!-- Slide number: 1 -->`).
    pub include_slide_markers: bool,
    /// Include speaker notes from `.pptx` files.
    pub include_speaker_notes: bool,
    /// Include page markers (`<!-- Page N -->`) in PDF output.
    pub include_pdf_page_markers: bool,
    /// Maximum spreadsheet rows exported per worksheet (0 = unlimited).
    pub max_sheet_rows: usize,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            engine_mode: EngineMode::Auto,
            strip_nav: true,
            external_cli_path: String::new(),
            external_timeout_secs: 60,
            max_zip_depth: 3,
            include_slide_markers: true,
            include_speaker_notes: true,
            include_pdf_page_markers: true,
            max_sheet_rows: 5000,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConvertOutput {
    pub source: String,
    pub detected_format: String,
    pub engine: EngineUsed,
    pub fallback_reason: Option<String>,
    pub markdown: String,
    pub warnings: Vec<String>,
    pub duration_ms: u64,
    pub input_bytes: Option<u64>,
    pub output_chars: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub timestamp: String,
    pub source: String,
    pub output_path: Option<String>,
    pub detected_format: String,
    pub engine: EngineUsed,
    pub duration_ms: u64,
    pub output_chars: usize,
    pub success: bool,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BatchOutputMode {
    #[default]
    AlongsideSource,
    TargetDirectory,
}

impl BatchOutputMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::AlongsideSource => "与源文件同目录（同名 .md）",
            Self::TargetDirectory => "输出到指定目录",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub dark_theme: bool,
    pub reduced_motion: bool,
    pub engine_mode: EngineMode,
    pub strip_nav: bool,
    pub include_pdf_page_markers: bool,
    pub include_speaker_notes: bool,
    pub external_cli_path: String,
    pub external_timeout_secs: u64,
    pub export_dir: String,
    pub batch_output_mode: BatchOutputMode,
    pub batch_recursive: bool,
    pub batch_extensions: String,
    pub sidebar_width: f32,
    pub window_x: Option<f32>,
    pub window_y: Option<f32>,
    pub window_w: Option<f32>,
    pub window_h: Option<f32>,
    pub window_maximized: bool,
    pub history: Vec<HistoryEntry>,
}

pub const SIDEBAR_W_DEFAULT: f32 = 330.0;
pub const SIDEBAR_W_MIN: f32 = 260.0;
pub const SIDEBAR_W_MAX: f32 = 460.0;
pub const DEFAULT_BATCH_EXTENSIONS: &str = "pdf,docx,xlsx,xls,ods,pptx,epub,html,htm,csv,tsv,json,xml,zip";
pub const MAX_HISTORY_ITEMS: usize = 100;

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            dark_theme: true,
            reduced_motion: false,
            engine_mode: EngineMode::Auto,
            strip_nav: true,
            include_pdf_page_markers: true,
            include_speaker_notes: true,
            external_cli_path: String::new(),
            external_timeout_secs: 60,
            export_dir: String::new(),
            batch_output_mode: BatchOutputMode::AlongsideSource,
            batch_recursive: true,
            batch_extensions: DEFAULT_BATCH_EXTENSIONS.to_string(),
            sidebar_width: SIDEBAR_W_DEFAULT,
            window_x: None,
            window_y: None,
            window_w: None,
            window_h: None,
            window_maximized: false,
            history: Vec::new(),
        }
    }
}

impl AppSettings {
    pub fn convert_options(&self) -> ConvertOptions {
        ConvertOptions {
            engine_mode: self.engine_mode,
            strip_nav: self.strip_nav,
            external_cli_path: self.external_cli_path.clone(),
            external_timeout_secs: self.external_timeout_secs.max(5),
            include_pdf_page_markers: self.include_pdf_page_markers,
            include_speaker_notes: self.include_speaker_notes,
            ..ConvertOptions::default()
        }
    }

    pub fn push_history(&mut self, entry: HistoryEntry) {
        self.history.insert(0, entry);
        if self.history.len() > MAX_HISTORY_ITEMS {
            self.history.truncate(MAX_HISTORY_ITEMS);
        }
    }

    pub fn load() -> Self {
        let path = settings_path();
        if let Ok(text) = fs::read_to_string(&path)
            && let Ok(mut settings) = serde_json::from_str::<AppSettings>(&text)
        {
            settings.sidebar_width = settings
                .sidebar_width
                .clamp(SIDEBAR_W_MIN, SIDEBAR_W_MAX);
            return settings;
        }
        Self::default()
    }

    pub fn save(&self) -> Result<PathBuf, String> {
        let path = settings_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("无法创建配置目录 {}: {e}", parent.display()))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("配置序列化失败: {e}"))?;
        fs::write(&path, json)
            .map_err(|e| format!("无法写入配置文件 {}: {e}", path.display()))?;
        Ok(path)
    }
}

pub fn settings_base_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata);
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg);
    }
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        return PathBuf::from(home).join(".config");
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn settings_path() -> PathBuf {
    settings_base_dir().join("PulseMark").join("settings-v1.json")
}

pub fn parse_extensions(raw: &str) -> Vec<String> {
    raw.split([',', ';', ' ', '\n'])
        .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn default_output_path_for(input: &Path) -> PathBuf {
    input.with_extension("md")
}
