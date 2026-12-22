use scraper::{ElementRef, Html, Node};

use crate::converter::{normalize_markdown, render_markdown_table};

const ALWAYS_SKIP_TAGS: &[&str] = &["script", "style", "noscript", "svg", "iframe", "template", "head"];
const BOILERPLATE_TAGS: &[&str] = &["nav", "footer", "aside"];

/// Convert an HTML document or fragment into clean Markdown.
/// When `strip_nav` is true, `<nav>`, `<footer>`, and `<aside>` elements are omitted.
pub fn html_to_markdown(html: &str, strip_nav: bool) -> String {
    let document = Html::parse_document(html);
    let mut ctx = RenderCtx {
        out: String::new(),
        strip_nav,
        in_pre: false,
        list_depth: 0,
    };

    let root = document.root_element();
    for child in root.children() {
        ctx.render_node(child);
    }
    normalize_markdown(&ctx.out)
}

struct RenderCtx {
    out: String,
    strip_nav: bool,
    in_pre: bool,
    list_depth: usize,
}

impl RenderCtx {
    fn ensure_blank_line(&mut self) {
        if self.out.is_empty() {
            return;
        }
        let trimmed = self.out.trim_end_matches([' ', '\t']);
        if trimmed.ends_with("\n\n") {
            return;
        }
        if trimmed.ends_with('\n') {
            self.out.push('\n');
        } else {
            self.out.push_str("\n\n");
        }
    }

    fn ensure_newline(&mut self) {
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
    }

    fn should_skip_tag(&self, tag: &str) -> bool {
        ALWAYS_SKIP_TAGS.contains(&tag) || (self.strip_nav && BOILERPLATE_TAGS.contains(&tag))
    }

    fn render_node(&mut self, node: ego_tree::NodeRef<'_, Node>) {
        match node.value() {
            Node::Text(text) => {
                if self.in_pre {
                    self.out.push_str(text);
                } else {
                    let collapsed = collapse_inline_ws(text);
                    if !collapsed.is_empty() {
                        if collapsed.starts_with(' ')
                            && (self.out.is_empty()
                                || self.out.ends_with([' ', '\n', '\t', '(', '[']))
                        {
                            self.out.push_str(collapsed.trim_start());
                        } else {
                            self.out.push_str(&collapsed);
                        }
                    }
                }
            }
            Node::Element(el) => {
                let tag = el.name();
                if self.should_skip_tag(tag) {
                    return;
                }
                let el_ref = ElementRef::wrap(node).expect("element node");
                self.render_element(tag, el_ref);
            }
            _ => {}
        }
    }

    fn render_children(&mut self, el: ElementRef<'_>) {
        for child in el.children() {
            self.render_node(child);
        }
    }

    fn render_element(&mut self, tag: &str, el: ElementRef<'_>) {
        match tag {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = tag.as_bytes()[1].saturating_sub(b'0') as usize;
                let text = collect_inline_text(el, self.strip_nav);
                let text = text.trim();
                if !text.is_empty() {
                    self.ensure_blank_line();
                    for _ in 0..level {
                        self.out.push('#');
                    }
                    self.out.push(' ');
                    self.out.push_str(text);
                    self.out.push_str("\n\n");
                }
            }
            "p" | "section" | "article" | "main" | "div" => {
                let is_block = tag == "p";
                if is_block {
                    self.ensure_blank_line();
                } else if !self.out.is_empty() && !self.out.ends_with('\n') {
                    self.out.push('\n');
                }
                self.render_children(el);
                if is_block {
                    self.ensure_blank_line();
                } else {
                    self.ensure_newline();
                }
            }
            "br" => self.out.push('\n'),
            "hr" => {
                self.ensure_blank_line();
                self.out.push_str("---\n\n");
            }
            "strong" | "b" => {
                let text = collect_inline_text(el, self.strip_nav);
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    self.out.push_str("**");
                    self.out.push_str(trimmed);
                    self.out.push_str("**");
                }
            }
            "em" | "i" => {
                let text = collect_inline_text(el, self.strip_nav);
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    self.out.push('*');
                    self.out.push_str(trimmed);
                    self.out.push('*');
                }
            }
            "code" if !self.in_pre => {
                let raw: String = el.text().collect();
                let trimmed = raw.trim();
                if !trimmed.is_empty() {
                    if trimmed.contains('`') {
                        self.out.push_str("`` ");
                        self.out.push_str(trimmed);
                        self.out.push_str(" ``");
                    } else {
                        self.out.push('`');
                        self.out.push_str(trimmed);
                        self.out.push('`');
                    }
                }
            }
            "pre" => {
                let mut lang = "";
                for child in el.children() {
                    if let Some(c_el) = ElementRef::wrap(child)
                        && c_el.value().name() == "code"
                        && let Some(class) = c_el.value().attr("class")
                    {
                        for token in class.split_whitespace() {
                            if let Some(l) = token.strip_prefix("language-") {
                                lang = l;
                                break;
                            }
                        }
                    }
                }
                self.ensure_blank_line();
                self.out.push_str("```");
                self.out.push_str(lang);
                self.out.push('\n');
                let prev = self.in_pre;
                self.in_pre = true;
                self.render_children(el);
                self.in_pre = prev;
                if !self.out.ends_with('\n') {
                    self.out.push('\n');
                }
                self.out.push_str("```\n\n");
            }
            "blockquote" => {
                let inner = {
                    let mut sub = RenderCtx {
                        out: String::new(),
                        strip_nav: self.strip_nav,
                        in_pre: false,
                        list_depth: 0,
                    };
                    sub.render_children(el);
                    normalize_markdown(&sub.out)
                };
                if !inner.is_empty() {
                    self.ensure_blank_line();
                    for line in inner.lines() {
                        self.out.push_str("> ");
                        self.out.push_str(line);
                        self.out.push('\n');
                    }
                    self.out.push('\n');
                }
            }
            "ul" => {
                if self.list_depth == 0 {
                    self.ensure_blank_line();
                } else {
                    self.ensure_newline();
                }
                self.list_depth += 1;
                for child in el.children() {
                    if let Some(li) = ElementRef::wrap(child)
                        && li.value().name() == "li"
                    {
                        self.render_list_item(li, "- ");
                    }
                }
                self.list_depth -= 1;
                if self.list_depth == 0 {
                    self.out.push('\n');
                }
            }
            "ol" => {
                if self.list_depth == 0 {
                    self.ensure_blank_line();
                } else {
                    self.ensure_newline();
                }
                self.list_depth += 1;
                let mut idx = 1usize;
                for child in el.children() {
                    if let Some(li) = ElementRef::wrap(child)
                        && li.value().name() == "li"
                    {
                        let marker = format!("{idx}. ");
                        self.render_list_item(li, &marker);
                        idx += 1;
                    }
                }
                self.list_depth -= 1;
                if self.list_depth == 0 {
                    self.out.push('\n');
                }
            }
            "a" => {
                let text = collect_inline_text(el, self.strip_nav);
                let label = text.trim();
                let href = el.value().attr("href").unwrap_or("").trim();
                if label.is_empty() {
                    return;
                }
                if href.is_empty() || href.starts_with("javascript:") {
                    self.out.push_str(label);
                } else {
                    self.out.push('[');
                    self.out.push_str(label);
                    self.out.push_str("](");
                    self.out.push_str(href);
                    self.out.push(')');
                }
            }
            "img" => {
                let alt = el.value().attr("alt").unwrap_or("").trim();
                let src = el.value().attr("src").unwrap_or("").trim();
                if !src.is_empty() && !src.starts_with("data:") {
                    self.out.push_str("![");
                    self.out.push_str(alt);
                    self.out.push_str("](");
                    self.out.push_str(src);
                    self.out.push(')');
                } else if !alt.is_empty() {
                    self.out.push_str(alt);
                }
            }
            "table" => {
                let rows = extract_table_rows(el, self.strip_nav);
                if !rows.is_empty() {
                    self.ensure_blank_line();
                    self.out.push_str(&render_markdown_table(&rows));
                    self.out.push_str("\n\n");
                }
            }
            _ => {
                self.render_children(el);
            }
        }
    }

    fn render_list_item(&mut self, li: ElementRef<'_>, marker: &str) {
        let indent = "  ".repeat(self.list_depth.saturating_sub(1));
        let mut sub = RenderCtx {
            out: String::new(),
            strip_nav: self.strip_nav,
            in_pre: false,
            list_depth: self.list_depth,
        };
        sub.render_children(li);
        let content = normalize_markdown(&sub.out);
        if content.is_empty() {
            return;
        }
        self.ensure_newline();
        self.out.push_str(&indent);
        self.out.push_str(marker);
        self.out.push_str(&content);
        self.out.push('\n');
    }
}

fn collect_inline_text(el: ElementRef<'_>, strip_nav: bool) -> String {
    let mut sub = RenderCtx {
        out: String::new(),
        strip_nav,
        in_pre: false,
        list_depth: 0,
    };
    sub.render_children(el);
    collapse_inline_ws(&sub.out)
}

fn collapse_inline_ws(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_ws = false;
    for ch in input.chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    out
}

fn extract_table_rows(table: ElementRef<'_>, strip_nav: bool) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    for tr in collect_direct_tr_rows(table) {
        let mut row = Vec::new();
        for cell in tr.children() {
            if let Some(el) = ElementRef::wrap(cell) {
                let name = el.value().name();
                if name == "th" || name == "td" {
                    let text = collect_inline_text(el, strip_nav);
                    row.push(text.trim().to_string());
                }
            }
        }
        if !row.is_empty() {
            rows.push(row);
        }
    }
    rows
}

fn collect_direct_tr_rows(table: ElementRef<'_>) -> Vec<ElementRef<'_>> {
    let mut rows = Vec::new();
    for child in table.children() {
        if let Some(el) = ElementRef::wrap(child) {
            match el.value().name() {
                "tr" => rows.push(el),
                "thead" | "tbody" | "tfoot" => {
                    for sub in el.children() {
                        if let Some(tr) = ElementRef::wrap(sub)
                            && tr.value().name() == "tr"
                        {
                            rows.push(tr);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_nav_and_scripts_when_enabled() {
        let html = r#"
        <html><head><title>Demo</title><script>bad()</script><style>.a{}</style></head>
        <body>
          <nav><a href="/">Home</a> | <a href="/about">About</a></nav>
          <h1>Q4 Review</h1>
          <p>Revenue grew <strong>24%</strong> YoY.</p>
          <ul><li>Launch v2</li><li>Add SSO</li></ul>
          <table><tr><th>Region</th><th>Rev</th></tr><tr><td>NA</td><td>$1.2M</td></tr></table>
          <footer>Copyright 2026</footer>
        </body></html>"#;

        let md = html_to_markdown(html, true);
        assert!(!md.contains("Home"));
        assert!(!md.contains("Copyright"));
        assert!(!md.contains("bad()"));
        assert!(md.contains("# Q4 Review"));
        assert!(md.contains("**24%**"));
        assert!(md.contains("- Launch v2"));
        assert!(md.contains("| Region | Rev |"));
        assert!(md.contains("| NA | $1.2M |"));

        let with_nav = html_to_markdown(html, false);
        assert!(with_nav.contains("[Home](/)"));
    }
}
