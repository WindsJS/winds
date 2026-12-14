//! Markup parser: HTML elements, `{expr}` text, attributes and `@` blocks.
//! It recovers from errors so tools can keep working on broken files.

use crate::ast::*;
use crate::js::{self, is_ident_char};

const VOID: [&str; 14] =
    ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"];

const BLOCK_WORDS: [&str; 12] =
    ["if", "for", "switch", "await", "snippet", "render", "else", "empty", "then", "catch", "case", "default"];

enum Ctx {
    Tag(String),
    Brace,
}

struct Parser<'a> {
    src: &'a str,
    b: &'a [u8],
    pos: usize,
    stack: Vec<Ctx>,
    diags: &'a mut Vec<Diagnostic>,
    style: Option<Style>,
}

pub fn parse(src: &str, start: usize, diags: &mut Vec<Diagnostic>) -> (Vec<Node>, Option<Style>) {
    let mut p = Parser { src, b: src.as_bytes(), pos: start, stack: Vec::new(), diags, style: None };
    let nodes = p.nodes();
    (nodes, p.style)
}

impl Parser<'_> {
    fn err(&mut self, code: &'static str, span: Span, message: impl Into<String>, help: Option<&str>) {
        self.diags.push(Diagnostic { code, message: message.into(), span, help: help.map(Into::into) });
    }

    fn at(&self, c: u8) -> bool {
        self.b.get(self.pos) == Some(&c)
    }

    fn starts(&self, s: &str) -> bool {
        self.b[self.pos.min(self.b.len())..].starts_with(s.as_bytes())
    }

    fn eof(&self) -> bool {
        self.pos >= self.b.len()
    }

    fn ws(&mut self) {
        while self.b.get(self.pos).is_some_and(|c| c.is_ascii_whitespace()) {
            self.pos += 1;
        }
    }

    /// The `@word` at the cursor, if it is a block keyword.
    fn block_word(&self) -> Option<&'static str> {
        if !self.at(b'@') {
            return None;
        }
        let rest = &self.b[self.pos + 1..];
        BLOCK_WORDS
            .into_iter()
            .find(|w| rest.starts_with(w.as_bytes()) && !rest.get(w.len()).is_some_and(|&c| is_ident_char(c)))
    }

    fn name(&mut self) -> Span {
        let s = self.pos;
        while self.b.get(self.pos).is_some_and(|&c| is_ident_char(c) || matches!(c, b'-' | b'.' | b':')) {
            self.pos += 1;
        }
        Span::new(s, self.pos)
    }

    fn nodes(&mut self) -> Vec<Node> {
        let mut out = Vec::new();
        while !self.eof() {
            if self.starts("</") {
                let save = self.pos;
                self.pos += 2;
                let name = self.name().of(self.src).to_string();
                let open = self
                    .stack
                    .iter()
                    .rev()
                    .take_while(|c| matches!(c, Ctx::Tag(_)))
                    .any(|c| matches!(c, Ctx::Tag(n) if *n == name));
                if open {
                    self.pos = save;
                    return out;
                }
                while !self.eof() && !self.at(b'>') {
                    self.pos += 1;
                }
                self.pos = (self.pos + 1).min(self.b.len());
                self.err(
                    "W0203",
                    Span::new(save, self.pos),
                    format!("Unexpected closing tag </{name}>"),
                    Some("Remove it, or add the matching opening tag."),
                );
                continue;
            }
            if self.starts("<!--") {
                let s = self.pos;
                let end = self.src[s..].find("-->").map_or(self.b.len(), |i| s + i + 3);
                self.pos = end;
                out.push(Node::Comment(Span::new(s, end)));
                continue;
            }
            if self.at(b'<') && self.b.get(self.pos + 1).is_some_and(|c| c.is_ascii_alphabetic()) {
                if let Some(n) = self.element() {
                    out.push(n);
                }
                continue;
            }
            if self.at(b'}') {
                if self.stack.iter().any(|c| matches!(c, Ctx::Brace)) {
                    return out; // closes a block (or an element inside it is unclosed)
                }
                self.err(
                    "W0204",
                    Span::new(self.pos, self.pos + 1),
                    "Unexpected `}`",
                    Some("Write {'}'} for a literal brace."),
                );
                self.pos += 1;
                continue;
            }
            if let Some(word) = self.block_word() {
                if let Some(n) = self.block(word) {
                    out.push(n);
                }
                continue;
            }
            out.push(Node::Text(self.text()));
        }
        out
    }

    fn text(&mut self) -> Text {
        let start = self.pos;
        let mut parts = Vec::new();
        let mut seg = self.pos;
        while !self.eof() {
            let c = self.b[self.pos];
            if c == b'{' {
                if seg < self.pos {
                    parts.push(Part::Text(Span::new(seg, self.pos)));
                }
                parts.push(Part::Expr(self.braces()));
                seg = self.pos;
                continue;
            }
            let next = self.b.get(self.pos + 1).copied().unwrap_or(0);
            let stop = match c {
                b'}' => true,
                b'<' => next == b'/' || next.is_ascii_alphabetic() || self.starts("<!--"),
                b'@' => self.block_word().is_some(),
                _ => false,
            };
            if stop {
                break;
            }
            self.pos += 1;
        }
        if seg < self.pos {
            parts.push(Part::Text(Span::new(seg, self.pos)));
        }
        Text { span: Span::new(start, self.pos), parts }
    }

    /// At `{`: consumes through the matching `}` and returns the trimmed inner span.
    fn braces(&mut self) -> Span {
        let open = self.pos;
        match js::matching(self.b, open) {
            Some(close) => {
                self.pos = close + 1;
                let (s, e) = js::trim(self.b, open + 1, close);
                Span::new(s, e)
            }
            None => {
                self.pos = self.b.len();
                self.err("W0205", Span::new(open, open + 1), "Unclosed `{`", Some("Close the expression with `}`."));
                Span::new(open + 1, self.b.len())
            }
        }
    }

    fn element(&mut self) -> Option<Node> {
        let start = self.pos;
        self.pos += 1;
        let name_span = self.name();
        let name = name_span.of(self.src).to_string();
        let attrs = self.attrs();
        let self_closing = if self.starts("/>") {
            self.pos += 2;
            true
        } else if self.at(b'>') {
            self.pos += 1;
            false
        } else {
            self.err("W0215", name_span, format!("<{name}> is missing its closing `>`"), None);
            true
        };

        if (name == "style" || name == "script") && !self_closing {
            let content_start = self.pos;
            let close = format!("</{name}");
            let content_end = self.src[content_start..].find(&close).map_or(self.b.len(), |i| content_start + i);
            self.pos = content_end;
            if self.starts(&close) {
                while !self.eof() && !self.at(b'>') {
                    self.pos += 1;
                }
                self.pos = (self.pos + 1).min(self.b.len());
            } else {
                self.err("W0201", name_span, format!("<{name}> is not closed"), None);
            }
            let span = Span::new(start, self.pos);
            let content = Span::new(content_start, content_end);
            if self.stack.is_empty() && name == "style" {
                if self.style.is_some() {
                    self.err(
                        "W0216",
                        span,
                        "Only one <style> block is allowed per file",
                        Some("Merge the style blocks."),
                    );
                }
                self.style = Some(Style { span, content });
                return None;
            }
            if self.stack.is_empty()
                && name == "script"
                && attrs.iter().all(|a| !matches!(&a.kind, AttrKind::Named { name, .. } if name == "type"))
            {
                self.err(
                    "W0217",
                    span,
                    "Winds has no <script> tag",
                    Some("Write the logic at the top of the file, without a wrapper tag."),
                );
            }
            let text = Node::Text(Text { span: content, parts: vec![Part::Text(content)] });
            return Some(Node::Element(Element { span, name, name_span, attrs, children: vec![text], self_closing }));
        }

        let mut children = Vec::new();
        if !self_closing && !VOID.contains(&name.to_ascii_lowercase().as_str()) {
            self.stack.push(Ctx::Tag(name.clone()));
            children = self.nodes();
            self.stack.pop();
            let save = self.pos;
            if self.starts("</") {
                self.pos += 2;
                if self.name().of(self.src) == name {
                    while !self.eof() && !self.at(b'>') {
                        self.pos += 1;
                    }
                    self.pos = (self.pos + 1).min(self.b.len());
                } else {
                    self.pos = save;
                    self.err("W0201", name_span, format!("<{name}> is not closed"), Some("Add the closing tag."));
                }
            } else {
                self.err("W0201", name_span, format!("<{name}> is not closed"), Some("Add the closing tag."));
            }
        }
        Some(Node::Element(Element {
            span: Span::new(start, self.pos),
            name,
            name_span,
            attrs,
            children,
            self_closing,
        }))
    }

    fn attrs(&mut self) -> Vec<Attr> {
        let mut out = Vec::new();
        loop {
            self.ws();
            if self.eof() || self.at(b'>') || self.starts("/>") {
                return out;
            }
            let s = self.pos;
            if self.at(b'{') {
                let inner = self.braces();
                let kind = if inner.of(self.src).starts_with("...") {
                    let (a, b) = js::trim(self.b, inner.start as usize + 3, inner.end as usize);
                    AttrKind::Spread(Span::new(a, b))
                } else {
                    AttrKind::Shorthand(inner)
                };
                out.push(Attr { span: Span::new(s, self.pos), kind });
                continue;
            }
            while !self.eof()
                && !matches!(self.b[self.pos], b'=' | b'>' | b'"' | b'\'' | b'{' | b'}')
                && !self.b[self.pos].is_ascii_whitespace()
                && !self.starts("/>")
            {
                self.pos += 1;
            }
            if self.pos == s {
                self.err("W0218", Span::new(s, s + 1), "Unexpected character in tag", None);
                self.pos += 1;
                continue;
            }
            let name_span = Span::new(s, self.pos);
            let save = self.pos;
            self.ws();
            let value = if self.at(b'=') {
                self.pos += 1;
                self.ws();
                match self.b.get(self.pos) {
                    Some(&q @ (b'"' | b'\'')) => self.quoted(q),
                    Some(b'{') => AttrValue::Expr(self.braces()),
                    _ => {
                        let vs = self.pos;
                        while !self.eof()
                            && !self.b[self.pos].is_ascii_whitespace()
                            && !self.at(b'>')
                            && !self.starts("/>")
                        {
                            self.pos += 1;
                        }
                        AttrValue::Text(Span::new(vs, self.pos))
                    }
                }
            } else {
                self.pos = save;
                AttrValue::None
            };
            out.push(Attr {
                span: Span::new(s, self.pos),
                kind: AttrKind::Named { name: name_span.of(self.src).to_string(), name_span, value },
            });
        }
    }

    /// A quoted attribute value, possibly with `{expr}` parts.
    fn quoted(&mut self, q: u8) -> AttrValue {
        self.pos += 1;
        let start = self.pos;
        let mut parts = Vec::new();
        let mut seg = self.pos;
        while !self.eof() && !self.at(q) {
            if self.at(b'{') {
                if seg < self.pos {
                    parts.push(Part::Text(Span::new(seg, self.pos)));
                }
                parts.push(Part::Expr(self.braces()));
                seg = self.pos;
            } else {
                self.pos += 1;
            }
        }
        let end = self.pos;
        if self.eof() {
            self.err("W0219", Span::new(start - 1, start), "Unclosed attribute quote", None);
        } else {
            self.pos += 1;
        }
        if parts.is_empty() {
            return AttrValue::Text(Span::new(start, end));
        }
        if seg < end {
            parts.push(Part::Text(Span::new(seg, end)));
        }
        AttrValue::Parts(parts)
    }

    // ---- blocks ----

    /// Expects `( … )`; returns the trimmed inner span.
    fn paren(&mut self, what: &str) -> Option<Span> {
        self.ws();
        if !self.at(b'(') {
            let p = self.pos;
            self.err("W0207", Span::new(p, p), format!("Expected `(` after @{what}"), None);
            return None;
        }
        let open = self.pos;
        match js::matching(self.b, open) {
            Some(close) => {
                self.pos = close + 1;
                let (s, e) = js::trim(self.b, open + 1, close);
                Some(Span::new(s, e))
            }
            None => {
                self.err("W0207", Span::new(open, open + 1), "Unclosed `(`", None);
                self.pos = self.b.len();
                None
            }
        }
    }

    /// Expects `{ markup }`.
    fn body(&mut self, what: &str) -> Vec<Node> {
        self.ws();
        if !self.at(b'{') {
            let p = self.pos;
            self.err("W0208", Span::new(p, p), format!("Expected `{{` to start the @{what} body"), None);
            return Vec::new();
        }
        let open = self.pos;
        self.pos += 1;
        self.stack.push(Ctx::Brace);
        let nodes = self.nodes();
        self.stack.pop();
        if self.at(b'}') {
            self.pos += 1;
        } else {
            self.err("W0209", Span::new(open, open + 1), format!("The @{what} block is not closed with `}}`"), None);
        }
        nodes
    }

    /// Consumes `@word` after optional whitespace, if it is there.
    fn continues(&mut self, word: &str) -> bool {
        let save = self.pos;
        self.ws();
        if self.block_word() == Some(word) {
            self.pos += 1 + word.len();
            return true;
        }
        self.pos = save;
        false
    }

    fn block(&mut self, word: &'static str) -> Option<Node> {
        let start = self.pos;
        self.pos += 1 + word.len();
        let span = |p: &Self| Span::new(start, p.pos);
        Some(match word {
            "if" => {
                let test = self.paren("if").unwrap_or_default();
                let mut branches = vec![Branch { test: Some(test), body: self.body("if") }];
                while self.continues("else") {
                    let save = self.pos;
                    self.ws();
                    if self.starts("if") && !self.b.get(self.pos + 2).is_some_and(|&c| is_ident_char(c)) {
                        self.pos += 2;
                        let test = self.paren("else if").unwrap_or_default();
                        branches.push(Branch { test: Some(test), body: self.body("else if") });
                    } else {
                        self.pos = save;
                        branches.push(Branch { test: None, body: self.body("else") });
                        break;
                    }
                }
                Node::If(IfBlock { span: span(self), branches })
            }
            "for" => {
                let header = self.paren("for").unwrap_or_default();
                let (item, list, key, index) = self.for_header(header);
                let body = self.body("for");
                let empty = if self.continues("empty") { Some(self.body("empty")) } else { None };
                Node::For(ForBlock { span: span(self), item, list, key, index, body, empty })
            }
            "switch" => {
                let subject = self.paren("switch").unwrap_or_default();
                let cases = self.switch_body();
                Node::Switch(SwitchBlock { span: span(self), subject, cases })
            }
            "await" => {
                let promise = self.paren("await").unwrap_or_default();
                let pending = self.body("await");
                let mut then = None;
                let mut catch = None;
                if self.continues("then") {
                    let binding = self.opt_paren("then");
                    then = Some((binding, self.body("then")));
                }
                if self.continues("catch") {
                    let binding = self.opt_paren("catch");
                    catch = Some((binding, self.body("catch")));
                }
                Node::Await(AwaitBlock { span: span(self), promise, pending, then, catch })
            }
            "snippet" => {
                self.ws();
                let name = self.name();
                if name.is_empty() {
                    self.err("W0220", Span::new(start, self.pos), "Write `@snippet name(params) { … }`", None);
                }
                let params = self.paren("snippet").unwrap_or_default();
                let body = self.body("snippet");
                Node::Snippet(SnippetBlock { span: span(self), name, params, body })
            }
            "render" => {
                self.ws();
                let s = self.pos;
                while self.b.get(self.pos).is_some_and(|&c| is_ident_char(c) || c == b'.') || self.starts("?.") {
                    self.pos += 1;
                }
                if self.at(b'(') {
                    let close = js::matching(self.b, self.pos).unwrap_or(self.b.len() - 1);
                    self.pos = close + 1;
                } else {
                    self.err("W0214", Span::new(start, self.pos), "Write `@render name(args)`", None);
                }
                Node::Render(RenderTag { span: span(self), expr: Span::new(s, self.pos) })
            }
            other => {
                let help = match other {
                    "else" => "`@else` must follow the `}` of an `@if` block.",
                    "empty" => "`@empty` must follow the `}` of a `@for` block.",
                    "then" | "catch" => "`@then` and `@catch` must follow an `@await` block.",
                    _ => "`@case` and `@default` must be inside `@switch { … }`.",
                };
                self.err("W0206", Span::new(start, self.pos), format!("Unexpected @{other}"), Some(help));
                self.opt_paren(other);
                self.ws();
                if self.at(b'{') {
                    self.body(other);
                }
                return None;
            }
        })
    }

    fn opt_paren(&mut self, what: &str) -> Option<Span> {
        let save = self.pos;
        self.ws();
        if self.at(b'(') {
            return self.paren(what);
        }
        self.pos = save;
        None
    }

    fn for_header(&mut self, h: Span) -> (Span, Span, Option<Span>, Option<Span>) {
        let (b, empty) = (self.b, Span::default());
        let segs = js::split_top(b, h.start as usize, h.end as usize, b';');
        let (s0, e0) = segs[0];
        let (item, list) = match js::find_word(b, s0, e0, b"of") {
            Some(of) => {
                let (a, c) = js::trim(b, s0, of);
                let (d, e) = js::trim(b, of + 2, e0);
                (Span::new(a, c), Span::new(d, e))
            }
            None => {
                let help = if js::find_word(b, s0, e0, b"in").is_some() {
                    "Use `of`, not `in`: `@for (item of list)`."
                } else {
                    "Write `@for (item of list; key item.id)`."
                };
                self.err("W0210", h, "Expected `item of list` in @for", Some(help));
                (empty, empty)
            }
        };
        let (mut key, mut index) = (None, None);
        for &(s, e) in &segs[1..] {
            let (s, e) = js::trim(b, s, e);
            let text = &self.src[s..e];
            let word_end = text.find(|c: char| c.is_ascii_whitespace()).unwrap_or(text.len());
            let (word, rest) = (&text[..word_end], Span::new(s + word_end, e));
            let (rs, re) = js::trim(b, rest.start as usize, e);
            let rest = Span::new(rs, re);
            match word {
                "" => {}
                "key" => key = Some(rest),
                "index" => index = Some(rest),
                "track" => {
                    self.err(
                        "W0211",
                        Span::new(s, s + 5),
                        "Use `key` instead of `track`",
                        Some("Write `key item.id`."),
                    );
                    key = Some(rest);
                }
                _ => self.err(
                    "W0212",
                    Span::new(s, e),
                    format!("Unknown @for option `{word}`"),
                    Some("Options are `key expr` and `index name`."),
                ),
            }
        }
        (item, list, key, index)
    }

    fn switch_body(&mut self) -> Vec<Case> {
        let mut cases = Vec::new();
        self.ws();
        if !self.at(b'{') {
            let p = self.pos;
            self.err("W0208", Span::new(p, p), "Expected `{` to start the @switch body", None);
            return cases;
        }
        let open = self.pos;
        self.pos += 1;
        loop {
            self.ws();
            if self.starts("<!--") {
                self.pos = self.src[self.pos..].find("-->").map_or(self.b.len(), |i| self.pos + i + 3);
                continue;
            }
            if self.at(b'}') {
                self.pos += 1;
                return cases;
            }
            if self.eof() {
                self.err("W0209", Span::new(open, open + 1), "The @switch block is not closed with `}`", None);
                return cases;
            }
            let s = self.pos;
            match self.block_word() {
                Some("case") => {
                    self.pos += 5;
                    let tests = match self.paren("case") {
                        Some(t) => js::split_top(self.b, t.start as usize, t.end as usize, b',')
                            .into_iter()
                            .map(|(a, b)| {
                                let (a, b) = js::trim(self.b, a, b);
                                Span::new(a, b)
                            })
                            .filter(|s| !s.is_empty())
                            .collect(),
                        None => Vec::new(),
                    };
                    let body = self.body("case");
                    cases.push(Case { span: Span::new(s, self.pos), tests, body });
                }
                Some("default") => {
                    self.pos += 8;
                    let body = self.body("default");
                    cases.push(Case { span: Span::new(s, self.pos), tests: Vec::new(), body });
                }
                _ => {
                    self.err("W0213", Span::new(s, s + 1), "Only @case and @default can appear inside @switch", None);
                    self.pos += 1;
                }
            }
        }
    }
}
