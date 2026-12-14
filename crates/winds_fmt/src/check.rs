//! The safety net: the formatted file must parse to the same tree, with the same words
//! and whitespace that renders the same, or the file is left as it was.

use winds_syntax::whitespace::{Piece, keeps_whitespace, render};
use winds_syntax::{AttrKind, AttrValue, Document, Node, Part};

pub fn same(before: &Document, src: &str, after: &Document, out: &str) -> bool {
    let decls = |d: &Document| d.logic.decls.iter().map(|d| (d.kind, d.top_level)).collect::<Vec<_>>();
    after.diagnostics.is_empty()
        && decls(before) == decls(after)
        && before.style.is_some() == after.style.is_some()
        && shape(&before.nodes, src) == shape(&after.nodes, out)
}

/// The tree as text: tags, attribute names, words and rendered spaces. Expressions are
/// left out, as dprint changes how they are written.
fn shape(nodes: &[Node], src: &str) -> String {
    let mut out = String::new();
    walk(nodes, src, &mut out);
    out
}

fn walk(nodes: &[Node], src: &str, out: &mut String) {
    for (i, n) in nodes.iter().enumerate() {
        match n {
            Node::Text(_) => {
                for p in render(nodes, i, src).unwrap_or_default() {
                    match p {
                        Piece::Text(s) => space(out, &s),
                        Piece::Expr(_) => out.push_str("{}"),
                    }
                }
            }
            Node::Comment(s) => out.push_str(s.of(src)),
            Node::Element(e) => {
                out.push('<');
                out.push_str(&e.name);
                for a in &e.attrs {
                    out.push(' ');
                    match &a.kind {
                        AttrKind::Shorthand(s) => out.push_str(&format!("{{{}}}", s.of(src))),
                        AttrKind::Spread(_) => out.push_str("{...}"),
                        AttrKind::Named { name, value, .. } => {
                            out.push_str(name);
                            match value {
                                AttrValue::None => {}
                                AttrValue::Text(s) => out.push_str(&format!("={:?}", s.of(src))),
                                AttrValue::Expr(_) => out.push_str("={}"),
                                AttrValue::Parts(parts) => {
                                    out.push_str("=\"");
                                    for p in parts {
                                        match p {
                                            Part::Text(s) => out.push_str(s.of(src)),
                                            Part::Expr(_) => out.push_str("{}"),
                                        }
                                    }
                                    out.push('"');
                                }
                            }
                        }
                    }
                }
                out.push('>');
                if keeps_whitespace(&e.name) {
                    e.children.iter().for_each(|c| out.push_str(c.span().of(src)));
                } else {
                    walk(&e.children, src, out);
                }
                out.push_str("</>");
            }
            Node::If(b) => {
                for branch in &b.branches {
                    out.push_str(if branch.test.is_some() { "@if{" } else { "@else{" });
                    body(&branch.body, src, out);
                }
            }
            Node::For(b) => {
                out.push_str(&format!("@for {} {:?}{{", b.key.is_some(), b.index.map(|s| s.of(src))));
                body(&b.body, src, out);
                if let Some(e) = &b.empty {
                    out.push_str("@empty{");
                    body(e, src, out);
                }
            }
            Node::Switch(b) => {
                out.push_str("@switch{");
                for c in &b.cases {
                    out.push_str(&format!("@case {}{{", c.tests.len()));
                    body(&c.body, src, out);
                }
                out.push('}');
            }
            Node::Await(b) => {
                out.push_str("@await{");
                body(&b.pending, src, out);
                for (word, part) in [("@then", &b.then), ("@catch", &b.catch)] {
                    if let Some((binding, nodes)) = part {
                        out.push_str(&format!("{word} {}{{", binding.is_some()));
                        body(nodes, src, out);
                    }
                }
            }
            Node::Snippet(b) => {
                out.push_str(&format!("@snippet {}{{", b.name.of(src)));
                body(&b.body, src, out);
            }
            Node::Render(_) => out.push_str("@render"),
        }
    }
}

fn body(nodes: &[Node], src: &str, out: &mut String) {
    walk(nodes, src, out);
    out.push('}');
}

/// Appends rendered text; two spaces in a row are one, as a `<style>` between them leaves.
fn space(out: &mut String, s: &str) {
    out.push_str(if out.ends_with(' ') { s.strip_prefix(' ').unwrap_or(s) } else { s });
}
