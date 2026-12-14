//! The template tree: markup lowered to the nodes the `<template>` holds. Blocks and
//! dynamic components become anchors, and the whitespace rules are applied here.

use winds_syntax::{AttrKind, Element, Node, Part, SnippetBlock, Span, Text};

use super::Gen;
use super::components::is_component;
use super::element::{is_directive, is_dynamic};
use super::html::collapse;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Ns {
    Html,
    Svg,
}

/// Dynamic text part after whitespace handling.
pub(super) enum P {
    Text(String),
    Expr(Span),
}

/// One node of the template being built.
pub(super) struct TN<'a> {
    pub(super) kind: K<'a>,
    pub(super) var: Option<String>,
}

pub(super) enum K<'a> {
    El {
        el: &'a Element,
        kids: Vec<TN<'a>>,
        ns: Ns,
    },
    /// Text node; static when it has no expression.
    Text(Vec<P>),
    /// A block or a dynamic component: content is inserted before this `<!>`.
    Anchor(&'a Node),
    /// A static component: this `<!>` is replaced by the component's nodes.
    Comp(&'a Element),
    Slot(&'a Element),
    /// `<!>`: a stable first node for a fragment that starts with a block.
    Sep,
}

pub(super) fn sep<'a>() -> TN<'a> {
    TN { kind: K::Sep, var: None }
}

fn el_dynamic(el: &Element) -> bool {
    el.attrs.iter().any(|a| match &a.kind {
        AttrKind::Named { name, value, .. } => is_directive(name) || is_dynamic(value),
        _ => true,
    })
}

pub(super) fn needs_var(t: &TN) -> bool {
    match &t.kind {
        K::El { el, kids, .. } => el_dynamic(el) || kids.iter().any(needs_var),
        K::Text(parts) => is_dyn(parts),
        K::Sep => false,
        _ => true,
    }
}

pub(super) fn is_dyn(parts: &[P]) -> bool {
    parts.iter().any(|p| matches!(p, P::Expr(_)))
}

fn is_blank(t: &Text, src: &str) -> bool {
    t.parts.iter().all(|p| matches!(p, Part::Text(_))) && t.span.of(src).bytes().all(|c| c.is_ascii_whitespace())
}

/// Nodes that count as neighbours for whitespace: not comments, snippets,
/// `<window>`/`<document>` or whitespace-only text.
fn visible(n: &Node, src: &str) -> bool {
    match n {
        Node::Comment(_) | Node::Snippet(_) => false,
        Node::Element(e) => e.name != "window" && e.name != "document",
        Node::Text(t) => !is_blank(t, src),
        _ => true,
    }
}

/// Merges neighbouring text into one node, so the browser parses the
/// template into exactly these nodes.
pub(super) fn fix(items: &mut Vec<TN>, block: bool) {
    let mut out: Vec<TN> = Vec::with_capacity(items.len());
    for it in items.drain(..) {
        if let K::Text(q) = it.kind {
            match out.last_mut() {
                Some(TN { kind: K::Text(p), .. }) => p.extend(q),
                _ => out.push(TN { kind: K::Text(q), var: None }),
            }
            continue;
        }
        out.push(it);
    }
    // Content is inserted before an anchor, so an anchor must not be a block's first node.
    if block && matches!(out.first().map(|t| &t.kind), Some(K::Anchor(_))) {
        out.insert(0, sep());
    }
    *items = out;
}

impl<'a> Gen<'a> {
    pub(super) fn lower(
        &mut self,
        nodes: &'a [Node],
        ns: Ns,
        keep_ws: bool,
        out: &mut Vec<TN<'a>>,
        snippets: &mut Vec<&'a SnippetBlock>,
        targets: &mut Vec<&'a Element>,
    ) {
        for (i, node) in nodes.iter().enumerate() {
            let kind = match node {
                Node::Text(t) => match self.text_parts(nodes, i, t, keep_ws) {
                    Some(parts) => K::Text(parts),
                    None => continue,
                },
                Node::Comment(_) => continue,
                Node::Snippet(s) => {
                    snippets.push(s);
                    continue;
                }
                Node::Element(el) => match el.name.as_str() {
                    "window" | "document" => {
                        targets.push(el);
                        continue;
                    }
                    "slot" => K::Slot(el),
                    name if is_component(name) => {
                        if self.is_reactive(name) {
                            K::Anchor(node)
                        } else {
                            K::Comp(el)
                        }
                    }
                    name => {
                        let kid_ns = match name {
                            "svg" => Ns::Svg,
                            "foreignObject" => Ns::Html,
                            _ => ns,
                        };
                        let raw = matches!(name, "pre" | "textarea" | "script" | "style");
                        let mut kids = Vec::new();
                        self.lower(&el.children, kid_ns, keep_ws || raw, &mut kids, snippets, targets);
                        fix(&mut kids, false);
                        K::El { el, kids, ns: kid_ns }
                    }
                },
                _ => K::Anchor(node),
            };
            out.push(TN { kind, var: None });
        }
    }

    /// Whitespace rules (as Vue's `condense`): runs become one space; whitespace-only
    /// text is dropped at the edges and between two tags when it holds a newline.
    fn text_parts(&self, nodes: &[Node], i: usize, t: &Text, keep_ws: bool) -> Option<Vec<P>> {
        let raw = t.span.of(self.src);
        if keep_ws {
            return Some(
                t.parts
                    .iter()
                    .map(|p| match p {
                        Part::Text(s) => P::Text(s.of(self.src).to_string()),
                        Part::Expr(e) => P::Expr(*e),
                    })
                    .collect(),
            );
        }
        if is_blank(t, self.src) {
            let prev = nodes[..i].iter().rev().find(|n| visible(n, self.src));
            let next = nodes[i + 1..].iter().find(|n| visible(n, self.src));
            let tag = |n: &Node| !matches!(n, Node::Text(_));
            return match (prev, next) {
                (Some(a), Some(b)) if !(raw.contains('\n') && tag(a) && tag(b)) => Some(vec![P::Text(" ".into())]),
                _ => None,
            };
        }
        Some(
            t.parts
                .iter()
                .map(|p| match p {
                    Part::Text(s) => P::Text(collapse(s.of(self.src))),
                    Part::Expr(e) => P::Expr(*e),
                })
                .collect(),
        )
    }
}
