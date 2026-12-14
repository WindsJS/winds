//! The markup, printed through the document IR. Each gap between two nodes takes only
//! the forms that the compiler renders the same way, so formatting never changes the page.
//!
//! `children` lays out a list of nodes; `element` and `blocks` print one node each.

mod blocks;
mod element;

use std::mem::take;

use winds_syntax::whitespace::{is_blank, spaces, visible};
use winds_syntax::{Document, Node, Part, Span, Text};

use crate::WIDTH;
use crate::doc::{Doc, indent, print, text};
use crate::embed::{Ts, close, ends_in_line_comment, verbatim};

pub fn format(doc: &Document, src: &str, ts: &mut Ts) -> String {
    let mut p = Printer { src, ts, depth: 0 };
    let d = p.children(&doc.nodes, Kind::Top);
    print(&d, WIDTH).trim_end().to_string()
}

/// Elements that CSS lays out as blocks: they get their own line next to text.
const BLOCK: [&str; 39] = [
    "address",
    "article",
    "aside",
    "blockquote",
    "details",
    "dialog",
    "dd",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "hr",
    "li",
    "main",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "ul",
];

fn block_like(n: &Node) -> bool {
    match n {
        Node::Element(e) => BLOCK.contains(&e.name.as_str()) || e.name == "tr",
        Node::If(_) | Node::For(_) | Node::Switch(_) | Node::Await(_) | Node::Snippet(_) => true,
        _ => false,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// The file's markup.
    Top,
    Element,
    /// The `{ … }` of an `@` block.
    Body,
}

/// What may stand between two nodes, or between a node and the edge of its parent.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Gap {
    /// Nothing.
    Tight,
    /// Exactly one space.
    Space,
    /// A space or a line break.
    Soft,
    /// Nothing or a line break.
    Free,
}

#[derive(Clone, Copy)]
struct GapInfo {
    gap: Gap,
    newline: bool,
    blank_line: bool,
}

impl GapInfo {
    fn of(gap: Gap, ws: &str) -> Self {
        let lines = ws.matches('\n').count();
        GapInfo { gap, newline: lines > 0, blank_line: lines > 1 }
    }
}

/// The gap between the items at `a` and `b` in `nodes`, `None` being the parent's edge.
fn gap(nodes: &[Node], a: Option<usize>, b: Option<usize>, src: &str) -> GapInfo {
    let (lo, hi) = (a.map_or(0, |i| i + 1), b.unwrap_or(nodes.len()));
    let prev = nodes[..hi].iter().rev().find(|n| visible(n, src));
    let next = nodes[lo..].iter().find(|n| visible(n, src));
    // Whitespace beside text belongs to the text: any run renders as one space, and none at an edge.
    let text = |ws: &str, edge: bool| {
        let gap = if edge {
            Gap::Free
        } else if ws.is_empty() {
            Gap::Tight
        } else {
            Gap::Soft
        };
        GapInfo::of(gap, ws)
    };
    match (a.map(|i| &nodes[i]), b.map(|i| &nodes[i])) {
        (Some(Node::Text(t)), _) => return text(trailing_ws(t, src), next.is_none()),
        (_, Some(Node::Text(t))) => return text(leading_ws(t, src), prev.is_none()),
        _ => {}
    }
    let ws: String = nodes[lo..hi].iter().map(|n| n.span().of(src)).collect();
    let was = spaces(&ws, prev, next);
    let same = |ws: &str| spaces(ws, prev, next) == was;
    let gap = match (same(""), same(" "), same("\n")) {
        (true, _, true) => Gap::Free,
        (_, true, true) => Gap::Soft,
        (true, _, false) => Gap::Tight,
        _ => Gap::Space,
    };
    GapInfo::of(gap, &ws)
}

fn leading_ws<'s>(t: &Text, src: &'s str) -> &'s str {
    match t.parts.first() {
        Some(Part::Text(s)) => {
            let s = s.of(src);
            &s[..s.len() - s.trim_start_matches(|c: char| c.is_ascii_whitespace()).len()]
        }
        _ => "",
    }
}

fn trailing_ws<'s>(t: &Text, src: &'s str) -> &'s str {
    match t.parts.last() {
        Some(Part::Text(s)) => {
            let s = s.of(src);
            &s[s.trim_end_matches(|c: char| c.is_ascii_whitespace()).len()..]
        }
        _ => "",
    }
}

/// Prettier's fill: contents glued by tight gaps, between separators that break only when needed.
#[derive(Default)]
struct Fill {
    parts: Vec<Doc>,
    glued: Vec<Doc>,
}

impl Fill {
    fn glue(&mut self, d: Doc) {
        self.glued.push(d);
    }

    fn gap(&mut self, g: GapInfo, own_line: bool) {
        let sep = match g.gap {
            Gap::Tight => return,
            Gap::Space => return self.glue(text(" ")),
            _ if g.blank_line => Doc::Concat(vec![Doc::HardLine, Doc::HardLine]),
            _ if own_line => Doc::HardLine,
            Gap::Soft => Doc::Line,
            Gap::Free => Doc::SoftLine,
        };
        self.parts.push(Doc::Concat(take(&mut self.glued)));
        self.parts.push(sep);
    }

    fn finish(mut self) -> Doc {
        self.parts.push(Doc::Concat(self.glued));
        Doc::Fill(self.parts)
    }
}

pub(crate) struct Printer<'a> {
    src: &'a str,
    ts: &'a mut Ts,
    /// Nesting, for the width left to expressions.
    depth: usize,
}

impl Printer<'_> {
    /// The nodes between an opening and a closing token, with the line breaks at both ends.
    fn children(&mut self, nodes: &[Node], kind: Kind) -> Doc {
        let src = self.src;
        let items: Vec<usize> =
            (0..nodes.len()).filter(|&i| !matches!(&nodes[i], Node::Text(t) if is_blank(t, src))).collect();
        if items.is_empty() {
            return Doc::Concat(Vec::new());
        }
        let gaps: Vec<GapInfo> = (0..=items.len())
            .map(|k| gap(nodes, k.checked_sub(1).map(|k| items[k]), items.get(k).copied(), src))
            .collect();
        let block_at = |k: usize| items.get(k).is_some_and(|&i| block_like(&nodes[i]));
        if kind != Kind::Top {
            self.depth += 1;
        }
        let has_text = items.iter().any(|&i| matches!(nodes[i], Node::Text(_)));
        let (body, lead, trail) = if !has_text && gaps.iter().all(|g| matches!(g.gap, Gap::Free | Gap::Soft)) {
            // One node per line, unless the author kept them on one line and they fit there.
            let lines = kind != Kind::Element || gaps.iter().any(|g| g.newline) || (0..items.len()).any(block_at);
            let mut parts = Vec::new();
            for (k, &i) in items.iter().enumerate() {
                if k > 0 {
                    parts.push(match gaps[k].gap {
                        _ if lines => Doc::HardLine,
                        Gap::Soft => Doc::Line,
                        _ => Doc::SoftLine,
                    });
                    if lines && gaps[k].blank_line {
                        parts.push(Doc::HardLine);
                    }
                }
                parts.push(self.node(&nodes[i]));
            }
            let edge = || if lines { Doc::HardLine } else { Doc::SoftLine };
            (Doc::Concat(parts), edge(), edge())
        } else {
            let mut fill = Fill::default();
            for (k, &i) in items.iter().enumerate() {
                if k > 0 {
                    fill.gap(gaps[k], block_at(k - 1) || block_at(k));
                }
                match &nodes[i] {
                    Node::Text(t) => self.words(t, &mut fill),
                    n => {
                        let d = self.node(n);
                        fill.glue(d);
                    }
                }
            }
            // Edges render nothing; bodies, block elements and edges the author broke get a line.
            let edge = |g: GapInfo, block: bool| {
                if kind == Kind::Body || block || g.newline { Doc::HardLine } else { Doc::SoftLine }
            };
            (fill.finish(), edge(gaps[0], block_at(0)), edge(gaps[items.len()], block_at(items.len() - 1)))
        };
        if kind == Kind::Top {
            return body;
        }
        self.depth -= 1;
        Doc::Concat(vec![indent(Doc::Concat(vec![lead, body])), trail])
    }

    /// A text's words, glued to its `{expr}` parts where no space parts them.
    fn words(&mut self, t: &Text, fill: &mut Fill) {
        let mut pending: Option<GapInfo> = None;
        let mut started = false;
        for p in &t.parts {
            let mut add = |d: Doc, fill: &mut Fill, pending: &mut Option<GapInfo>| {
                if let Some(g) = pending.take().filter(|_| started) {
                    fill.gap(g, false);
                }
                started = true;
                fill.glue(d);
            };
            match *p {
                Part::Expr(e) => {
                    let d = Doc::Concat(vec![text("{"), self.code(e, 1, true), text("}")]);
                    add(d, fill, &mut pending);
                }
                Part::Text(s) => {
                    let mut rest = s.of(self.src);
                    while !rest.is_empty() {
                        let ws = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_whitespace()).len();
                        if ws > 0 {
                            pending = Some(GapInfo::of(Gap::Soft, &rest[..ws]));
                            rest = &rest[ws..];
                        }
                        let word = rest.find(|c: char| c.is_ascii_whitespace()).unwrap_or(rest.len());
                        if word > 0 {
                            add(text(&rest[..word]), fill, &mut pending);
                            rest = &rest[word..];
                        }
                    }
                }
            }
        }
    }

    fn node(&mut self, n: &Node) -> Doc {
        match n {
            Node::Element(el) => self.element(el),
            Node::Comment(s) => text(s.of(self.src)),
            Node::If(b) => self.if_block(b),
            Node::For(b) => self.for_block(b),
            Node::Switch(b) => self.switch_block(b),
            Node::Await(b) => self.await_block(b),
            Node::Snippet(b) => self.snippet(b),
            Node::Render(r) => self.render(r.expr),
            Node::Text(t) => {
                let mut fill = Fill::default();
                self.words(t, &mut fill);
                fill.finish()
            }
        }
    }

    /// An expression between two delimiters such as `{}` or `()`.
    fn expr(&mut self, span: Span, prefix: usize) -> Doc {
        self.code(span, prefix, false)
    }

    /// An expression, formatted when dprint reads it and as written otherwise. Multi-line
    /// code hugs its delimiters when `hug` is set or it opens a bracket on its first line.
    fn code(&mut self, span: Span, prefix: usize, hug: bool) -> Doc {
        let src = span.of(self.src);
        match self.ts.expr(src, self.width(prefix)) {
            // Re-indenting would change the lines of a template literal.
            Some(code) if code.contains('`') => text(close(&code)),
            // A trailing `// comment` would swallow the closing delimiter.
            Some(code) if ends_in_line_comment(&code) || (code.contains('\n') && !hug && !opens(&code)) => {
                Doc::Concat(vec![indent(Doc::Concat(vec![Doc::HardLine, lines(&code)])), Doc::HardLine])
            }
            Some(code) => lines(&code),
            None => text(verbatim(src)),
        }
    }

    /// Bindings, as in `@for (item of …)` or `@snippet row(item)`.
    fn params(&mut self, span: Span, prefix: usize) -> Doc {
        let src = span.of(self.src);
        match self.ts.params(src, self.width(prefix)) {
            Some(code) => text(code),
            None => text(verbatim(src)),
        }
    }

    fn width(&self, prefix: usize) -> u32 {
        WIDTH.saturating_sub(2 * self.depth + prefix).max(40) as u32
    }
}

/// Whether multi-line code ends its first line in an open bracket, as in `() => {`.
fn opens(code: &str) -> bool {
    code.lines().next().is_some_and(|l| l.ends_with(['{', '(', '[']))
}

/// Formatted code, its lines at the current indent.
fn lines(code: &str) -> Doc {
    let mut out = Vec::new();
    for (k, line) in code.split('\n').enumerate() {
        if k > 0 {
            out.push(Doc::HardLine);
        }
        out.push(text(line));
    }
    Doc::Concat(out)
}
