use quick_xml::Reader;
use quick_xml::events::Event;

use crate::converter::{ConvertError, render_markdown_table};

pub fn delimited_to_markdown(input: &str, delimiter: u8) -> Result<String, ConvertError> {
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .from_reader(input.as_bytes());

    let mut rows = Vec::new();
    for rec in reader.records() {
        let record = rec.map_err(|e| ConvertError::Failed(format!("表格解析失败: {e}")))?;
        let row: Vec<String> = record.iter().map(|c| c.trim().to_string()).collect();
        if row.iter().any(|c| !c.is_empty()) {
            rows.push(row);
        }
    }
    Ok(render_markdown_table(&rows))
}

pub fn json_to_markdown(input: &str) -> Result<String, ConvertError> {
    let value: serde_json::Value = serde_json::from_str(input)
        .map_err(|e| ConvertError::Failed(format!("JSON 解析失败: {e}")))?;

    // If it's a uniform array of flat JSON objects, render as a clean Markdown table.
    if let Some(arr) = value.as_array()
        && !arr.is_empty()
        && arr.len() <= 500
        && arr.iter().all(|item| item.is_object())
    {
        let mut headers: Vec<String> = Vec::new();
        for item in arr {
            if let Some(obj) = item.as_object() {
                for key in obj.keys() {
                    if !headers.contains(key) {
                        headers.push(key.clone());
                    }
                }
            }
        }
        let all_scalar = arr.iter().all(|item| {
            item.as_object()
                .map(|o| o.values().all(|v| !v.is_object() && !v.is_array()))
                .unwrap_or(false)
        });
        if all_scalar && !headers.is_empty() && headers.len() <= 20 {
            let mut rows = Vec::with_capacity(arr.len() + 1);
            rows.push(headers.clone());
            for item in arr {
                let obj = item.as_object().expect("checked object");
                let row = headers
                    .iter()
                    .map(|k| match obj.get(k) {
                        None | Some(serde_json::Value::Null) => String::new(),
                        Some(serde_json::Value::String(s)) => s.clone(),
                        Some(v) => v.to_string(),
                    })
                    .collect();
                rows.push(row);
            }
            return Ok(render_markdown_table(&rows));
        }
    }

    let pretty = serde_json::to_string_pretty(&value)
        .map_err(|e| ConvertError::Failed(format!("JSON 格式化失败: {e}")))?;
    Ok(format!("```json\n{pretty}\n```"))
}

pub fn xml_to_markdown(input: &str) -> Result<String, ConvertError> {
    // Detect RSS/Atom feeds and emit readable article entries; otherwise keep structured XML.
    let lower = input.to_ascii_lowercase();
    if lower.contains("<rss") || lower.contains("<feed") {
        let mut reader = Reader::from_str(input);
        reader.config_mut().trim_text(true);
        let mut buf = Vec::new();
        let mut in_item = false;
        let mut current_tag = String::new();
        let mut title = String::new();
        let mut link = String::new();
        let mut desc = String::new();
        let mut out = String::new();
        let mut items = 0usize;

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(e)) => {
                    let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                    if name == "item" || name == "entry" {
                        in_item = true;
                        title.clear();
                        link.clear();
                        desc.clear();
                    } else if in_item {
                        current_tag = name;
                        if current_tag == "link" {
                            for attr in e.attributes().flatten() {
                                if attr.key.as_ref() == b"href" {
                                    link = String::from_utf8_lossy(&attr.value).to_string();
                                }
                            }
                        }
                    }
                }
                Ok(Event::Empty(e)) => {
                    let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                    if in_item && name == "link" {
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"href" {
                                link = String::from_utf8_lossy(&attr.value).to_string();
                            }
                        }
                    }
                }
                Ok(Event::Text(e)) if in_item => {
                    if let Ok(t) = e.unescape() {
                        match current_tag.as_str() {
                            "title" => title.push_str(&t),
                            "link" if link.is_empty() => link.push_str(&t),
                            "description" | "summary" => desc.push_str(&t),
                            _ => {}
                        }
                    }
                }
                Ok(Event::CData(e)) if in_item => {
                    let t = String::from_utf8_lossy(&e);
                    match current_tag.as_str() {
                        "title" => title.push_str(&t),
                        "description" | "summary" => desc.push_str(&t),
                        _ => {}
                    }
                }
                Ok(Event::End(e)) => {
                    let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                    if name == "item" || name == "entry" {
                        if !title.is_empty() {
                            items += 1;
                            if !link.is_empty() {
                                out.push_str(&format!("## [{}]({})\n\n", title.trim(), link.trim()));
                            } else {
                                out.push_str(&format!("## {}\n\n", title.trim()));
                            }
                            if !desc.trim().is_empty() {
                                let clean = crate::converter::html::html_to_markdown(&desc, true);
                                if !clean.is_empty() {
                                    out.push_str(&clean);
                                    out.push_str("\n\n");
                                }
                            }
                        }
                        in_item = false;
                    }
                    current_tag.clear();
                }
                Ok(Event::Eof) => break,
                Err(_) => break,
                _ => {}
            }
            buf.clear();
        }
        if items > 0 {
            return Ok(out);
        }
    }

    Ok(format!("```xml\n{}\n```", input.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_csv_and_flat_json_to_tables() {
        let csv_md = delimited_to_markdown("name,role,score\nAlice,Engineer,95\nBob,PM,88\n", b',').unwrap();
        assert!(csv_md.contains("| name | role | score |"));
        assert!(csv_md.contains("| Alice | Engineer | 95 |"));

        let json_md = json_to_markdown(r#"[{"k":"a","v":1},{"k":"b","v":2}]"#).unwrap();
        assert!(json_md.contains("| k | v |"));
        assert!(json_md.contains("| a | 1 |"));
    }
}
