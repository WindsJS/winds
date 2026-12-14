//! Elements and their attributes. `<style>` and `<script>` hold raw text.

use crate::ast::*;
use crate::js;

use super::{Ctx, Parser};

const VOID: [&str; 14] =
    ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"];

impl Parser<'_> {
    pub(super) fn element(&mut self) -> Option<Node> {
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
                let logic = format!("{}\n", content.of(self.src).trim());
                self.fix(vec![Edit::new(Span::new(0, 0), logic), Edit::new(span, "")]);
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
}
