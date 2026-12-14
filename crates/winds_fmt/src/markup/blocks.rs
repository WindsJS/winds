//! `@` blocks: `@if`, `@for`, `@switch`, `@await`, `@snippet` and `@render`.

use winds_syntax::{AwaitBlock, Case, ForBlock, IfBlock, Node, SnippetBlock, Span, SwitchBlock};

use super::{Kind, Printer, lines};
use crate::doc::{Doc, indent, text};
use crate::embed::{ends_in_line_comment, verbatim};

impl Printer<'_> {
    /// `{ nodes }`.
    fn body(&mut self, nodes: &[Node]) -> Doc {
        Doc::Concat(vec![text("{"), self.children(nodes, Kind::Body), text("}")])
    }

    pub(super) fn if_block(&mut self, b: &IfBlock) -> Doc {
        let mut out = Vec::new();
        for (k, branch) in b.branches.iter().enumerate() {
            match branch.test {
                Some(t) => {
                    out.push(text(if k == 0 { "@if (" } else { " @else if (" }));
                    out.push(self.expr(t, 10));
                    out.push(text(") "));
                }
                None => out.push(text(" @else ")),
            }
            out.push(self.body(&branch.body));
        }
        Doc::Concat(out)
    }

    pub(super) fn for_block(&mut self, f: &ForBlock) -> Doc {
        let mut out = vec![text("@for ("), self.params(f.item, 6), text(" of "), self.expr(f.list, 20)];
        if let Some(key) = f.key {
            out.push(text("; key"));
            if !key.is_empty() {
                out.push(text(" "));
                out.push(self.expr(key, 30));
            }
        }
        if let Some(index) = f.index {
            out.push(text(format!("; index {}", index.of(self.src)).trim_end().to_string()));
        }
        out.push(text(") "));
        out.push(self.body(&f.body));
        if let Some(empty) = &f.empty {
            out.push(text(" @empty "));
            out.push(self.body(empty));
        }
        Doc::Concat(out)
    }

    pub(super) fn switch_block(&mut self, s: &SwitchBlock) -> Doc {
        let src = self.src;
        let mut out = vec![text("@switch ("), self.expr(s.subject, 9), text(") {")];
        // The parser skips the comments between cases, so they come from the source.
        let mut pos = s.subject.end as usize;
        pos += src[pos..].find('{').map_or(0, |i| i + 1);
        let mut entries: Vec<(&str, Doc)> = Vec::new();
        self.depth += 1;
        for case in &s.cases {
            pos = comments(src, pos, case.span.start as usize, &mut entries);
            let doc = self.case(case);
            entries.push((&src[pos..case.span.start as usize], doc));
            pos = case.span.end as usize;
        }
        comments(src, pos, (s.span.end as usize).saturating_sub(1), &mut entries);
        self.depth -= 1;
        if entries.is_empty() {
            out.push(text("}"));
            return Doc::Concat(out);
        }
        let mut inner = Vec::new();
        for (k, (ws, doc)) in entries.into_iter().enumerate() {
            inner.push(Doc::HardLine);
            if k > 0 && ws.matches('\n').count() > 1 {
                inner.push(Doc::HardLine);
            }
            inner.push(doc);
        }
        out.extend([indent(Doc::Concat(inner)), Doc::HardLine, text("}")]);
        Doc::Concat(out)
    }

    fn case(&mut self, c: &Case) -> Doc {
        let mut out = Vec::new();
        if c.tests.is_empty() {
            out.push(text("@default "));
        } else {
            out.push(text("@case ("));
            for (k, &t) in c.tests.iter().enumerate() {
                if k > 0 {
                    out.push(text(", "));
                }
                out.push(self.expr(t, 8));
            }
            out.push(text(") "));
        }
        out.push(self.body(&c.body));
        Doc::Concat(out)
    }

    pub(super) fn await_block(&mut self, a: &AwaitBlock) -> Doc {
        let mut out = vec![text("@await ("), self.expr(a.promise, 8), text(") "), self.body(&a.pending)];
        for (word, part) in [("@then", &a.then), ("@catch", &a.catch)] {
            if let Some((binding, body)) = part {
                out.push(text(format!(" {word} ")));
                if let Some(b) = *binding {
                    out.extend([text("("), self.params(b, word.len() + 2), text(") ")]);
                }
                out.push(self.body(body));
            }
        }
        Doc::Concat(out)
    }

    pub(super) fn snippet(&mut self, s: &SnippetBlock) -> Doc {
        let head = format!("@snippet {}(", s.name.of(self.src));
        let params = self.params(s.params, head.len());
        Doc::Concat(vec![text(head), params, text(") "), self.body(&s.body)])
    }

    /// `@render row(item)`: formatted only while it stays a call on the same name.
    pub(super) fn render(&mut self, expr: Span) -> Doc {
        let src = expr.of(self.src);
        let callee = &src[..src.find('(').unwrap_or(src.len())];
        let code = match self.ts.expr(src, self.width(8)) {
            Some(code) if code.starts_with(callee) && !code.contains('`') && !ends_in_line_comment(&code) => {
                lines(&code)
            }
            _ => text(verbatim(src)),
        };
        Doc::Concat(vec![text("@render "), code])
    }
}

/// Adds the `<!-- comments -->` in `src[from..to]` with the space before each; returns where they end.
fn comments<'s>(src: &'s str, mut from: usize, to: usize, out: &mut Vec<(&'s str, Doc)>) -> usize {
    while let Some(i) = src[from..to].find("<!--") {
        let start = from + i;
        let end = src[start..to].find("-->").map_or(to, |j| start + j + 3);
        out.push((&src[from..start], text(&src[start..end])));
        from = end;
    }
    from
}
