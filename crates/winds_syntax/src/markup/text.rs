//! Text with `{expr}` parts, and the braces around an expression.

use crate::ast::*;
use crate::js;

use super::Parser;

impl Parser<'_> {
    pub(super) fn text(&mut self) -> Text {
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
    pub(super) fn braces(&mut self) -> Span {
        let open = self.pos;
        // `{/if}` closes a Svelte block; read as JavaScript it would start a regular expression.
        let word = self.b[open + 1..].iter().skip(1).take_while(|&&c| js::is_ident_char(c)).count();
        if self.b.get(open + 1) == Some(&b'/') && word > 0 && self.b.get(open + 2 + word) == Some(&b'}') {
            self.pos = open + 3 + word;
            return Span::new(open + 1, open + 2 + word);
        }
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
}
