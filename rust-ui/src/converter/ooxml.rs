use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};

use calamine::{Data, Reader as _, open_workbook_auto_from_rs};
use quick_xml::Reader;
use quick_xml::events::Event;
use zip::ZipArchive;

use crate::converter::{
    BuiltinResult, ConvertError, decode_text_lossy, html, normalize_markdown, render_markdown_table,
};
use crate::model::ConvertOptions;

fn read_zip_entry_string(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<String> {
    let mut entry = archive.by_name(name).ok()?;
    let mut s = String::new();
    entry.read_to_string(&mut s).ok()?;
    Some(s)
}

fn read_zip_entry_bytes(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<Vec<u8>> {
    let mut entry = archive.by_name(name).ok()?;
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf).ok()?;
    Some(buf)
}

/// Resolve a relative ZIP path like `../notesSlides/notesSlide1.xml` against a base file path.
fn resolve_zip_path(base_file: &str, target: &str) -> String {
    if target.starts_with('/') {
        return target.trim_start_matches('/').to_string();
    }
    let parent = Path::new(base_file).parent().unwrap_or_else(|| Path::new(""));
    let joined = parent.join(target);
    let mut parts: Vec<String> = Vec::new();
    for comp in joined.components() {
        match comp {
            Component::Normal(os) => parts.push(os.to_string_lossy().to_string()),
            Component::ParentDir => {
                parts.pop();
            }
            Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
        }
    }
    parts.join("/")
}

fn parse_rels(xml: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                if e.local_name().as_ref() == b"Relationship" {
                    let mut id = None;
                    let mut target = None;
                    for attr in e.attributes().flatten() {
                        match attr.key.as_ref() {
                            b"Id" => id = Some(String::from_utf8_lossy(&attr.value).to_string()),
                            b"Target" => {
                                target = Some(String::from_utf8_lossy(&attr.value).to_string())
                            }
                            _ => {}
                        }
                    }
                    if let (Some(i), Some(t)) = (id, target) {
                        map.insert(i, t);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    map
}

fn parse_docx_styles(styles_xml: &str) -> (HashMap<String, usize>, HashSet<String>) {
    let mut headings = HashMap::new();
    let mut lists = HashSet::new();
    let mut reader = Reader::from_str(styles_xml);
    let mut buf = Vec::new();
    let mut current_id: Option<String> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                if e.local_name().as_ref() == b"style" {
                    current_id = e
                        .attributes()
                        .flatten()
                        .find(|a| a.key.local_name().as_ref() == b"styleId")
                        .map(|a| String::from_utf8_lossy(&a.value).to_string());
                } else if e.local_name().as_ref() == b"name"
                    && let Some(id) = current_id.as_deref()
                    && let Some(val_attr) = e
                        .attributes()
                        .flatten()
                        .find(|a| a.key.local_name().as_ref() == b"val")
                {
                    let name = String::from_utf8_lossy(&val_attr.value).to_ascii_lowercase();
                    if let Some(level) = heading_level_from_style(&name) {
                        headings.insert(id.to_string(), level);
                    } else if is_list_style(&name) {
                        lists.insert(id.to_string());
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                if e.local_name().as_ref() == b"name"
                    && let Some(id) = current_id.as_deref()
                    && let Some(val_attr) = e
                        .attributes()
                        .flatten()
                        .find(|a| a.key.local_name().as_ref() == b"val")
                {
                    let name = String::from_utf8_lossy(&val_attr.value).to_ascii_lowercase();
                    if let Some(level) = heading_level_from_style(&name) {
                        headings.insert(id.to_string(), level);
                    } else if is_list_style(&name) {
                        lists.insert(id.to_string());
                    }
                }
            }
            Ok(Event::End(e)) => {
                if e.local_name().as_ref() == b"style" {
                    current_id = None;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    (headings, lists)
}

fn is_list_style(name_lower: &str) -> bool {
    let normalized: String = name_lower
        .chars()
        .filter(|c| !c.is_ascii_whitespace() && *c != '-' && *c != '_')
        .collect();
    normalized == "listparagraph"
        || normalized.starts_with("listbullet")
        || normalized.starts_with("listnumber")
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn heading_level_from_style(name_lower: &str) -> Option<usize> {
    if name_lower == "title" {
        return Some(1);
    }
    if name_lower == "subtitle" {
        return Some(2);
    }
    if let Some(rest) = name_lower.strip_prefix("heading") {
        let digits = rest.trim();
        if let Ok(n) = digits.parse::<usize>()
            && (1..=6).contains(&n)
        {
            return Some(n);
        }
    }
    None
}

pub(crate) fn docx_bytes_to_markdown(bytes: &[u8]) -> Result<BuiltinResult, ConvertError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| ConvertError::Failed(format!("无法打开 DOCX 压缩包: {e}")))?;

    let doc_xml = read_zip_entry_string(&mut archive, "word/document.xml")
        .ok_or_else(|| ConvertError::Failed("DOCX 缺少 word/document.xml。".to_string()))?;

    let (heading_styles, list_styles) = read_zip_entry_string(&mut archive, "word/styles.xml")
        .map(|s| parse_docx_styles(&s))
        .unwrap_or_default();

    let rels = read_zip_entry_string(&mut archive, "word/_rels/document.xml.rels")
        .map(|s| parse_rels(&s))
        .unwrap_or_default();

    let mut reader = Reader::from_str(&doc_xml);
    let mut buf = Vec::new();
    let mut out = String::new();

    // Table tracking
    let mut table_depth = 0usize;
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut current_row: Vec<String> = Vec::new();
    let mut current_cell_lines: Vec<String> = Vec::new();

    // Paragraph / run tracking
    let mut in_p = false;
    let mut p_text = String::new();
    let mut p_heading: Option<usize> = None;
    let mut p_is_list = false;

    let mut in_r = false;
    let mut r_bold = false;
    let mut r_italic = false;
    let mut r_text = String::new();

    let mut link_url: Option<String> = None;
    let mut link_text = String::new();

    let mut in_t = false;

    let flush_run = |r_text: &mut String,
                     r_bold: bool,
                     r_italic: bool,
                     dest: &mut String| {
        if r_text.is_empty() {
            return;
        }
        let chunk = std::mem::take(r_text);
        if chunk.trim().is_empty() {
            dest.push_str(&chunk);
            return;
        }
        let leading = &chunk[..chunk.len() - chunk.trim_start().len()];
        let trailing = &chunk[chunk.trim_end().len()..];
        let core = chunk.trim();
        dest.push_str(leading);
        if r_bold && r_italic {
            dest.push_str("***");
            dest.push_str(core);
            dest.push_str("***");
        } else if r_bold {
            dest.push_str("**");
            dest.push_str(core);
            dest.push_str("**");
        } else if r_italic {
            dest.push('*');
            dest.push_str(core);
            dest.push('*');
        } else {
            dest.push_str(core);
        }
        dest.push_str(trailing);
    };

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let local = e.local_name();
                match local.as_ref() {
                    b"tbl" => {
                        if table_depth == 0 {
                            table_rows.clear();
                        }
                        table_depth += 1;
                    }
                    b"tr" if table_depth == 1 => {
                        current_row.clear();
                    }
                    b"tc" if table_depth == 1 => {
                        current_cell_lines.clear();
                    }
                    b"p" => {
                        in_p = true;
                        p_text.clear();
                        p_heading = None;
                        p_is_list = false;
                    }
                    b"pStyle" if in_p => {
                        if let Some(attr) = e
                            .attributes()
                            .flatten()
                            .find(|a| a.key.local_name().as_ref() == b"val")
                        {
                            let val = String::from_utf8_lossy(&attr.value);
                            let val_lower = val.to_ascii_lowercase();
                            p_heading = heading_styles
                                .get(val.as_ref())
                                .copied()
                                .or_else(|| heading_level_from_style(&val_lower));
                            if list_styles.contains(val.as_ref()) || is_list_style(&val_lower) {
                                p_is_list = true;
                            }
                        }
                    }
                    b"numPr" if in_p => {
                        p_is_list = true;
                    }
                    b"hyperlink" if in_p => {
                        if let Some(attr) = e
                            .attributes()
                            .flatten()
                            .find(|a| a.key.local_name().as_ref() == b"id")
                        {
                            let rid = String::from_utf8_lossy(&attr.value);
                            link_url = rels.get(rid.as_ref()).cloned();
                            link_text.clear();
                        }
                    }
                    b"r" if in_p => {
                        in_r = true;
                        r_bold = false;
                        r_italic = false;
                        r_text.clear();
                    }
                    b"b" if in_r => {
                        let off = e.attributes().flatten().any(|a| {
                            a.key.local_name().as_ref() == b"val"
                                && (a.value.as_ref() == b"0" || a.value.as_ref() == b"false")
                        });
                        if !off {
                            r_bold = true;
                        }
                    }
                    b"i" if in_r => {
                        let off = e.attributes().flatten().any(|a| {
                            a.key.local_name().as_ref() == b"val"
                                && (a.value.as_ref() == b"0" || a.value.as_ref() == b"false")
                        });
                        if !off {
                            r_italic = true;
                        }
                    }
                    b"t" if in_r => in_t = true,
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let local = e.local_name();
                match local.as_ref() {
                    b"pStyle" if in_p => {
                        if let Some(attr) = e
                            .attributes()
                            .flatten()
                            .find(|a| a.key.local_name().as_ref() == b"val")
                        {
                            let val = String::from_utf8_lossy(&attr.value);
                            let val_lower = val.to_ascii_lowercase();
                            p_heading = heading_styles
                                .get(val.as_ref())
                                .copied()
                                .or_else(|| heading_level_from_style(&val_lower));
                            if list_styles.contains(val.as_ref()) || is_list_style(&val_lower) {
                                p_is_list = true;
                            }
                        }
                    }
                    b"b" if in_r => {
                        let off = e.attributes().flatten().any(|a| {
                            a.key.local_name().as_ref() == b"val"
                                && (a.value.as_ref() == b"0" || a.value.as_ref() == b"false")
                        });
                        if !off {
                            r_bold = true;
                        }
                    }
                    b"i" if in_r => {
                        let off = e.attributes().flatten().any(|a| {
                            a.key.local_name().as_ref() == b"val"
                                && (a.value.as_ref() == b"0" || a.value.as_ref() == b"false")
                        });
                        if !off {
                            r_italic = true;
                        }
                    }
                    b"tab" if in_r => r_text.push(' '),
                    b"br" if in_r => r_text.push('\n'),
                    _ => {}
                }
            }
            Ok(Event::Text(e)) if in_t => {
                if let Ok(t) = e.unescape() {
                    r_text.push_str(&t);
                }
            }
            Ok(Event::End(e)) => {
                let local = e.local_name();
                match local.as_ref() {
                    b"t" => in_t = false,
                    b"r" if in_r => {
                        let target = if link_url.is_some() {
                            &mut link_text
                        } else {
                            &mut p_text
                        };
                        flush_run(&mut r_text, r_bold, r_italic, target);
                        in_r = false;
                    }
                    b"hyperlink" => {
                        if let Some(url) = link_url.take() {
                            let label = link_text.trim();
                            if !label.is_empty() {
                                p_text.push('[');
                                p_text.push_str(label);
                                p_text.push_str("](");
                                p_text.push_str(&url);
                                p_text.push(')');
                            }
                            link_text.clear();
                        }
                    }
                    b"p" if in_p => {
                        let line = p_text.trim();
                        if table_depth == 1 {
                            if !line.is_empty() {
                                current_cell_lines.push(line.to_string());
                            }
                        } else if !line.is_empty() {
                            if let Some(level) = p_heading {
                                for _ in 0..level {
                                    out.push('#');
                                }
                                out.push(' ');
                                out.push_str(line);
                                out.push_str("\n\n");
                            } else if p_is_list {
                                out.push_str("- ");
                                out.push_str(line);
                                out.push('\n');
                            } else {
                                out.push_str(line);
                                out.push_str("\n\n");
                            }
                        }
                        in_p = false;
                    }
                    b"tc" if table_depth == 1 => {
                        current_row.push(current_cell_lines.join(" / "));
                        current_cell_lines.clear();
                    }
                    b"tr" if table_depth == 1 => {
                        if current_row.iter().any(|c| !c.trim().is_empty()) {
                            table_rows.push(std::mem::take(&mut current_row));
                        } else {
                            current_row.clear();
                        }
                    }
                    b"tbl" => {
                        if table_depth == 1 && !table_rows.is_empty() {
                            // Unlike mammoth/markitdown default, treat row 0 as the header row
                            // directly so we avoid emitting a bogus empty `|  |  |` header row.
                            if !out.is_empty() && !out.ends_with("\n\n") {
                                out.push('\n');
                            }
                            out.push_str(&render_markdown_table(&table_rows));
                            out.push_str("\n\n");
                            table_rows.clear();
                        }
                        table_depth = table_depth.saturating_sub(1);
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(ConvertError::Failed(format!("DOCX XML 解析失败: {e}"))),
            _ => {}
        }
        buf.clear();
    }

    Ok(BuiltinResult::plain(normalize_markdown(&out)))
}

pub(crate) fn spreadsheet_bytes_to_markdown(
    bytes: &[u8],
    ext: &str,
    options: &ConvertOptions,
) -> Result<BuiltinResult, ConvertError> {
    let mut workbook = open_workbook_auto_from_rs(Cursor::new(bytes))
        .map_err(|e| ConvertError::Failed(format!("无法解析电子表格 (.{ext}): {e}")))?;

    let sheet_names = workbook.sheet_names().to_vec();
    let mut out = String::new();
    let mut warnings = Vec::new();
    let mut uncached_formulas = 0usize;

    for name in sheet_names {
        let range = match workbook.worksheet_range(&name) {
            Ok(r) => r,
            Err(e) => {
                warnings.push(format!("工作表 `{name}` 读取失败: {e}"));
                continue;
            }
        };
        if range.is_empty() {
            continue;
        }

        let formulas = workbook.worksheet_formula(&name).ok();
        let (row_start, col_start) = range.start().unwrap_or((0, 0));
        let (nrows, ncols) = range.get_size();
        let max_rows = if options.max_sheet_rows == 0 {
            nrows
        } else {
            nrows.min(options.max_sheet_rows)
        };
        if nrows > max_rows {
            warnings.push(format!(
                "工作表 `{name}` 共 {nrows} 行，已截断至前 {max_rows} 行。"
            ));
        }

        let mut rows: Vec<Vec<String>> = Vec::with_capacity(max_rows);
        for r in 0..max_rows {
            let mut row = Vec::with_capacity(ncols);
            for c in 0..ncols {
                let cell = range.get((r, c)).unwrap_or(&Data::Empty);
                let abs_pos = (row_start + r as u32, col_start + c as u32);
                let is_empty_cell = matches!(cell, Data::Empty)
                    || matches!(cell, Data::String(s) if s.is_empty());
                let text = if is_empty_cell {
                    if let Some(f_range) = formulas.as_ref()
                        && let Some(f) = f_range.get_value(abs_pos)
                        && !f.is_empty()
                    {
                        uncached_formulas += 1;
                        format!("`={f}`")
                    } else {
                        String::new()
                    }
                } else {
                    match cell {
                        Data::Empty => String::new(),
                        Data::String(s) => s.clone(),
                        Data::Int(i) => i.to_string(),
                        Data::Float(f) => {
                            if f.fract() == 0.0 && f.abs() < 1e15 {
                                format!("{:.0}", f)
                            } else {
                                format!("{}", f)
                            }
                        }
                        Data::Bool(b) => b.to_string(),
                        Data::DateTime(dt) => format!("{dt}"),
                        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
                        Data::Error(err) => format!("#ERR({err:?})"),
                    }
                };
                row.push(text);
            }
            if row.iter().any(|c| !c.trim().is_empty()) {
                rows.push(row);
            }
        }

        if !rows.is_empty() {
            out.push_str(&format!("## {name}\n\n"));
            out.push_str(&render_markdown_table(&rows));
            out.push_str("\n\n");
        }
    }

    if uncached_formulas > 0 {
        warnings.push(format!(
            "检测到 {uncached_formulas} 个未缓存计算结果的公式单元格（已显示公式文本而非 NaN）。"
        ));
    }

    Ok(BuiltinResult::with_warnings(
        normalize_markdown(&out),
        warnings,
    ))
}

fn extract_slide_number(name: &str) -> Option<usize> {
    let fname = Path::new(name).file_name()?.to_str()?;
    let rest = fname.strip_prefix("slide")?.strip_suffix(".xml")?;
    rest.parse::<usize>().ok()
}

fn extract_pptx_xml_text_blocks(xml: &str) -> (Option<String>, Vec<String>, Vec<Vec<Vec<String>>>) {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();

    let mut title: Option<String> = None;
    let mut blocks: Vec<String> = Vec::new();
    let mut tables: Vec<Vec<Vec<String>>> = Vec::new();

    let mut in_sp = false;
    let mut sp_is_title = false;
    let mut sp_paragraphs: Vec<String> = Vec::new();

    let mut in_tbl = false;
    let mut tbl_rows: Vec<Vec<String>> = Vec::new();
    let mut tbl_row: Vec<String> = Vec::new();
    let mut tbl_cell_lines: Vec<String> = Vec::new();

    let mut in_p = false;
    let mut p_text = String::new();
    let mut in_t = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                b"sp" => {
                    in_sp = true;
                    sp_is_title = false;
                    sp_paragraphs.clear();
                }
                b"ph" if in_sp => {
                    for attr in e.attributes().flatten() {
                        if attr.key.local_name().as_ref() == b"type" {
                            let val = String::from_utf8_lossy(&attr.value);
                            if val == "title" || val == "ctrTitle" {
                                sp_is_title = true;
                            }
                        }
                    }
                }
                b"tbl" => {
                    in_tbl = true;
                    tbl_rows.clear();
                }
                b"tr" if in_tbl => tbl_row.clear(),
                b"tc" if in_tbl => tbl_cell_lines.clear(),
                b"p" => {
                    in_p = true;
                    p_text.clear();
                }
                b"t" if in_p => in_t = true,
                _ => {}
            },
            Ok(Event::Empty(e)) => {
                if e.local_name().as_ref() == b"ph" && in_sp {
                    for attr in e.attributes().flatten() {
                        if attr.key.local_name().as_ref() == b"type" {
                            let val = String::from_utf8_lossy(&attr.value);
                            if val == "title" || val == "ctrTitle" {
                                sp_is_title = true;
                            }
                        }
                    }
                } else if e.local_name().as_ref() == b"br" && in_p {
                    p_text.push(' ');
                }
            }
            Ok(Event::Text(e)) if in_t => {
                if let Ok(t) = e.unescape() {
                    p_text.push_str(&t);
                }
            }
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"t" => in_t = false,
                b"p" if in_p => {
                    let line = p_text.trim();
                    if !line.is_empty() {
                        if in_tbl {
                            tbl_cell_lines.push(line.to_string());
                        } else if in_sp {
                            sp_paragraphs.push(line.to_string());
                        }
                    }
                    in_p = false;
                }
                b"tc" if in_tbl => {
                    tbl_row.push(tbl_cell_lines.join(" / "));
                    tbl_cell_lines.clear();
                }
                b"tr" if in_tbl => {
                    if !tbl_row.is_empty() {
                        tbl_rows.push(std::mem::take(&mut tbl_row));
                    }
                }
                b"tbl" if in_tbl => {
                    if !tbl_rows.is_empty() {
                        tables.push(std::mem::take(&mut tbl_rows));
                    }
                    in_tbl = false;
                }
                b"sp" if in_sp => {
                    if sp_is_title && title.is_none() && !sp_paragraphs.is_empty() {
                        title = Some(sp_paragraphs.join(" "));
                    } else {
                        blocks.append(&mut sp_paragraphs);
                    }
                    in_sp = false;
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    (title, blocks, tables)
}

pub(crate) fn pptx_bytes_to_markdown(
    bytes: &[u8],
    options: &ConvertOptions,
) -> Result<BuiltinResult, ConvertError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| ConvertError::Failed(format!("无法打开 PPTX 压缩包: {e}")))?;

    let mut slides: Vec<(usize, String)> = Vec::new();
    for i in 0..archive.len() {
        if let Ok(file) = archive.by_index(i) {
            let name = file.name().to_string();
            if name.starts_with("ppt/slides/") && name.ends_with(".xml")
                && let Some(num) = extract_slide_number(&name)
            {
                slides.push((num, name));
            }
        }
    }
    slides.sort_by_key(|(num, _)| *num);

    let mut out = String::new();
    for (num, path) in slides {
        let Some(xml) = read_zip_entry_string(&mut archive, &path) else {
            continue;
        };
        if options.include_slide_markers {
            out.push_str(&format!("<!-- Slide number: {num} -->\n"));
        }
        let (title, blocks, tables) = extract_pptx_xml_text_blocks(&xml);
        if let Some(t) = title {
            out.push_str(&format!("# {t}\n\n"));
        }
        for line in blocks {
            out.push_str(&line);
            out.push('\n');
        }
        if !tables.is_empty() {
            out.push('\n');
            for tbl in tables {
                out.push_str(&render_markdown_table(&tbl));
                out.push_str("\n\n");
            }
        }

        if options.include_speaker_notes {
            let slide_fname = Path::new(&path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            let rels_path = format!("ppt/slides/_rels/{slide_fname}.rels");
            if let Some(rels_xml) = read_zip_entry_string(&mut archive, &rels_path) {
                let rels = parse_rels(&rels_xml);
                if let Some(note_target) = rels
                    .values()
                    .find(|v| v.contains("notesSlide"))
                {
                    let note_path = resolve_zip_path(&path, note_target);
                    if let Some(note_xml) = read_zip_entry_string(&mut archive, &note_path) {
                        let (_, note_blocks, _) = extract_pptx_xml_text_blocks(&note_xml);
                        let filtered: Vec<String> = note_blocks
                            .into_iter()
                            .filter(|l| l.trim() != num.to_string())
                            .collect();
                        if !filtered.is_empty() {
                            out.push_str("\n### Notes:\n");
                            for line in filtered {
                                out.push_str(&line);
                                out.push('\n');
                            }
                        }
                    }
                }
            }
        }

        out.push('\n');
    }

    Ok(BuiltinResult::plain(normalize_markdown(&out)))
}

pub(crate) fn epub_bytes_to_markdown(
    bytes: &[u8],
    options: &ConvertOptions,
) -> Result<BuiltinResult, ConvertError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| ConvertError::Failed(format!("无法打开 EPUB 压缩包: {e}")))?;

    let container = read_zip_entry_string(&mut archive, "META-INF/container.xml")
        .ok_or_else(|| ConvertError::Failed("EPUB 缺少 META-INF/container.xml。".to_string()))?;

    let opf_path = {
        let mut reader = Reader::from_str(&container);
        let mut buf = Vec::new();
        let mut found = None;
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                    if e.local_name().as_ref() == b"rootfile" {
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"full-path" {
                                found = Some(String::from_utf8_lossy(&attr.value).to_string());
                            }
                        }
                    }
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
            buf.clear();
        }
        found.ok_or_else(|| ConvertError::Failed("EPUB container.xml 未找到 OPF 路径。".to_string()))?
    };

    let opf_xml = read_zip_entry_string(&mut archive, &opf_path)
        .ok_or_else(|| ConvertError::Failed(format!("EPUB 缺少 {opf_path}。")))?;

    let mut manifest: HashMap<String, String> = HashMap::new();
    let mut spine: Vec<String> = Vec::new();
    let mut reader = Reader::from_str(&opf_xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => match e.local_name().as_ref() {
                b"item" => {
                    let mut id = None;
                    let mut href = None;
                    for attr in e.attributes().flatten() {
                        match attr.key.as_ref() {
                            b"id" => id = Some(String::from_utf8_lossy(&attr.value).to_string()),
                            b"href" => {
                                href = Some(String::from_utf8_lossy(&attr.value).to_string())
                            }
                            _ => {}
                        }
                    }
                    if let (Some(i), Some(h)) = (id, href) {
                        manifest.insert(i, h);
                    }
                }
                b"itemref" => {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref() == b"idref" {
                            spine.push(String::from_utf8_lossy(&attr.value).to_string());
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    let opf_dir = PathBuf::from(&opf_path)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();
    let mut out = String::new();
    let mut warnings = Vec::new();

    for idref in spine {
        if let Some(href) = manifest.get(&idref) {
            let clean_href = href.split('#').next().unwrap_or(href);
            let decoded_href = percent_decode(clean_href);
            let resolve = |h: &str| {
                if opf_dir.as_os_str().is_empty() {
                    h.to_string()
                } else {
                    resolve_zip_path(&opf_path, h)
                }
            };
            let decoded_path = resolve(&decoded_href);
            let raw_opt = read_zip_entry_bytes(&mut archive, &decoded_path).or_else(|| {
                let fallback_path = resolve(clean_href);
                if fallback_path != decoded_path {
                    read_zip_entry_bytes(&mut archive, &fallback_path)
                } else {
                    None
                }
            });
            if let Some(raw) = raw_opt {
                let (decoded, w) = decode_text_lossy(&raw);
                if let Some(msg) = w {
                    warnings.push(msg);
                }
                let md = html::html_to_markdown(&decoded, options.strip_nav);
                if !md.is_empty() {
                    out.push_str(&md);
                    out.push_str("\n\n");
                }
            } else {
                warnings.push(format!("EPUB 缺少章节文件: {decoded_path}"));
            }
        }
    }

    Ok(BuiltinResult::with_warnings(
        normalize_markdown(&out),
        warnings,
    ))
}
