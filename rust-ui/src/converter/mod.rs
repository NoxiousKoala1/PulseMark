pub mod archive;
pub mod csv_data;
pub mod external;
pub mod html;
pub mod ooxml;
pub mod pdf;
pub mod web;

use std::fmt;
use std::fs;
use std::path::Path;
use std::time::Instant;

use crate::model::{ConvertOptions, ConvertOutput, EngineMode, EngineUsed};

/// Structured error emitted by built-in converters so the hybrid router knows
/// whether falling back to external `markitdown` CLI is worthwhile.
#[derive(Debug, Clone)]
pub enum ConvertError {
    /// Format is not implemented in pure Rust (e.g. `.msg`, audio, image OCR, YouTube).
    UnsupportedFormat(String),
    /// Built-in parser ran, but the document needs external fallback (e.g. scanned PDF).
    NeedsFallback(String),
    /// Hard I/O, network, or parse error.
    Failed(String),
}

impl ConvertError {
    pub fn should_fallback(&self) -> bool {
        matches!(self, Self::UnsupportedFormat(_) | Self::NeedsFallback(_))
    }

    pub fn message(&self) -> &str {
        match self {
            Self::UnsupportedFormat(m) | Self::NeedsFallback(m) | Self::Failed(m) => m,
        }
    }
}

impl fmt::Display for ConvertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for ConvertError {}

/// Internal result from a built-in converter module.
#[derive(Debug, Clone)]
pub(crate) struct BuiltinResult {
    pub markdown: String,
    pub warnings: Vec<String>,
}

impl BuiltinResult {
    pub fn plain(markdown: String) -> Self {
        Self {
            markdown,
            warnings: Vec::new(),
        }
    }

    pub fn with_warnings(markdown: String, warnings: Vec<String>) -> Self {
        Self { markdown, warnings }
    }
}

pub fn is_url(source: &str) -> bool {
    let lower = source.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

pub fn is_youtube_url(source: &str) -> bool {
    let lower = source.trim().to_ascii_lowercase();
    lower.contains("youtube.com/") || lower.contains("youtu.be/")
}

pub fn detect_format(source: &str) -> String {
    let trimmed = source.trim();
    if is_youtube_url(trimmed) {
        return "youtube".to_string();
    }
    if is_url(trimmed) {
        return "url".to_string();
    }
    Path::new(trimmed)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_else(|| "unknown".to_string())
}

/// Decode text bytes as UTF-8, falling back to GB18030 for legacy Chinese documents.
pub(crate) fn decode_text_lossy(bytes: &[u8]) -> (String, Option<String>) {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return (s.trim_start_matches('\u{feff}').to_string(), None);
    }
    let (decoded, _, _) = encoding_rs::GB18030.decode(bytes);
    (
        decoded.trim_start_matches('\u{feff}').to_string(),
        Some("检测到非 UTF-8 编码，已自动使用 GB18030 解码。".to_string()),
    )
}

/// Collapse 3+ consecutive blank lines into at most one blank line and trim trailing spaces.
pub(crate) fn normalize_markdown(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut blank_run = 0usize;
    for line in raw.replace("\r\n", "\n").replace('\r', "\n").lines() {
        let trimmed_end = line.trim_end();
        if trimmed_end.is_empty() {
            blank_run += 1;
            if blank_run <= 1 && !out.is_empty() {
                out.push('\n');
            }
        } else {
            blank_run = 0;
            out.push_str(trimmed_end);
            out.push('\n');
        }
    }
    out.trim().to_string()
}

/// Escape pipe characters and newlines inside a Markdown table cell.
pub(crate) fn escape_table_cell(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace(['\r', '\n'], " ")
        .replace('|', "\\|")
        .trim()
        .to_string()
}

/// Format a 2D matrix as a Markdown table.
pub(crate) fn render_markdown_table(rows: &[Vec<String>]) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let col_count = rows.iter().map(Vec::len).max().unwrap_or(0);
    if col_count == 0 {
        return String::new();
    }
    let mut out = String::new();
    let format_row = |row: &[String]| -> String {
        let mut cells = Vec::with_capacity(col_count);
        for idx in 0..col_count {
            let val = row.get(idx).map(String::as_str).unwrap_or("");
            cells.push(escape_table_cell(val));
        }
        format!("| {} |", cells.join(" | "))
    };
    out.push_str(&format_row(&rows[0]));
    out.push('\n');
    let sep: Vec<&str> = (0..col_count).map(|_| "---").collect();
    out.push_str(&format!("| {} |", sep.join(" | ")));
    for row in rows.iter().skip(1) {
        out.push('\n');
        out.push_str(&format_row(row));
    }
    out
}

/// Convert raw bytes with a known extension using built-in pure-Rust converters.
pub(crate) fn convert_bytes_builtin(
    bytes: &[u8],
    ext: &str,
    source_label: &str,
    options: &ConvertOptions,
    depth: usize,
) -> Result<BuiltinResult, ConvertError> {
    match ext {
        "html" | "htm" | "xhtml" => {
            let (text, warn) = decode_text_lossy(bytes);
            let mut warnings = Vec::new();
            if let Some(w) = warn {
                warnings.push(w);
            }
            let md = html::html_to_markdown(&text, options.strip_nav);
            Ok(BuiltinResult::with_warnings(md, warnings))
        }
        "md" | "markdown" | "txt" | "log" | "rst" => {
            let (text, warn) = decode_text_lossy(bytes);
            let warnings = warn.into_iter().collect();
            Ok(BuiltinResult::with_warnings(normalize_markdown(&text), warnings))
        }
        "csv" => {
            let (text, warn) = decode_text_lossy(bytes);
            let mut warnings = Vec::new();
            if let Some(w) = warn {
                warnings.push(w);
            }
            let md = csv_data::delimited_to_markdown(&text, b',')?;
            Ok(BuiltinResult::with_warnings(md, warnings))
        }
        "tsv" => {
            let (text, warn) = decode_text_lossy(bytes);
            let mut warnings = Vec::new();
            if let Some(w) = warn {
                warnings.push(w);
            }
            let md = csv_data::delimited_to_markdown(&text, b'\t')?;
            Ok(BuiltinResult::with_warnings(md, warnings))
        }
        "json" => {
            let (text, warn) = decode_text_lossy(bytes);
            let mut warnings = Vec::new();
            if let Some(w) = warn {
                warnings.push(w);
            }
            let md = csv_data::json_to_markdown(&text)?;
            Ok(BuiltinResult::with_warnings(md, warnings))
        }
        "xml" | "rss" | "atom" => {
            let (text, warn) = decode_text_lossy(bytes);
            let mut warnings = Vec::new();
            if let Some(w) = warn {
                warnings.push(w);
            }
            let md = csv_data::xml_to_markdown(&text)?;
            Ok(BuiltinResult::with_warnings(md, warnings))
        }
        "docx" => ooxml::docx_bytes_to_markdown(bytes),
        "xlsx" | "xlsm" | "xls" | "xlsb" | "ods" => {
            ooxml::spreadsheet_bytes_to_markdown(bytes, ext, options)
        }
        "pptx" => ooxml::pptx_bytes_to_markdown(bytes, options),
        "epub" => ooxml::epub_bytes_to_markdown(bytes, options),
        "pdf" => pdf::pdf_bytes_to_markdown(bytes, options),
        "zip" => archive::zip_bytes_to_markdown(bytes, source_label, options, depth),
        "msg" | "eml" => Err(ConvertError::UnsupportedFormat(format!(
            "内置引擎暂不支持 .{ext} 邮件格式，需要外部 markitdown CLI。"
        ))),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "tiff" => {
            Err(ConvertError::UnsupportedFormat(format!(
                "内置引擎不包含 OCR / EXIF 解析（.{ext}），需要外部 markitdown CLI。"
            )))
        }
        "mp3" | "wav" | "m4a" | "flac" | "ogg" | "mp4" => {
            Err(ConvertError::UnsupportedFormat(format!(
                "内置引擎不包含音视频转写（.{ext}），需要外部 markitdown CLI。"
            )))
        }
        other => Err(ConvertError::UnsupportedFormat(format!(
            "内置引擎暂不支持格式 .{other}。"
        ))),
    }
}

fn convert_builtin(source: &str, options: &ConvertOptions) -> Result<(BuiltinResult, String, Option<u64>), ConvertError> {
    if is_youtube_url(source) {
        return Err(ConvertError::UnsupportedFormat(
            "YouTube 字幕提取需要外部 markitdown CLI。".to_string(),
        ));
    }
    if is_url(source) {
        let (res, fmt, len) = web::fetch_and_convert(source, options)?;
        return Ok((res, fmt, len));
    }
    let path = Path::new(source);
    if !path.exists() {
        return Err(ConvertError::Failed(format!("文件不存在: {}", path.display())));
    }
    let meta = fs::metadata(path)
        .map_err(|e| ConvertError::Failed(format!("无法读取文件信息 {}: {e}", path.display())))?;
    if !meta.is_file() {
        return Err(ConvertError::Failed(format!("目标不是文件: {}", path.display())));
    }
    let ext = detect_format(source);
    let bytes = fs::read(path)
        .map_err(|e| ConvertError::Failed(format!("无法读取文件 {}: {e}", path.display())))?;
    let res = convert_bytes_builtin(&bytes, &ext, source, options, 0)?;
    Ok((res, ext, Some(meta.len())))
}

/// Primary hybrid entry point: routes a local file path or URL according to `options.engine_mode`.
pub fn convert(source: &str, options: &ConvertOptions) -> Result<ConvertOutput, ConvertError> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return Err(ConvertError::Failed("输入路径或 URL 不能为空。".to_string()));
    }
    let start = Instant::now();
    let detected = detect_format(trimmed);
    let input_bytes = if is_url(trimmed) {
        None
    } else {
        fs::metadata(trimmed).ok().map(|m| m.len())
    };

    match options.engine_mode {
        EngineMode::ExternalOnly => {
            let markdown = external::run_external_markitdown(trimmed, options)?;
            let normalized = normalize_markdown(&markdown);
            let output_chars = normalized.chars().count();
            Ok(ConvertOutput {
                source: trimmed.to_string(),
                detected_format: detected,
                engine: EngineUsed::ExternalMarkItDown,
                fallback_reason: None,
                markdown: normalized,
                warnings: Vec::new(),
                duration_ms: start.elapsed().as_millis() as u64,
                input_bytes,
                output_chars,
            })
        }
        EngineMode::BuiltinOnly => {
            let (res, fmt, size) = convert_builtin(trimmed, options)?;
            let normalized = normalize_markdown(&res.markdown);
            let output_chars = normalized.chars().count();
            Ok(ConvertOutput {
                source: trimmed.to_string(),
                detected_format: fmt,
                engine: EngineUsed::BuiltinRust,
                fallback_reason: None,
                markdown: normalized,
                warnings: res.warnings,
                duration_ms: start.elapsed().as_millis() as u64,
                input_bytes: size.or(input_bytes),
                output_chars,
            })
        }
        EngineMode::Auto => match convert_builtin(trimmed, options) {
            Ok((res, fmt, size)) => {
                let normalized = normalize_markdown(&res.markdown);
                let output_chars = normalized.chars().count();
                Ok(ConvertOutput {
                    source: trimmed.to_string(),
                    detected_format: fmt,
                    engine: EngineUsed::BuiltinRust,
                    fallback_reason: None,
                    markdown: normalized,
                    warnings: res.warnings,
                    duration_ms: start.elapsed().as_millis() as u64,
                    input_bytes: size.or(input_bytes),
                    output_chars,
                })
            }
            Err(err) if err.should_fallback() => {
                let reason = err.message().to_string();
                match external::run_external_markitdown(trimmed, options) {
                    Ok(markdown) => {
                        let normalized = normalize_markdown(&markdown);
                        let output_chars = normalized.chars().count();
                        Ok(ConvertOutput {
                            source: trimmed.to_string(),
                            detected_format: detected,
                            engine: EngineUsed::ExternalMarkItDown,
                            fallback_reason: Some(reason),
                            markdown: normalized,
                            warnings: Vec::new(),
                            duration_ms: start.elapsed().as_millis() as u64,
                            input_bytes,
                            output_chars,
                        })
                    }
                    Err(ext_err) => Err(ConvertError::Failed(format!(
                        "{reason}；尝试回退到外部 markitdown CLI 也失败：{ext_err}"
                    ))),
                }
            }
            Err(err) => Err(err),
        },
    }
}
