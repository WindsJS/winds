//! `@` blocks: `@if`, `@for`, `@switch`, `@await`, `@snippet` and `@render`.

use crate::ast::*;
use crate::js::{self, is_ident_char};

use super::{Ctx, Parser};

impl Parser<'_> {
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

    pub(super) fn block(&mut self, word: &'static str) -> Option<Node> {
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
                let within = js::find_word(b, s0, e0, b"in");
                let help = if within.is_some() {
                    "Use `of`, not `in`: `@for (item of list)`."
                } else {
                    "Write `@for (item of list; key item.id)`."
                };
                self.err("W0210", h, "Expected `item of list` in @for", Some(help));
                if let Some(i) = within {
                    self.fix(vec![Edit::new(Span::new(i, i + 2), "of")]);
                }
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
                    self.fix(vec![Edit::new(Span::new(s, s + 5), "key")]);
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
