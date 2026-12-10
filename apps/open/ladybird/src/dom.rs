//! The document that Ladybird's HTML tree builder builds. In Ladybird the
//! tree builder calls back into LibWeb's C++ DOM through the
//! `ladybird_html_parser_*` functions; this module answers the same calls
//! with a plain Rust node arena. Node handles are indices into the arena
//! plus one, so that 0 can mean "no node", as the tree builder expects.
//! The tree operations follow the fake DOM in Ladybird's own parser tests
//! (Libraries/LibWeb/HTML/Parser/Rust/src/parser/test_host.rs, BSD-2-Clause,
//! the Ladybird developers), extended to keep names, attributes and text,
//! with hard memory/depth bounds and iterative traversals.
use std::cell::RefCell;
use std::ffi::c_void;

use libweb_html_tokenizer::code_units::RustFfiHtmlUtf16View;
use libweb_html_tokenizer::parser::{
    rust_html_parser_create, rust_html_parser_destroy, rust_html_parser_pop_all_open_elements,
    rust_html_parser_run_document, rust_html_parser_take_pending_script, rust_html_parser_take_pending_svg_script,
    RustFfiHtmlNamespace, RustFfiHtmlParserAttribute, RustFfiHtmlParserRunResult, RustFfiHtmlQuirksMode,
    RustFfiHtmlShadowRootMode, RustFfiHtmlSlotAssignmentMode,
};
use libweb_html_tokenizer::{rust_html_tokenizer_create_from_utf16, rust_html_tokenizer_destroy, rust_html_tokenizer_insert_eof};

use crate::ak_runtime::string_of;

/// Where the tree builder inserts a child when it means "at the end".
const APPEND: usize = usize::MAX;
pub const DOCUMENT: usize = 1;
/// Reserved detached sink node returned once `MAX_DOM_NODES` is reached.
const OVERFLOW_SINK: usize = 2;

/// Hard security & memory bounds for untrusted web pages.
pub const MAX_HTML_BYTES: usize = 4 << 20;
pub const MAX_DOM_NODES: usize = 50_000;
pub const MAX_DOM_DEPTH: usize = 256;
const MAX_ATTRIBUTES_PER_ELEMENT: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Document,
    DocumentType,
    Fragment,
    ShadowRoot,
    Element { html: bool, name: String, attributes: Vec<(String, String)> },
    Text(String),
    Comment,
}

#[derive(Debug)]
pub struct Node {
    pub kind: Kind,
    pub parent: usize,
    pub children: Vec<usize>,
    fragment_host: usize,
    template_content: usize,
    shadow_root: usize,
}

#[derive(Debug)]
pub struct Document {
    pub nodes: Vec<Node>,
    pub truncated: bool,
}

impl Document {
    fn new() -> Document {
        let mut d = Document { nodes: Vec::with_capacity(64), truncated: false };
        // Handle 1 = DOCUMENT
        d.push_raw(Kind::Document);
        // Handle 2 = OVERFLOW_SINK (detached sentinel used only when capped)
        d.push_raw(Kind::Comment);
        d
    }

    fn push_raw(&mut self, kind: Kind) -> usize {
        self.nodes.push(Node { kind, parent: 0, children: Vec::new(), fragment_host: 0, template_content: 0, shadow_root: 0 });
        self.nodes.len()
    }

    fn create(&mut self, kind: Kind) -> usize {
        if self.nodes.len() >= MAX_DOM_NODES {
            self.truncated = true;
            return OVERFLOW_SINK;
        }
        self.push_raw(kind)
    }

    #[inline]
    fn valid(&self, handle: usize) -> bool {
        handle >= 1 && handle <= self.nodes.len()
    }

    #[inline]
    pub fn node(&self, handle: usize) -> &Node {
        &self.nodes[handle - 1]
    }

    #[inline]
    fn node_mut(&mut self, handle: usize) -> &mut Node {
        &mut self.nodes[handle - 1]
    }

    /// The element's local name, or "" for other nodes.
    #[inline]
    pub fn name(&self, handle: usize) -> &str {
        if !self.valid(handle) {
            return "";
        }
        match &self.node(handle).kind {
            Kind::Element { name, .. } => name,
            _ => "",
        }
    }

    #[inline]
    pub fn is_element(&self, handle: usize) -> bool {
        self.valid(handle) && matches!(self.node(handle).kind, Kind::Element { .. })
    }

    #[inline]
    pub fn attribute(&self, handle: usize, attribute: &str) -> Option<&str> {
        if !self.valid(handle) {
            return None;
        }
        match &self.node(handle).kind {
            Kind::Element { attributes, .. } => {
                attributes.iter().find(|(k, _)| k == attribute).map(|(_, v)| v.as_str())
            }
            _ => None,
        }
    }

    /// The first element with this local name, in tree order (iterative, stack-safe).
    pub fn find(&self, from: usize, name: &str) -> Option<usize> {
        if !self.valid(from) {
            return None;
        }
        let mut stack = vec![from];
        while let Some(cur) = stack.pop() {
            if self.name(cur) == name {
                return Some(cur);
            }
            let children = &self.node(cur).children;
            for &c in children.iter().rev() {
                stack.push(c);
            }
        }
        None
    }

    /// All the text under a node, in tree order (iterative, stack-safe).
    pub fn text(&self, handle: usize) -> String {
        if !self.valid(handle) {
            return String::new();
        }
        let mut out = String::new();
        let mut stack = vec![handle];
        while let Some(cur) = stack.pop() {
            match &self.node(cur).kind {
                Kind::Text(t) => out.push_str(t),
                _ => {
                    let children = &self.node(cur).children;
                    for &c in children.iter().rev() {
                        stack.push(c);
                    }
                }
            }
        }
        out
    }

    pub fn title(&self) -> String {
        self.find(DOCUMENT, "title").map(|t| self.text(t).split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default()
    }

    pub fn elements(&self) -> usize {
        self.nodes.iter().filter(|n| matches!(n.kind, Kind::Element { .. })).count()
    }

    /// 1-based position of `node` among its parent's element children, plus total element children.
    pub fn element_child_position(&self, node: usize) -> Option<(usize, usize)> {
        let parent = self.node(node).parent;
        if parent == 0 {
            return None;
        }
        let mut pos = None;
        let mut total = 0usize;
        for &c in &self.node(parent).children {
            if matches!(self.node(c).kind, Kind::Element { .. }) {
                total += 1;
                if c == node {
                    pos = Some(total);
                }
            }
        }
        pos.map(|p| (p, total))
    }

    /// The immediately preceding element sibling, if any.
    pub fn prev_element_sibling(&self, node: usize) -> Option<usize> {
        let parent = self.node(node).parent;
        if parent == 0 {
            return None;
        }
        let children = &self.node(parent).children;
        let idx = children.iter().position(|&c| c == node)?;
        children[..idx].iter().rev().copied().find(|&c| matches!(self.node(c).kind, Kind::Element { .. }))
    }

    /// True if `node` has no element children and no non-empty text children.
    pub fn is_empty_element(&self, node: usize) -> bool {
        !self.node(node).children.iter().any(|&c| match &self.node(c).kind {
            Kind::Element { .. } => true,
            Kind::Text(t) => !t.is_empty(),
            _ => false,
        })
    }

    /// Flatten any subtree deeper than `MAX_DOM_DEPTH` onto its ancestor at depth `MAX_DOM_DEPTH`
    /// so downstream style/layout/reader passes never encounter pathological nesting.
    fn clamp_depth(&mut self) {
        // Iterative DFS collecting (node, depth, anchor_at_max_depth).
        let mut stack: Vec<(usize, usize, usize)> = Vec::new();
        for &c in self.node(DOCUMENT).children.iter().rev() {
            stack.push((c, 1, 0));
        }
        let mut reparent: Vec<(usize, usize)> = Vec::new();
        let mut clear_children: Vec<usize> = Vec::new();

        while let Some((node, depth, anchor)) = stack.pop() {
            if depth < MAX_DOM_DEPTH {
                let next_anchor = if depth + 1 == MAX_DOM_DEPTH { 0 } else { 0 };
                for &c in self.node(node).children.iter().rev() {
                    stack.push((c, depth + 1, next_anchor));
                }
            } else if depth == MAX_DOM_DEPTH {
                if !self.node(node).children.is_empty() {
                    let children = self.node(node).children.clone();
                    clear_children.push(node);
                    for &c in children.iter().rev() {
                        stack.push((c, depth + 1, node));
                    }
                }
            } else {
                // Beyond MAX_DOM_DEPTH: lift leaf text/content nodes directly onto `anchor`,
                // and unwrap wrapper elements while keeping their descendants in document order.
                let children = self.node(node).children.clone();
                if children.is_empty() {
                    if matches!(self.node(node).kind, Kind::Text(_) | Kind::Element { .. }) {
                        reparent.push((anchor, node));
                    }
                } else {
                    clear_children.push(node);
                    for &c in children.iter().rev() {
                        stack.push((c, depth + 1, anchor));
                    }
                }
            }
        }

        if clear_children.is_empty() && reparent.is_empty() {
            return;
        }
        for n in clear_children {
            let old = std::mem::take(&mut self.node_mut(n).children);
            for c in old {
                self.node_mut(c).parent = 0;
            }
        }
        for (anchor, child) in reparent {
            self.node_mut(child).parent = anchor;
            self.node_mut(anchor).children.push(child);
        }
    }

    fn index_in_parent(&self, node: usize) -> Option<usize> {
        let parent = self.node(node).parent;
        if parent == 0 {
            return None;
        }
        self.node(parent).children.iter().position(|&c| c == node)
    }

    fn has_element_child(&self, node: usize) -> bool {
        self.node(node).children.iter().any(|&c| matches!(self.node(c).kind, Kind::Element { .. }))
    }

    fn is_host_including_inclusive_ancestor(&self, ancestor: usize, node: usize) -> bool {
        if ancestor == node {
            return true;
        }
        let a = self.node(ancestor);
        // Fast O(1) rejection for newly-created/leaf nodes (eliminates O(D^2) on deep trees!).
        if a.children.is_empty() && a.template_content == 0 && a.shadow_root == 0 {
            return false;
        }
        let mut current = node;
        let mut steps = 0usize;
        while current != 0 && steps <= self.nodes.len() {
            if current == ancestor {
                return true;
            }
            let n = self.node(current);
            current = if n.parent != 0 { n.parent } else { n.fragment_host };
            steps += 1;
        }
        false
    }

    fn child_at(&self, parent: usize, offset: usize) -> Option<usize> {
        if offset == APPEND || parent == OVERFLOW_SINK {
            None
        } else {
            self.node(parent).children.get(offset).copied()
        }
    }

    fn child_before(&self, parent: usize, offset: usize) -> Option<usize> {
        if parent == OVERFLOW_SINK {
            return None;
        }
        let children = &self.node(parent).children;
        match offset {
            APPEND => children.last().copied(),
            0 => None,
            _ => children.get(offset - 1).copied(),
        }
    }

    fn remove(&mut self, node: usize) {
        if node == OVERFLOW_SINK || !self.valid(node) {
            return;
        }
        let parent = self.node(node).parent;
        if parent == 0 {
            return;
        }
        if let Some(index) = self.index_in_parent(node) {
            self.node_mut(parent).children.remove(index);
        }
        self.node_mut(node).parent = 0;
    }

    fn insert_before(&mut self, parent: usize, node: usize, reference: Option<usize>) {
        if parent == OVERFLOW_SINK || node == OVERFLOW_SINK || !self.valid(parent) || !self.valid(node) {
            return;
        }
        self.remove(node);
        let index = match reference {
            Some(r) => self.index_in_parent(r).unwrap_or_else(|| self.node(parent).children.len()),
            None => self.node(parent).children.len(),
        };
        self.node_mut(parent).children.insert(index, node);
        self.node_mut(node).parent = parent;
    }

    fn insert_text(&mut self, parent: usize, offset: usize, data: &str) {
        if parent == OVERFLOW_SINK || !self.valid(parent) || self.node(parent).kind == Kind::Document {
            return;
        }
        if let Some(previous) = self.child_before(parent, offset)
            && let Kind::Text(text) = &mut self.node_mut(previous).kind
        {
            text.push_str(data);
            return;
        }
        let reference = self.child_at(parent, offset);
        let text = self.create(Kind::Text(data.to_string()));
        if text != OVERFLOW_SINK {
            self.insert_before(parent, text, reference);
        }
    }
}

thread_local! {
    static BUILDING: RefCell<Document> = RefCell::new(Document::new());
}

fn with<R>(f: impl FnOnce(&mut Document) -> R) -> R {
    BUILDING.with_borrow_mut(f)
}

fn view(v: &RustFfiHtmlUtf16View) -> String {
    if v.length == 0 {
        return String::new();
    }
    if !v.latin1.is_null() {
        let bytes = unsafe { std::slice::from_raw_parts(v.latin1, v.length) };
        if bytes.is_ascii() {
            String::from_utf8_lossy(bytes).into_owned()
        } else {
            bytes.iter().map(|&b| b as char).collect()
        }
    } else {
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(v.utf16, v.length) })
    }
}

/// Fast O(N) pre-parse guard against adversarial deeply-nested container bombs
/// (e.g. 10,000 nested `<div>`s, which otherwise trigger O(D²) scope scans inside
/// the HTML5 tree builder). Normal web pages (depth < MAX_DOM_DEPTH) pass through
/// untouched with zero allocation.
fn flatten_extreme_nesting(html: &str) -> std::borrow::Cow<'_, str> {
    // Quick bailout: need at least MAX_DOM_DEPTH open tags to ever exceed depth.
    if html.len() < MAX_DOM_DEPTH * 3 {
        return std::borrow::Cow::Borrowed(html);
    }
    let bytes = html.as_bytes();
    let mut depth = 0usize;
    let mut exceeded = false;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let next = bytes.get(i + 1).copied().unwrap_or(0);
            if next == b'/' {
                depth = depth.saturating_sub(1);
            } else if next.is_ascii_alphabetic() {
                depth += 1;
                if depth > MAX_DOM_DEPTH {
                    exceeded = true;
                    break;
                }
            }
        }
        i += 1;
    }
    if !exceeded {
        return std::borrow::Cow::Borrowed(html);
    }
    // Strip redundant open/close wrapper tags beyond MAX_DOM_DEPTH while keeping
    // all text content and void/leaf elements intact.
    let mut out = String::with_capacity(html.len().min(MAX_HTML_BYTES));
    let mut cur_depth = 0usize;
    let mut skipped_depth = 0usize;
    let mut p = 0usize;
    while p < bytes.len() {
        if bytes[p] == b'<' {
            let mut end = p + 1;
            let mut quote = 0u8;
            while end < bytes.len() {
                let b = bytes[end];
                if quote != 0 {
                    if b == quote {
                        quote = 0;
                    }
                } else if b == b'"' || b == b'\'' {
                    quote = b;
                } else if b == b'>' {
                    end += 1;
                    break;
                }
                end += 1;
            }
            let tag = &html[p..end];
            let next = bytes.get(p + 1).copied().unwrap_or(0);
            if next == b'/' {
                if skipped_depth > 0 {
                    skipped_depth -= 1;
                } else {
                    cur_depth = cur_depth.saturating_sub(1);
                    out.push_str(tag);
                }
            } else if next.is_ascii_alphabetic() {
                let self_closing = end >= 2 && bytes[end - 2] == b'/';
                let name_end = (p + 1..end).find(|&k| !bytes[k].is_ascii_alphanumeric()).unwrap_or(end);
                let name = &html[p + 1..name_end];
                let is_void = self_closing
                    || matches!(
                        name.to_ascii_lowercase().as_str(),
                        "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "param" | "source" | "track" | "wbr"
                    );
                if is_void {
                    out.push_str(tag);
                } else if cur_depth >= MAX_DOM_DEPTH {
                    skipped_depth += 1;
                } else {
                    cur_depth += 1;
                    out.push_str(tag);
                }
            } else {
                out.push_str(tag);
            }
            p = end;
        } else {
            let start = p;
            while p < bytes.len() && bytes[p] != b'<' {
                p += 1;
            }
            out.push_str(&html[start..p]);
        }
    }
    std::borrow::Cow::Owned(out)
}

/// Parse a whole document with Ladybird's tokenizer and tree builder.
/// Scripts are not run: the tree builder stops at each one, and the
/// browser simply carries on, as a browser with scripting off would.
pub fn parse(html: &str) -> Document {
    crate::register_names();
    let html = if html.len() > MAX_HTML_BYTES {
        // Truncate safely on a UTF-8 char boundary.
        let mut end = MAX_HTML_BYTES;
        while end > 0 && !html.is_char_boundary(end) {
            end -= 1;
        }
        &html[..end]
    } else {
        html
    };
    let safe_html = flatten_extreme_nesting(html);
    with(|d| *d = Document::new());
    let units: Vec<u16> = safe_html.encode_utf16().collect();
    let tokenizer = rust_html_tokenizer_create_from_utf16(ak::Span::new(&units));
    rust_html_tokenizer_insert_eof(unsafe { tokenizer.as_mut() });
    let parser = rust_html_parser_create();
    let mut host = 0u8;
    let host = (&raw mut host).cast::<c_void>();
    loop {
        let result = unsafe { rust_html_parser_run_document(parser, tokenizer, host, false, true, false) };
        match result {
            RustFfiHtmlParserRunResult::ExecuteScript | RustFfiHtmlParserRunResult::ExecuteSvgScript => {
                rust_html_parser_take_pending_script(unsafe { parser.as_mut() });
                rust_html_parser_take_pending_svg_script(unsafe { parser.as_mut() });
            }
            RustFfiHtmlParserRunResult::Ok | RustFfiHtmlParserRunResult::Unsupported => break,
        }
    }
    unsafe {
        rust_html_parser_pop_all_open_elements(parser);
        rust_html_parser_destroy(parser);
        rust_html_tokenizer_destroy(tokenizer);
    }
    let mut doc = with(|d| std::mem::replace(d, Document::new()));
    doc.clamp_depth();
    doc
}

// The host interface of Ladybird's tree builder (Libraries/LibWeb/HTML/Parser/Rust/src/parser.rs).

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_document_node(_parser: *mut c_void) -> usize {
    DOCUMENT
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_document_html_element(_parser: *mut c_void) -> usize {
    with(|d| {
        let first = d.node(DOCUMENT).children.iter().copied().find(|&c| matches!(d.node(c).kind, Kind::Element { .. }));
        match first {
            Some(e) if matches!(&d.node(e).kind, Kind::Element { html: true, name, .. } if name == "html") => e,
            _ => 0,
        }
    })
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_set_document_quirks_mode(_parser: *mut c_void, _mode: RustFfiHtmlQuirksMode) {}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_document_is_iframe_srcdoc_document(_parser: *mut c_void) -> bool {
    false
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_log_parse_error(_parser: *mut c_void, _message: *const u8, _length: usize) {}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_stop_parsing(_parser: *mut c_void) {}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_parse_errors_enabled() -> bool {
    false
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_visit_node(_visitor: *mut c_void, _node: usize) {}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_create_document_type(
    _parser: *mut c_void,
    _name: RustFfiHtmlUtf16View,
    _public_id: RustFfiHtmlUtf16View,
    _system_id: RustFfiHtmlUtf16View,
) -> usize {
    with(|d| d.create(Kind::DocumentType))
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_create_comment(_parser: *mut c_void, _data: RustFfiHtmlUtf16View) -> usize {
    with(|d| d.create(Kind::Comment))
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_insert_text(parent: usize, offset: usize, text: RustFfiHtmlUtf16View, _is_ascii: bool) {
    let text = view(&text);
    with(|d| d.insert_text(parent, offset, &text));
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_add_missing_attribute(
    _parser: *mut c_void,
    element: usize,
    local_name: usize,
    value: RustFfiHtmlUtf16View,
) {
    if element == OVERFLOW_SINK {
        return;
    }
    let (name, value) = (string_of(local_name), view(&value));
    with(|d| {
        if let Kind::Element { attributes, .. } = &mut d.node_mut(element).kind
            && attributes.len() < MAX_ATTRIBUTES_PER_ELEMENT
            && !attributes.iter().any(|(k, _)| *k == name)
        {
            attributes.push((name, value));
        }
    });
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_remove_node(node: usize) {
    with(|d| d.remove(node));
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_handle_element_popped(_element: usize) {}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_set_script_source_line(_parser: *mut c_void, _element: usize, _line: usize) {}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_mark_script_already_started(_parser: *mut c_void, _element: usize) {}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_process_meta_element(_parser: *mut c_void, _element: usize) {}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_parent_node(node: usize) -> usize {
    with(|d| if node == OVERFLOW_SINK || !d.valid(node) { 0 } else { d.node(node).parent })
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_element_cannot_be_inserted(target_parent: usize, element: usize) -> bool {
    with(|d| {
        target_parent == OVERFLOW_SINK
            || element == OVERFLOW_SINK
            || !d.valid(target_parent)
            || !d.valid(element)
            || d.node(element).parent != 0
            || d.is_host_including_inclusive_ancestor(element, target_parent)
            || (d.node(target_parent).kind == Kind::Document && d.has_element_child(target_parent))
    })
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_node_index(node: usize) -> usize {
    with(|d| d.index_in_parent(node).unwrap_or(0))
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
extern "C" fn ladybird_html_parser_create_element(
    _parser: *mut c_void,
    _intended_parent: usize,
    namespace: RustFfiHtmlNamespace,
    _namespace_uri: *const u16,
    _namespace_uri_length: usize,
    local_name: usize,
    attributes: *const RustFfiHtmlParserAttribute,
    attribute_count: usize,
    _had_duplicate_attribute: bool,
    _form_element: usize,
    _has_template_element_on_stack: bool,
) -> usize {
    let capped = with(|d| d.nodes.len() >= MAX_DOM_NODES);
    if capped {
        with(|d| d.truncated = true);
        return OVERFLOW_SINK;
    }
    let name = string_of(local_name);
    let count = attribute_count.min(MAX_ATTRIBUTES_PER_ELEMENT);
    let list = if count == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(attributes, count) } };
    let attributes = list.iter().map(|a| (string_of(a.local_name), view(&a.value))).collect();
    let html = namespace == RustFfiHtmlNamespace::Html;
    with(|d| d.create(Kind::Element { html, name, attributes }))
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_append_child(parent: usize, child: usize) {
    with(|d| d.insert_before(parent, child, None));
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_insert_node(parent: usize, offset: usize, child: usize, _reactions: bool) {
    with(|d| {
        let reference = d.child_at(parent, offset);
        d.insert_before(parent, child, reference);
    });
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_reinsert_last_node(parent: usize, offset: usize, last_node: usize) {
    with(|d| {
        if parent == OVERFLOW_SINK || last_node == OVERFLOW_SINK {
            return;
        }
        let reference = d.child_at(parent, offset);
        d.remove(last_node);
        let fits = !d.is_host_including_inclusive_ancestor(last_node, parent)
            && (d.node(parent).kind != Kind::Document || !d.has_element_child(parent))
            && reference.is_none_or(|r| d.node(r).parent == parent);
        if fits {
            d.insert_before(parent, last_node, reference);
        }
    });
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_move_all_children(from: usize, to: usize) {
    with(|d| {
        if from == OVERFLOW_SINK || to == OVERFLOW_SINK {
            return;
        }
        for child in d.node(from).children.clone() {
            d.insert_before(to, child, None);
        }
    });
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_template_content(element: usize) -> usize {
    with(|d| {
        if element == OVERFLOW_SINK || !d.valid(element) {
            return OVERFLOW_SINK;
        }
        if d.node(element).template_content == 0 {
            let content = d.create(Kind::Fragment);
            if content == OVERFLOW_SINK {
                return OVERFLOW_SINK;
            }
            d.node_mut(content).fragment_host = element;
            d.node_mut(element).template_content = content;
        }
        d.node(element).template_content
    })
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_attach_declarative_shadow_root(
    host: usize,
    _mode: RustFfiHtmlShadowRootMode,
    _slot_assignment: RustFfiHtmlSlotAssignmentMode,
    _clonable: bool,
    _serializable: bool,
    _delegates_focus: bool,
    _keep_custom_element_registry_null: bool,
) -> usize {
    with(|d| {
        if host == OVERFLOW_SINK || !d.valid(host) || d.node(host).shadow_root != 0 {
            return 0;
        }
        let root = d.create(Kind::ShadowRoot);
        if root == OVERFLOW_SINK {
            return 0;
        }
        d.node_mut(root).fragment_host = host;
        d.node_mut(host).shadow_root = root;
        root
    })
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_set_template_content(element: usize, content: usize) {
    with(|d| {
        if element != OVERFLOW_SINK && d.valid(element) {
            d.node_mut(element).template_content = content;
        }
    });
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_is_shadow_host(node: usize) -> bool {
    with(|d| node != OVERFLOW_SINK && d.valid(node) && d.node(node).shadow_root != 0)
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_sanitizer_action(_parser: *mut c_void, _element: usize) -> u8 {
    0
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_child_at_index(parent: usize, index: usize) -> usize {
    with(|d| if parent == OVERFLOW_SINK || !d.valid(parent) { 0 } else { d.node(parent).children.get(index).copied().unwrap_or(0) })
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_declarative_shadow_root_attributes(_element: usize) -> u32 {
    0
}

#[unsafe(no_mangle)]
extern "C" fn ladybird_html_parser_set_script_text_from_parser(_element: usize) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn max_depth(d: &Document) -> usize {
        let mut best = 0usize;
        let mut stack = vec![(DOCUMENT, 0usize)];
        while let Some((n, depth)) = stack.pop() {
            best = best.max(depth);
            for &c in &d.node(n).children {
                stack.push((c, depth + 1));
            }
        }
        best
    }

    #[test]
    fn deep_div_bomb_is_depth_capped_and_fast() {
        let html = format!("{}deep-text{}", "<div>".repeat(10_000), "</div>".repeat(10_000));
        let start = std::time::Instant::now();
        let d = parse(&html);
        let elapsed = start.elapsed();
        assert!(max_depth(&d) <= MAX_DOM_DEPTH + 1, "depth was {}", max_depth(&d));
        assert!(d.text(DOCUMENT).contains("deep-text"));
        assert!(elapsed.as_secs() < 5, "deep div bomb took {:?}", elapsed);
    }

    #[test]
    fn node_count_is_capped_cleanly() {
        let html = "<span>x</span>".repeat(60_000);
        let d = parse(&html);
        assert!(d.nodes.len() <= MAX_DOM_NODES);
        assert!(d.truncated);
    }
}
