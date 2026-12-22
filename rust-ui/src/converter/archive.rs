use std::io::{Cursor, Read};
use std::path::Path;

use zip::ZipArchive;

use crate::converter::{BuiltinResult, ConvertError, convert_bytes_builtin, normalize_markdown};
use crate::model::ConvertOptions;

const MAX_ZIP_ENTRIES: usize = 200;
const MAX_ENTRY_BYTES: u64 = 25 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 80 * 1024 * 1024;

pub(crate) fn zip_bytes_to_markdown(
    bytes: &[u8],
    source_label: &str,
    options: &ConvertOptions,
    depth: usize,
) -> Result<BuiltinResult, ConvertError> {
    if depth >= options.max_zip_depth {
        return Err(ConvertError::Failed(format!(
            "ZIP 递归深度超过限制 ({})。",
            options.max_zip_depth
        )));
    }

    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| ConvertError::Failed(format!("无法打开 ZIP 压缩包: {e}")))?;

    let mut out = format!("Content from the zip file `{source_label}`:\n\n");
    let mut warnings = Vec::new();
    let mut total_read: u64 = 0;
    let entry_count = archive.len();

    if entry_count > MAX_ZIP_ENTRIES {
        warnings.push(format!(
            "压缩包共 {entry_count} 项，仅解析前 {MAX_ZIP_ENTRIES} 项以保护内存。"
        ));
    }

    let limit = entry_count.min(MAX_ZIP_ENTRIES);
    for idx in 0..limit {
        let mut file = match archive.by_index(idx) {
            Ok(f) => f,
            Err(e) => {
                warnings.push(format!("跳过损坏条目 #{idx}: {e}"));
                continue;
            }
        };
        if file.is_dir() {
            continue;
        }
        let name = file.name().to_string();
        if name.contains("__MACOSX/") || name.ends_with(".DS_Store") {
            continue;
        }
        let ext = Path::new(&name)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if ext.is_empty() {
            continue;
        }
        if file.size() > MAX_ENTRY_BYTES {
            warnings.push(format!("跳过过大文件 `{name}`（超过 25 MB）。"));
            continue;
        }
        if total_read.saturating_add(file.size()) > MAX_TOTAL_BYTES {
            warnings.push("压缩包解压总量达到 80 MB 安全上限，已停止后续条目。".to_string());
            break;
        }

        let mut buf = Vec::new();
        if let Err(e) = file.by_ref().take(MAX_ENTRY_BYTES + 1).read_to_end(&mut buf) {
            warnings.push(format!("读取 `{name}` 失败: {e}"));
            continue;
        }
        if buf.len() as u64 > MAX_ENTRY_BYTES {
            warnings.push(format!("跳过解压后超过 25 MB 的文件 `{name}`。"));
            continue;
        }
        total_read = total_read.saturating_add(buf.len() as u64);

        match convert_bytes_builtin(&buf, &ext, &name, options, depth + 1) {
            Ok(res) => {
                out.push_str(&format!("## File: {name}\n\n"));
                out.push_str(&res.markdown);
                out.push_str("\n\n");
                for w in res.warnings {
                    warnings.push(format!("[{name}] {w}"));
                }
            }
            Err(ConvertError::UnsupportedFormat(_)) => {
                warnings.push(format!("跳过内置引擎暂不支持的压缩包条目 `{name}`。"));
            }
            Err(err) => {
                warnings.push(format!("解析 `{name}` 失败: {err}"));
            }
        }
    }

    Ok(BuiltinResult::with_warnings(
        normalize_markdown(&out),
        warnings,
    ))
}
