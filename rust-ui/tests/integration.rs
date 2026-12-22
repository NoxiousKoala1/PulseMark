use std::fs;
use std::io::Write;
use std::path::PathBuf;

use pulsemark::backend::{collect_batch_files, resolve_batch_output_path};
use pulsemark::cli::parse_args;
use pulsemark::converter::{self, html};
use pulsemark::model::{BatchOutputMode, ConvertOptions, EngineMode, EngineUsed};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pulsemark_it_{}_{}", std::process::id(), name));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn builtin_opts() -> ConvertOptions {
    ConvertOptions {
        engine_mode: EngineMode::BuiltinOnly,
        ..ConvertOptions::default()
    }
}

fn write_zip(path: &PathBuf, entries: &[(&str, &[u8])]) {
    let file = fs::File::create(path).unwrap();
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default();
    for (name, data) in entries {
        zip.start_file(*name, opts).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn html_rich_elements_and_nav_toggle() {
    let input = r#"
    <!DOCTYPE html>
    <html>
      <head><title>Spec</title><style>.h{color:red}</style><script>alert(1)</script></head>
      <body>
        <nav><a href="/">Home</a></nav>
        <aside>Sidebar Ad</aside>
        <h1>API Spec</h1>
        <p>Use <code>GET /items</code> for <em>fast</em> <strong>queries</strong>.</p>
        <blockquote><p>Note: rate limited</p></blockquote>
        <pre><code class="language-rust">fn main() {}</code></pre>
        <ol><li>First</li><li>Second</li></ol>
        <p>Visit <a href="https://example.com">Example</a> and <img alt="Logo" src="https://example.com/logo.png"></p>
        <table><thead><tr><th>Key</th><th>Val</th></tr></thead><tbody><tr><td>a|b</td><td>1</td></tr></tbody></table>
        <footer>© 2026</footer>
      </body>
    </html>"#;

    let stripped = html::html_to_markdown(input, true);
    assert!(!stripped.contains("Home"));
    assert!(!stripped.contains("Sidebar Ad"));
    assert!(!stripped.contains("© 2026"));
    assert!(!stripped.contains("alert(1)"));
    assert!(stripped.contains("# API Spec"));
    assert!(stripped.contains("`GET /items`"));
    assert!(stripped.contains("*fast*"));
    assert!(stripped.contains("**queries**"));
    assert!(stripped.contains("> Note: rate limited"));
    assert!(stripped.contains("```rust\nfn main() {}\n```"));
    assert!(stripped.contains("1. First"));
    assert!(stripped.contains("2. Second"));
    assert!(stripped.contains("[Example](https://example.com)"));
    assert!(stripped.contains("![Logo](https://example.com/logo.png)"));
    assert!(stripped.contains("| a\\|b | 1 |"));

    let kept = html::html_to_markdown(input, false);
    assert!(kept.contains("[Home](/)"));
    assert!(kept.contains("Sidebar Ad"));
    assert!(kept.contains("© 2026"));
}

#[test]
fn csv_tsv_json_and_rss_conversion() {
    let dir = temp_dir("structured");

    let csv_path = dir.join("team.csv");
    fs::write(&csv_path, "name,note\nAlice,\"a, b | c\"\nBob,PM\n").unwrap();
    let res = converter::convert(csv_path.to_str().unwrap(), &builtin_opts()).unwrap();
    assert_eq!(res.engine, EngineUsed::BuiltinRust);
    assert!(res.markdown.contains("| name | note |"));
    assert!(res.markdown.contains("| Alice | a, b \\| c |"));

    let tsv_path = dir.join("team.tsv");
    fs::write(&tsv_path, "k\tv\nx\t1\n").unwrap();
    let res = converter::convert(tsv_path.to_str().unwrap(), &builtin_opts()).unwrap();
    assert!(res.markdown.contains("| k | v |"));
    assert!(res.markdown.contains("| x | 1 |"));

    let json_table = dir.join("rows.json");
    fs::write(&json_table, r#"[{"id":1,"name":"alpha"},{"id":2,"name":"beta"}]"#).unwrap();
    let res = converter::convert(json_table.to_str().unwrap(), &builtin_opts()).unwrap();
    assert!(res.markdown.contains("| id | name |"));
    assert!(res.markdown.contains("| 1 | alpha |"));

    let json_nested = dir.join("nested.json");
    fs::write(&json_nested, r#"{"app":"PulseMark","meta":{"ok":true}}"#).unwrap();
    let res = converter::convert(json_nested.to_str().unwrap(), &builtin_opts()).unwrap();
    assert!(res.markdown.starts_with("```json\n"));

    let rss_path = dir.join("feed.xml");
    fs::write(
        &rss_path,
        r#"<rss version="2.0"><channel><item><title>Release 0.1</title><link>https://example.com/r1</link><description><![CDATA[<p>Hello <b>world</b></p>]]></description></item></channel></rss>"#,
    )
    .unwrap();
    let res = converter::convert(rss_path.to_str().unwrap(), &builtin_opts()).unwrap();
    assert!(res.markdown.contains("## [Release 0.1](https://example.com/r1)"));
    assert!(res.markdown.contains("**world**"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn docx_preserves_headings_links_and_avoids_blank_table_header() {
    let dir = temp_dir("docx");
    let docx_path = dir.join("brief.docx");
    write_zip(
        &docx_path,
        &[
            (
                "[Content_Types].xml",
                br#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
</Types>"#,
            ),
            (
                "word/_rels/document.xml.rels",
                br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdLink" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com"/>
</Relationships>"#,
            ),
            (
                "word/styles.xml",
                br#"<?xml version="1.0" encoding="UTF-8"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:style w:type="paragraph" w:styleId="H2"><w:name w:val="heading 2"/></w:style>
</w:styles>"#,
            ),
            (
                "word/document.xml",
                br#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <w:body>
    <w:p><w:pPr><w:pStyle w:val="H2"/></w:pPr><w:r><w:t>Overview</w:t></w:r></w:p>
    <w:p><w:r><w:t>See </w:t></w:r><w:hyperlink r:id="rIdLink"><w:r><w:t>docs</w:t></w:r></w:hyperlink><w:r><w:t> and </w:t></w:r><w:r><w:rPr><w:b/><w:i/></w:rPr><w:t>notes</w:t></w:r>.</w:p>
    <w:tbl>
      <w:tr><w:tc><w:p><w:r><w:t>Col1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Col2</w:t></w:r></w:p></w:tc></w:tr>
      <w:tr><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr>
    </w:tbl>
  </w:body>
</w:document>"#,
            ),
        ],
    );

    let res = converter::convert(docx_path.to_str().unwrap(), &builtin_opts()).unwrap();
    assert!(res.markdown.contains("## Overview"));
    assert!(res.markdown.contains("[docs](https://example.com)"));
    assert!(res.markdown.contains("***notes***"));
    assert!(res.markdown.contains("| Col1 | Col2 |\n| --- | --- |\n| A | B |"));
    assert!(!res.markdown.contains("|  |  |"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn pptx_sorts_slides_numerically_and_includes_notes() {
    let dir = temp_dir("pptx");
    let pptx_path = dir.join("deck.pptx");
    let slide = |title: &str, body: &str| {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>{title}</a:t></a:r></a:p></p:txBody></p:sp>
    <p:sp><p:nvSpPr><p:nvPr/></p:nvSpPr><p:txBody><a:p><a:r><a:t>{body}</a:t></a:r></a:p></p:txBody></p:sp>
  </p:spTree></p:cSld>
</p:sld>"#
        )
    };
    let s2 = slide("Slide Two", "Second body");
    let s10 = slide("Slide Ten", "Tenth body");
    let n2 = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:notes xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Remember demo</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld>
</p:notes>"#;
    let rel2 = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide2.xml"/>
</Relationships>"#;

    write_zip(
        &pptx_path,
        &[
            ("ppt/slides/slide10.xml", s10.as_bytes()),
            ("ppt/slides/slide2.xml", s2.as_bytes()),
            ("ppt/slides/_rels/slide2.xml.rels", rel2.as_bytes()),
            ("ppt/notesSlides/notesSlide2.xml", n2.as_bytes()),
        ],
    );

    let res = converter::convert(pptx_path.to_str().unwrap(), &builtin_opts()).unwrap();
    let idx2 = res.markdown.find("<!-- Slide number: 2 -->").unwrap();
    let idx10 = res.markdown.find("<!-- Slide number: 10 -->").unwrap();
    assert!(idx2 < idx10, "slide 2 must appear before slide 10");
    assert!(res.markdown.contains("### Notes:\nRemember demo"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn epub_reads_spine_order() {
    let dir = temp_dir("epub");
    let epub_path = dir.join("book.epub");
    write_zip(
        &epub_path,
        &[
            (
                "META-INF/container.xml",
                br#"<?xml version="1.0"?><container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#,
            ),
            (
                "OEBPS/content.opf",
                br#"<?xml version="1.0"?><package>
                  <manifest>
                    <item id="ch1" href="ch1.xhtml"/>
                    <item id="ch2" href="ch2.xhtml"/>
                  </manifest>
                  <spine>
                    <itemref idref="ch1"/>
                    <itemref idref="ch2"/>
                  </spine>
                </package>"#,
            ),
            ("OEBPS/ch1.xhtml", b"<html><body><h1>Chapter 1</h1><p>Alpha</p></body></html>"),
            ("OEBPS/ch2.xhtml", b"<html><body><h1>Chapter 2</h1><p>Beta</p></body></html>"),
        ],
    );

    let res = converter::convert(epub_path.to_str().unwrap(), &builtin_opts()).unwrap();
    assert!(res.markdown.find("# Chapter 1").unwrap() < res.markdown.find("# Chapter 2").unwrap());
    assert!(res.markdown.contains("Alpha"));
    assert!(res.markdown.contains("Beta"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn zip_skips_macos_junk_and_converts_nested_files() {
    let dir = temp_dir("zip");
    let zip_path = dir.join("pack.zip");
    write_zip(
        &zip_path,
        &[
            ("__MACOSX/._junk.html", b"<p>junk</p>"),
            ("a.csv", b"c1,c2\n1,2\n"),
            ("sub/page.html", b"<nav>skip</nav><h2>Title</h2><p>Body</p>"),
        ],
    );

    let res = converter::convert(zip_path.to_str().unwrap(), &builtin_opts()).unwrap();
    assert!(!res.markdown.contains("junk"));
    assert!(!res.markdown.contains("skip"));
    assert!(res.markdown.contains("## File: a.csv"));
    assert!(res.markdown.contains("## File: sub/page.html"));
    assert!(res.markdown.contains("## Title"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn pdf_valid_and_scanned_fallback_detection() {
    let dir = temp_dir("pdf");
    let make_pdf = |stream: &[u8]| -> Vec<u8> {
        let objs: Vec<Vec<u8>> = vec![
            b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_vec(),
            b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n".to_vec(),
            b"3 0 obj\n<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 4 0 R >> >> /MediaBox [0 0 612 792] /Contents 5 0 R >>\nendobj\n".to_vec(),
            b"4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".to_vec(),
            [
                format!("5 0 obj\n<< /Length {} >>\nstream\n", stream.len()).into_bytes(),
                stream.to_vec(),
                b"endstream\nendobj\n".to_vec(),
            ]
            .concat(),
        ];
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![0usize];
        for o in &objs {
            offsets.push(pdf.len());
            pdf.extend_from_slice(o);
        }
        let xref = pdf.len();
        pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for off in &offsets[1..] {
            pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1)
                .as_bytes(),
        );
        pdf
    };

    let good = dir.join("good.pdf");
    fs::write(&good, make_pdf(b"BT\n/F1 12 Tf\n72 720 Td\n(Hello Rust PDF) Tj\nET\n")).unwrap();
    let res = converter::convert(good.to_str().unwrap(), &builtin_opts()).unwrap();
    assert_eq!(res.engine, EngineUsed::BuiltinRust);
    assert!(res.markdown.contains("Hello Rust PDF"));

    let scanned = dir.join("empty.pdf");
    fs::write(&scanned, make_pdf(b"BT\nET\n")).unwrap();
    let err = converter::convert(scanned.to_str().unwrap(), &builtin_opts()).unwrap_err();
    assert!(err.should_fallback(), "empty/scanned PDF must trigger fallback");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn gb18030_decoding_fallback_and_batch_helpers() {
    let dir = temp_dir("gbk");
    let gbk_txt = dir.join("legacy.txt");
    let (encoded, _, _) = encoding_rs::GB18030.encode("中文测试内容");
    fs::write(&gbk_txt, &*encoded).unwrap();
    let res = converter::convert(gbk_txt.to_str().unwrap(), &builtin_opts()).unwrap();
    assert!(res.markdown.contains("中文测试内容"));
    assert!(res.warnings.iter().any(|w| w.contains("GB18030")));

    let sub = dir.join("nested");
    fs::create_dir_all(&sub).unwrap();
    let html_file = sub.join("a.html");
    fs::write(&html_file, "<h1>Hi</h1>").unwrap();
    let files = collect_batch_files(&dir, true, "html");
    assert_eq!(files, vec![html_file.clone()]);

    let out = resolve_batch_output_path(&html_file, &dir, BatchOutputMode::TargetDirectory, "/tmp/out");
    assert_eq!(out, PathBuf::from("/tmp/out/nested/a.md"));

    let args: Vec<String> = ["-r", "--ext", "pdf,docx", "--engine", "auto", "docs"]
        .into_iter()
        .map(String::from)
        .collect();
    let parsed = parse_args(&args).unwrap();
    assert!(parsed.recursive);
    assert_eq!(parsed.extensions.as_deref(), Some("pdf,docx"));
    assert_eq!(parsed.engine_mode, Some(EngineMode::Auto));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn html_list_item_paragraph_and_nested_list() {
    let input = r#"<ul>
      <li><p>Paragraph inside li</p></li>
      <li></li>
      <li>Outer<ul><li>Inner</li></ul></li>
    </ul>"#;
    let md = html::html_to_markdown(input, true);
    assert!(md.contains("- Paragraph inside li"), "got:\n{md}");
    assert!(!md.contains("-\n"), "dangling bullet found:\n{md}");
    assert!(md.contains("- Outer\n  - Inner"), "got:\n{md}");
}

#[test]
fn csv_crlf_cell_does_not_emit_double_space() {
    let dir = temp_dir("csv_crlf");
    let csv_path = dir.join("crlf.csv");
    fs::write(&csv_path, "name,note\r\nAlice,\"line1\r\nline2 | pipe\"\r\n").unwrap();
    let res = converter::convert(csv_path.to_str().unwrap(), &builtin_opts()).unwrap();
    assert!(
        res.markdown.contains(r"| Alice | line1 line2 \| pipe |"),
        "got:\n{}",
        res.markdown
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn docx_list_style_and_blank_table_row_filtered() {
    let dir = temp_dir("docx_regressions");
    let docx_path = dir.join("regressions.docx");
    write_zip(
        &docx_path,
        &[
            (
                "word/styles.xml",
                br#"<?xml version="1.0" encoding="UTF-8"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:style w:type="paragraph" w:styleId="CustomBullet"><w:name w:val="List Bullet"/></w:style>
</w:styles>"#,
            ),
            (
                "word/document.xml",
                br#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:pPr><w:pStyle w:val="ListBullet"/></w:pPr><w:r><w:t>Item A</w:t></w:r></w:p>
    <w:p><w:pPr><w:pStyle w:val="CustomBullet"/></w:pPr><w:r><w:t>Item B</w:t></w:r></w:p>
    <w:tbl>
      <w:tr><w:tc><w:p><w:r/></w:p></w:tc><w:tc><w:p><w:r/></w:p></w:tc></w:tr>
      <w:tr><w:tc><w:p><w:r><w:t>Key</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Val</w:t></w:r></w:p></w:tc></w:tr>
      <w:tr><w:tc><w:p><w:r><w:t>X</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>1</w:t></w:r></w:p></w:tc></w:tr>
    </w:tbl>
  </w:body>
</w:document>"#,
            ),
        ],
    );

    let res = converter::convert(docx_path.to_str().unwrap(), &builtin_opts()).unwrap();
    assert!(res.markdown.contains("- Item A"), "got:\n{}", res.markdown);
    assert!(res.markdown.contains("- Item B"), "got:\n{}", res.markdown);
    assert!(
        res.markdown.contains("| Key | Val |\n| --- | --- |\n| X | 1 |"),
        "got:\n{}",
        res.markdown
    );
    assert!(!res.markdown.contains("|  |  |"), "got:\n{}", res.markdown);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn epub_decodes_percent_encoded_href_and_warns_on_missing() {
    let dir = temp_dir("epub_encoded");
    let epub_path = dir.join("encoded.epub");
    write_zip(
        &epub_path,
        &[
            (
                "META-INF/container.xml",
                br#"<?xml version="1.0"?><container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#,
            ),
            (
                "OEBPS/content.opf",
                br#"<?xml version="1.0"?><package>
                  <manifest>
                    <item id="ch1" href="ch%201.xhtml"/>
                    <item id="missing" href="nope.xhtml"/>
                  </manifest>
                  <spine>
                    <itemref idref="ch1"/>
                    <itemref idref="missing"/>
                  </spine>
                </package>"#,
            ),
            ("OEBPS/ch 1.xhtml", b"<html><body><h1>Chapter One</h1></body></html>"),
        ],
    );

    let res = converter::convert(epub_path.to_str().unwrap(), &builtin_opts()).unwrap();
    assert!(res.markdown.contains("# Chapter One"), "got:\n{}", res.markdown);
    assert!(
        res.warnings.iter().any(|w| w.contains("OEBPS/nope.xhtml")),
        "expected missing chapter warning, got: {:?}",
        res.warnings
    );
    let _ = fs::remove_dir_all(&dir);
}
