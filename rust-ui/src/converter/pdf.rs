use lopdf::Document;

use crate::converter::{BuiltinResult, ConvertError, normalize_markdown};
use crate::model::ConvertOptions;

/// Extract text from a PDF using pure-Rust `lopdf`.
/// If the PDF appears to be scanned (no/tiny extracted text across pages),
/// returns `NeedsFallback` so hybrid `Auto` mode can delegate to `markitdown` CLI.
pub(crate) fn pdf_bytes_to_markdown(
    bytes: &[u8],
    options: &ConvertOptions,
) -> Result<BuiltinResult, ConvertError> {
    let doc = Document::load_mem(bytes)
        .map_err(|e| ConvertError::NeedsFallback(format!("内置 PDF 解析失败（{e}）")))?;

    let pages = doc.get_pages();
    if pages.is_empty() {
        return Err(ConvertError::NeedsFallback(
            "PDF 未包含可解析页面。".to_string(),
        ));
    }

    let mut page_nums: Vec<u32> = pages.keys().copied().collect();
    page_nums.sort_unstable();

    let mut out = String::new();
    let mut total_chars = 0usize;
    let mut empty_pages = 0usize;

    for page_num in &page_nums {
        let text = doc.extract_text(&[*page_num]).unwrap_or_default();
        let cleaned = normalize_markdown(&text);
        if cleaned.is_empty() {
            empty_pages += 1;
            continue;
        }
        total_chars += cleaned.chars().count();
        if options.include_pdf_page_markers && page_nums.len() > 1 {
            out.push_str(&format!("<!-- Page {page_num} -->\n\n"));
        }
        out.push_str(&cleaned);
        out.push_str("\n\n");
    }

    if total_chars == 0 {
        return Err(ConvertError::NeedsFallback(
            "PDF 未提取到文本内容（可能是扫描件或特殊字体编码），需要外部 markitdown CLI。"
                .to_string(),
        ));
    }

    let mut warnings = Vec::new();
    if empty_pages > 0 {
        warnings.push(format!(
            "共 {} 页中有 {empty_pages} 页未提取到文本（可能包含图片或扫描内容）。",
            page_nums.len()
        ));
    }
    warnings.push("提示：纯 Rust PDF 提取暂不按字号推断 Markdown 标题层级。".to_string());

    Ok(BuiltinResult::with_warnings(
        normalize_markdown(&out),
        warnings,
    ))
}
