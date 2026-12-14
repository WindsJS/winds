//! How whitespace in markup renders: the rule the compiler applies and the formatter keeps.
//! Outside `<pre>`, `<textarea>`, `<script>` and `<style>`:
//! - whitespace at the start and end of an element, a block body or the file is removed;
//! - whitespace-only text between two tags is removed when it holds a line break;
//! - every other run of whitespace becomes one space.

use crate::{Node, Part, Span, Text};

/// Elements whose content keeps its whitespace.
pub fn keeps_whitespace(name: &str) -> bool {
    matches!(name, "pre" | "textarea" | "script" | "style")
}

/// Text with no expression and only whitespace.
pub fn is_blank(t: &Text, src: &str) -> bool {
    t.parts.iter().all(|p| matches!(p, Part::Text(_))) && t.span.of(src).bytes().all(|c| c.is_ascii_whitespace())
}

/// Nodes that count as neighbours for whitespace: not comments, snippets,
/// `<window>`/`<document>` or whitespace-only text.
pub fn visible(n: &Node, src: &str) -> bool {
    match n {
        Node::Comment(_) | Node::Snippet(_) => false,
        Node::Element(e) => e.name != "window" && e.name != "document",
        Node::Text(t) => !is_blank(t, src),
        _ => true,
    }
}

/// Whether whitespace `ws` between the visible nodes `prev` and `next` renders as a space.
pub fn spaces(ws: &str, prev: Option<&Node>, next: Option<&Node>) -> bool {
    let tag = |n: &Node| !matches!(n, Node::Text(_));
    match (prev, next) {
        (Some(a), Some(b)) => !ws.is_empty() && !(ws.contains('\n') && tag(a) && tag(b)),
        _ => false,
    }
}

/// A piece of rendered text.
#[derive(Debug, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    Expr(Span),
}

/// What the text node `nodes[i]` renders, or `None` when it renders nothing.
pub fn render(nodes: &[Node], i: usize, src: &str) -> Option<Vec<Piece>> {
    let Node::Text(t) = &nodes[i] else { return None };
    let prev = nodes[..i].iter().rev().find(|n| visible(n, src));
    let next = nodes[i + 1..].iter().find(|n| visible(n, src));
    if is_blank(t, src) {
        return spaces(t.span.of(src), prev, next).then(|| vec![Piece::Text(" ".into())]);
    }
    let mut out: Vec<Piece> = t
        .parts
        .iter()
        .map(|p| match p {
            Part::Text(s) => Piece::Text(collapse(s.of(src))),
            Part::Expr(e) => Piece::Expr(*e),
        })
        .collect();
    if let (None, Some(Piece::Text(s))) = (prev, out.first_mut()) {
        s.drain(..s.len() - s.trim_start_matches(' ').len());
    }
    if let (None, Some(Piece::Text(s))) = (next, out.last_mut()) {
        s.truncate(s.trim_end_matches(' ').len());
    }
    out.retain(|p| !matches!(p, Piece::Text(s) if s.is_empty()));
    Some(out)
}

/// Collapses each whitespace run to one space.
pub fn collapse(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut ws = false;
    for c in s.chars() {
        if c.is_ascii_whitespace() {
            if !ws {
                out.push(' ');
            }
            ws = true;
        } else {
            out.push(c);
            ws = false;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered(markup: &str) -> Vec<String> {
        let doc = crate::parse(markup);
        let Some(Node::Element(el)) = doc.nodes.first() else { panic!("{markup}") };
        (0..el.children.len())
            .filter_map(|i| render(&el.children, i, markup))
            .map(|pieces| {
                pieces.iter().map(|p| if let Piece::Text(s) = p { s.as_str() } else { "{}" }).collect::<String>()
            })
            .collect()
    }

    #[test]
    fn edges_are_trimmed_and_runs_collapse() {
        assert_eq!(rendered("<p>\n  Hello,\n  {name}!  </p>"), ["Hello, {}!"]);
        assert_eq!(rendered("<p> a <b>b</b> c </p>"), ["a ", " c"]);
        assert_eq!(rendered("<p><!-- c --> a <i>b</i>\n<i>c</i></p>"), ["a "]);
        assert_eq!(rendered("<p><i>a</i> <i>b</i></p>"), [" "]);
        assert_eq!(rendered("<p>\u{a0}a</p>"), ["\u{a0}a"]);
    }

    #[test]
    fn collapse_keeps_one_space_per_run() {
        assert_eq!(collapse("\n  Hello\n  world  \n"), " Hello world ");
        assert_eq!(collapse("x"), "x");
    }
}
