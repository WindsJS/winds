//! Markup parser: HTML elements, `{expr}` text, attributes and `@` blocks.
//! It recovers from errors so tools can keep working on broken files.
//!
//! `nodes` below reads a list of nodes; `element`, `text` and `blocks` each read one kind.

mod blocks;
mod element;
mod text;

use crate::ast::*;
use crate::js::is_ident_char;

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
        self.diags.push(Diagnostic {
            code,
            message: message.into(),
            span,
            help: help.map(Into::into),
            fix: Vec::new(),
        });
    }

    /// Gives the last error a fix.
    fn fix(&mut self, edits: Vec<Edit>) {
        if let Some(d) = self.diags.last_mut() {
            d.fix = edits;
        }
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
                if name.is_empty() {
                    self.fix(vec![Edit::new(Span::new(save, self.pos), "")]);
                }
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
}
