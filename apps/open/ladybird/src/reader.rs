//! Reader Mode extractor: locates the primary readable article content in a
//! DOM (`<article>`, `<main>`, `#mw-content-text`, or highest text-density
//! block), strips navigation/sidebar/footer/ad/infobox/tab clutter, and emits
//! clean structured blocks for Faceplate Reader Mode.
use crate::dom::{Document, Kind, DOCUMENT};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading(u8, String),
    Paragraph(String),
    Quote(String),
    Code(String),
    ListItem(String),
    Image { src: String, alt: String },
    Link { text: String, href: String },
}

#[derive(Clone, Debug)]
pub struct Article {
    pub title: String,
    pub byline: Option<String>,
    pub blocks: Vec<Block>,
}

const SKIP_TAGS: &[&str] = &[
    "head", "script", "style", "noscript", "nav", "header", "footer", "aside", "form", "button", "input", "select",
    "textarea", "svg", "math", "iframe", "canvas", "video", "audio", "template", "dialog", "menu", "figure",
];

const CLUTTER_TOKENS: &[&str] = &[
    "nav", "navbar", "navigation", "menu", "sidebar", "footer", "header", "cookie", "consent", "banner", "advert",
    "ad-", "ads", "promo", "social", "share", "related", "recommended", "comment", "comments", "breadcrumb", "toc",
    "table-of-contents", "navbox", "infobox", "hatnote", "mw-editsection", "mw-jump-link", "mw-indicators",
    "catlinks", "printfooter", "reflist", "references", "noprint", "nomobile", "vector-", "minerva-header",
    "page-actions", "page-tabs", "language-selector", "ambox", "mbox", "sistersitebox", "metadata", "sr-only",
    "visually-hidden", "skip-link", "dropdown", "modal", "popup", "toolbar", "search",
];

fn normalize_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = true;
    for ch in s.chars() {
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
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn is_clutter_node(d: &Document, node: usize) -> bool {
    let name = d.name(node);
    if SKIP_TAGS.contains(&name) && name != "figure" {
        return true;
    }
    if d.attribute(node, "hidden").is_some() {
        return true;
    }
    if let Some(role) = d.attribute(node, "role")
        && matches!(
            role.to_ascii_lowercase().as_str(),
            "navigation" | "banner" | "complementary" | "contentinfo" | "search" | "menu" | "menubar" | "tablist" | "dialog"
        )
    {
        return true;
    }
    if let Some(aria) = d.attribute(node, "aria-hidden")
        && aria.eq_ignore_ascii_case("true")
    {
        return true;
    }
    for attr in ["class", "id"] {
        if let Some(val) = d.attribute(node, attr) {
            let lower = val.to_ascii_lowercase();
            for token in lower.split(|c: char| c.is_whitespace() || c == '_') {
                if token.is_empty() {
                    continue;
                }
                if CLUTTER_TOKENS.iter().any(|&c| {
                    if let Some(prefix) = c.strip_suffix('-') {
                        token.starts_with(prefix)
                    } else {
                        token == c
                            || (token.len() > c.len()
                                && token.ends_with(c)
                                && token.as_bytes()[token.len() - c.len() - 1] == b'-')
                            || (token.len() > c.len()
                                && token.starts_with(c)
                                && token.as_bytes()[c.len()] == b'-')
                    }
                }) {
                    return true;
                }
            }
        }
    }
    false
}

/// Extract clean title from `<h1>` or `<title>` (stripping trailing ` - Site` / ` | Site`).
fn extract_title(d: &Document, root: usize) -> String {
    if let Some(h1) = d.find(root, "h1").or_else(|| d.find(DOCUMENT, "h1")) {
        let t = normalize_ws(&d.text(h1));
        if t.len() >= 3 && t.len() <= 200 {
            return t;
        }
    }
    let raw = d.title();
    for sep in [" - ", " | ", " — ", " – "] {
        if let Some((head, _)) = raw.split_once(sep)
            && head.trim().len() >= 3
        {
            return head.trim().to_string();
        }
    }
    raw
}

fn extract_byline(d: &Document) -> Option<String> {
    // Check <meta name="author" content="...">
    for idx in 1..=d.nodes.len() {
        if d.name(idx) == "meta"
            && let Some(name) = d.attribute(idx, "name")
            && (name.eq_ignore_ascii_case("author") || name.eq_ignore_ascii_case("article:author"))
            && let Some(content) = d.attribute(idx, "content")
        {
            let clean = normalize_ws(content);
            if !clean.is_empty() && clean.len() <= 120 {
                return Some(clean);
            }
        }
    }
    // Check rel="author" or .byline / .author
    for idx in 1..=d.nodes.len() {
        if !d.is_element(idx) {
            continue;
        }
        let is_author = d.attribute(idx, "rel").is_some_and(|r| r.eq_ignore_ascii_case("author"))
            || d.attribute(idx, "class").is_some_and(|c| {
                let l = c.to_ascii_lowercase();
                l.split_whitespace().any(|w| matches!(w, "byline" | "author" | "author-name" | "post-author"))
            });
        if is_author {
            let clean = normalize_ws(&d.text(idx));
            if clean.len() >= 2 && clean.len() <= 120 {
                return Some(clean);
            }
        }
    }
    None
}

/// Compute `(text_chars, link_chars, paragraphs)` bottom-up for every node in strictly O(N).
fn compute_all_metrics(d: &Document, body: usize) -> (Vec<bool>, Vec<(usize, usize, usize)>) {
    let n = d.nodes.len() + 1;
    let mut clutter = vec![false; n];
    let mut metrics = vec![(0usize, 0usize, 0usize); n];
    let mut order: Vec<(usize, bool)> = Vec::with_capacity(d.nodes.len());
    let mut stack = vec![(body, false)];

    while let Some((node, in_link)) = stack.pop() {
        if node != body && d.is_element(node) && is_clutter_node(d, node) {
            clutter[node] = true;
            continue;
        }
        order.push((node, in_link));
        let next_link = in_link || (d.name(node) == "a" && d.attribute(node, "href").is_some());
        for &c in d.node(node).children.iter().rev() {
            stack.push((c, next_link));
        }
    }

    for &(node, in_link) in order.iter().rev() {
        match &d.node(node).kind {
            Kind::Text(t) => {
                let len: usize = t.split_whitespace().map(str::len).sum();
                metrics[node] = (len, if in_link { len } else { 0 }, 0);
            }
            Kind::Element { name, .. } => {
                let mut tc = 0usize;
                let mut lc = 0usize;
                let mut ps = usize::from(name == "p");
                for &c in &d.node(node).children {
                    if !clutter[c] {
                        let (ctc, clc, cps) = metrics[c];
                        tc += ctc;
                        lc += clc;
                        ps += cps;
                    }
                }
                metrics[node] = (tc, lc, ps);
            }
            _ => {
                let mut tc = 0usize;
                let mut lc = 0usize;
                let mut ps = 0usize;
                for &c in &d.node(node).children {
                    if !clutter[c] {
                        let (ctc, clc, cps) = metrics[c];
                        tc += ctc;
                        lc += clc;
                        ps += cps;
                    }
                }
                metrics[node] = (tc, lc, ps);
            }
        }
    }
    (clutter, metrics)
}

fn find_content_root(d: &Document) -> (usize, Vec<bool>) {
    let body = d.find(DOCUMENT, "body").unwrap_or(DOCUMENT);
    let (clutter, metrics) = compute_all_metrics(d, body);

    // 1. Prefer Wikipedia's `.mw-parser-output` directly if present.
    for idx in 1..=d.nodes.len() {
        if !clutter[idx]
            && d.is_element(idx)
            && d.attribute(idx, "class").is_some_and(|c| c.split_whitespace().any(|w| w == "mw-parser-output"))
            && metrics[idx].0 >= 120
        {
            return (idx, clutter);
        }
    }
    // 2. Check explicit `<article>`, `<main>`, or `[role="main"]`.
    let mut best_semantic: Option<(usize, i64)> = None;
    for idx in 1..=d.nodes.len() {
        if clutter[idx] || !d.is_element(idx) {
            continue;
        }
        let name = d.name(idx);
        let is_semantic = name == "article"
            || name == "main"
            || d.attribute(idx, "role").is_some_and(|r| r.eq_ignore_ascii_case("main"));
        if is_semantic {
            let (chars, links, paras) = metrics[idx];
            if chars >= 120 {
                let link_density = links as f32 / chars.max(1) as f32;
                let score = (chars as f32 * (1.0 - link_density * 0.7)) as i64 + (paras as i64) * 60;
                if best_semantic.is_none_or(|(_, s)| score > s) {
                    best_semantic = Some((idx, score));
                }
            }
        }
    }
    if let Some((node, _)) = best_semantic {
        return (node, clutter);
    }

    // 3. Score candidate container blocks by text density in O(N).
    let mut best: Option<(usize, i64)> = None;
    for idx in 1..=d.nodes.len() {
        if clutter[idx] {
            continue;
        }
        let name = d.name(idx);
        if matches!(name, "div" | "section" | "td") {
            let (chars, links, paras) = metrics[idx];
            if chars >= 160 && paras >= 2 {
                let link_density = links as f32 / chars.max(1) as f32;
                if link_density < 0.55 {
                    let score = (chars as f32 * (1.0 - link_density)) as i64 + (paras as i64) * 80;
                    if best.is_none_or(|(_, s)| score > s) {
                        best = Some((idx, score));
                    }
                }
            }
        }
    }
    (best.map_or(body, |(n, _)| n), clutter)
}

/// Collect readable inline text of a block, skipping pre-computed clutter descendants.
fn clean_block_text(d: &Document, node: usize, clutter: &[bool]) -> String {
    let mut out = String::new();
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        match &d.node(n).kind {
            Kind::Text(t) => out.push_str(t),
            Kind::Element { name, .. } => {
                if n != node && clutter[n] {
                    continue;
                }
                if name == "br" {
                    out.push(' ');
                    continue;
                }
                for &c in d.node(n).children.iter().rev() {
                    stack.push(c);
                }
            }
            _ => {
                for &c in d.node(n).children.iter().rev() {
                    stack.push(c);
                }
            }
        }
    }
    normalize_ws(&out)
}

/// Extract structured readable content from a parsed DOM.
pub fn extract(doc: &Document) -> Option<Article> {
    let (root, clutter) = find_content_root(doc);
    let title = extract_title(doc, root);
    let byline = extract_byline(doc);
    let mut blocks: Vec<Block> = Vec::new();
    let mut total_text = 0usize;

    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if n != root && clutter[n] {
            continue;
        }
        if blocks.len() >= 1500 {
            break;
        }
        let Kind::Element { name, .. } = &doc.node(n).kind else {
            for &c in doc.node(n).children.iter().rev() {
                stack.push(c);
            }
            continue;
        };
        match name.as_str() {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = name.as_bytes()[1].saturating_sub(b'0').clamp(1, 6);
                let text = clean_block_text(doc, n, &clutter);
                if !text.is_empty() {
                    if !(level == 1 && blocks.is_empty() && text.eq_ignore_ascii_case(&title)) {
                        total_text += text.len();
                        blocks.push(Block::Heading(level, text));
                    }
                }
            }
            "p" => {
                let text = clean_block_text(doc, n, &clutter);
                if text.len() >= 2 {
                    total_text += text.len();
                    blocks.push(Block::Paragraph(text));
                }
            }
            "blockquote" => {
                let text = clean_block_text(doc, n, &clutter);
                if !text.is_empty() {
                    total_text += text.len();
                    blocks.push(Block::Quote(text));
                }
            }
            "pre" => {
                let text = doc.text(n);
                let trimmed = text.trim_matches('\n');
                if !trimmed.is_empty() {
                    total_text += trimmed.len();
                    blocks.push(Block::Code(trimmed.to_string()));
                }
            }
            "li" => {
                let text = clean_block_text(doc, n, &clutter);
                if text.len() >= 2 {
                    total_text += text.len();
                    blocks.push(Block::ListItem(text));
                }
            }
            "img" => {
                if let Some(src) = doc.attribute(n, "src").map(str::trim).filter(|s| !s.is_empty() && !s.starts_with("data:")) {
                    let w = doc.attribute(n, "width").and_then(|v| v.trim().parse::<u32>().ok());
                    let h = doc.attribute(n, "height").and_then(|v| v.trim().parse::<u32>().ok());
                    if w.is_none_or(|x| x >= 48) && h.is_none_or(|y| y >= 48) {
                        let alt = normalize_ws(doc.attribute(n, "alt").unwrap_or(""));
                        blocks.push(Block::Image { src: src.to_string(), alt });
                    }
                }
            }
            "a" if blocks.last().is_none() || matches!(blocks.last(), Some(Block::Heading(..) | Block::ListItem(..))) => {
                let text = clean_block_text(doc, n, &clutter);
                if let Some(href) = doc.attribute(n, "href")
                    && text.len() >= 4
                {
                    let parent_name = doc.name(doc.node(n).parent);
                    if !matches!(parent_name, "p" | "li" | "blockquote" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
                        total_text += text.len();
                        blocks.push(Block::Link { text, href: href.to_string() });
                        continue;
                    }
                }
                for &c in doc.node(n).children.iter().rev() {
                    stack.push(c);
                }
            }
            _ => {
                for &c in doc.node(n).children.iter().rev() {
                    stack.push(c);
                }
            }
        }
    }

    if blocks.is_empty() && total_text == 0 {
        return None;
    }
    Some(Article { title, byline, blocks })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_article_and_strips_nav_and_wiki_clutter() {
        let html = r#"<html><head><title>Ladybird - Wikipedia</title><meta name="author" content="Ada Lovelace"></head>
        <body>
            <header><nav><a href="/">Main menu</a><a href="/talk">Talk</a></nav></header>
            <div class="mw-parser-output">
                <h1>Ladybird</h1>
                <div class="infobox"><table><tr><td>Infobox junk</td></tr></table></div>
                <p>Ladybird is an independent web browser engine built from scratch.</p>
                <h2>History<span class="mw-editsection">[edit]</span></h2>
                <p>Development began as a companion browser for SerenityOS.</p>
                <blockquote>A truly independent web engine for everyone.</blockquote>
                <ul><li>Fast Rust HTML parser</li><li>Clean mobile layout</li></ul>
                <pre>fn main() { println!("hi"); }</pre>
            </div>
            <footer><p>Copyright footer clutter</p></footer>
        </body></html>"#;
        let doc = crate::dom::parse(html);
        let art = extract(&doc).expect("article");
        assert_eq!(art.title, "Ladybird");
        assert_eq!(art.byline.as_deref(), Some("Ada Lovelace"));
        assert!(art.blocks.iter().any(|b| matches!(b, Block::Paragraph(p) if p.contains("independent web browser"))));
        assert!(art.blocks.iter().any(|b| matches!(b, Block::Heading(2, h) if h == "History")));
        assert!(art.blocks.iter().any(|b| matches!(b, Block::Quote(q) if q.contains("independent web engine"))));
        assert!(art.blocks.iter().any(|b| matches!(b, Block::ListItem(i) if i.contains("Fast Rust"))));
        assert!(art.blocks.iter().any(|b| matches!(b, Block::Code(c) if c.contains("fn main()"))));
        // Ensure nav, infobox, editsection, and footer were stripped!
        for b in &art.blocks {
            let s = format!("{b:?}");
            assert!(!s.contains("Main menu"), "nav leaked: {s}");
            assert!(!s.contains("Infobox junk"), "infobox leaked: {s}");
            assert!(!s.contains("[edit]"), "editsection leaked: {s}");
            assert!(!s.contains("Copyright footer"), "footer leaked: {s}");
        }
    }
}
