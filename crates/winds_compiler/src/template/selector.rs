//! `selected === row.id` in a `@for` keyed by `row.id`, where `selected` is a state from outside the loop. The rows
//! read `selected` through a selector instead, untracked, and the selector re-runs only the rows whose key is its old
//! or its new value: selecting a row costs two rows, not every row.

use std::collections::HashSet;

use oxc::allocator::Allocator;
use oxc::ast::ast::{ArrowFunctionExpression, BinaryExpression, BinaryOperator, Class, Expression, Function};
use oxc::ast_visit::{Visit, walk};
use oxc::parser::Parser;
use oxc::span::{GetSpan, SourceType};
use oxc::syntax::scope::ScopeFlags;
use winds_syntax::{AttrKind, AttrValue, ForBlock, Node, Part, Span};

use super::{Gen, is_component, is_event};

/// Each state compared with the key, and its spans in those comparisons, in source order.
pub(super) type Selectors = Vec<(String, Vec<Span>)>;

impl Gen<'_> {
    /// The comparisons in `x`'s body that a selector serves.
    pub(super) fn selectors(&self, x: &ForBlock) -> Selectors {
        // The server renders once, so nothing re-runs there.
        if self.ssr || !plain(&x.body) {
            return Selectors::new();
        }
        let item = x.item.of(self.src);
        let mut find = Find {
            src: self.src,
            reactive: self.reactive,
            item,
            key: x.key.map_or(item, |k| k.of(self.src).trim()),
            bound: self.scopes.iter().flatten().map(|(n, _)| n.as_str()).collect(),
            out: Selectors::new(),
        };
        find.bound.extend([Some(x.item), x.index].into_iter().flatten().map(|s| s.of(self.src)));
        find.nodes(&x.body);
        find.out
    }
}

/// Elements and blocks only. A selected row re-runs everything that reads its item, which is harmless for DOM
/// bindings but would re-run a component's `effect`, re-call an `@await`'s promise or re-render a snippet.
fn plain(nodes: &[Node]) -> bool {
    nodes.iter().all(|n| match n {
        Node::Element(el) => {
            !is_component(&el.name)
                && !matches!(el.name.as_str(), "slot" | "head" | "window" | "document")
                && !el.attrs.iter().any(|a| matches!(a.kind, AttrKind::Spread(_)))
                && plain(&el.children)
        }
        Node::Text(_) | Node::Comment(_) => true,
        Node::If(x) => x.branches.iter().all(|b| plain(&b.body)),
        Node::Switch(x) => x.cases.iter().all(|c| plain(&c.body)),
        Node::For(x) => plain(&x.body) && x.empty.as_deref().is_none_or(plain),
        Node::Await(_) | Node::Snippet(_) | Node::Render(_) => false,
    })
}

struct Find<'s> {
    src: &'s str,
    reactive: &'s HashSet<String>,
    item: &'s str,
    key: &'s str,
    /// Names bound between the component and the expression: a state shadowed by one of them is not the state.
    bound: Vec<&'s str>,
    out: Selectors,
}

impl<'s> Find<'s> {
    fn nodes(&mut self, nodes: &'s [Node]) {
        for n in nodes {
            match n {
                Node::Element(el) => {
                    for a in &el.attrs {
                        // Handlers and bindings are not effects: they read the state when they run.
                        let AttrKind::Named { name, value, .. } = &a.kind else { continue };
                        if is_event(name) || name == "bind" || name == "ref" || name.starts_with("bind:") {
                            continue;
                        }
                        match value {
                            AttrValue::Expr(s) => self.expr(*s),
                            AttrValue::Parts(parts) => self.parts(parts),
                            AttrValue::None | AttrValue::Text(_) => {}
                        }
                    }
                    self.nodes(&el.children);
                }
                Node::Text(t) => self.parts(&t.parts),
                Node::If(x) => {
                    for b in &x.branches {
                        if let Some(t) = b.test {
                            self.expr(t);
                        }
                        self.nodes(&b.body);
                    }
                }
                Node::Switch(x) => {
                    self.expr(x.subject);
                    for c in &x.cases {
                        for &t in &c.tests {
                            self.expr(t);
                        }
                        self.nodes(&c.body);
                    }
                }
                Node::For(x) => {
                    self.expr(x.list);
                    let n = self.bound.len();
                    self.bound.extend([Some(x.item), x.index].into_iter().flatten().map(|s| s.of(self.src)));
                    // An inner loop that takes the item's name hides the item.
                    if !self.bound[n..].contains(&self.item) {
                        self.nodes(&x.body);
                    }
                    self.bound.truncate(n);
                    if let Some(e) = &x.empty {
                        self.nodes(e);
                    }
                }
                Node::Comment(_) | Node::Await(_) | Node::Snippet(_) | Node::Render(_) => {}
            }
        }
    }

    fn parts(&mut self, parts: &[Part]) {
        for p in parts {
            if let Part::Expr(s) = p {
                self.expr(*s);
            }
        }
    }

    fn expr(&mut self, s: Span) {
        let text = s.of(self.src);
        // Most expressions compare nothing with the key: those are not parsed.
        if !text.contains("==") || !text.contains(self.key) {
            return;
        }
        let alloc = Allocator::default();
        let Ok(e) = Parser::new(&alloc, text, SourceType::ts()).parse_expression() else { return };
        let mut cmp = Cmp { text, key: self.key, item: self.item, hits: Vec::new() };
        cmp.visit_expression(&e);
        for h in cmp.hits {
            let name = &text[h.start as usize..h.end as usize];
            if !self.reactive.contains(name) || self.bound.contains(&name) {
                continue;
            }
            let span = Span::new(s.start as usize + h.start as usize, s.start as usize + h.end as usize);
            match self.out.iter_mut().find(|(n, _)| n == name) {
                Some((_, spans)) => spans.push(span),
                None => self.out.push((name.to_string(), vec![span])),
            }
        }
    }
}

/// Finds `name === key` and `key !== name`, where `key` is the loop's key read from its item.
struct Cmp<'t> {
    text: &'t str,
    key: &'t str,
    item: &'t str,
    hits: Vec<oxc::span::Span>,
}

impl<'a> Visit<'a> for Cmp<'_> {
    fn visit_binary_expression(&mut self, it: &BinaryExpression<'a>) {
        // `==` converts its operands, so a key of 1 would equal a state of '1' and the selector would miss the row.
        if matches!(it.operator, BinaryOperator::StrictEquality | BinaryOperator::StrictInequality) {
            for (a, b) in [(&it.left, &it.right), (&it.right, &it.left)] {
                if let Expression::Identifier(id) = a.get_inner_expression()
                    && self.is_key(b.get_inner_expression())
                {
                    self.hits.push(id.span);
                }
            }
        }
        walk::walk_binary_expression(self, it);
    }

    // A function may run later, outside the binding's effect.
    fn visit_function(&mut self, _: &Function<'a>, _: ScopeFlags) {}
    fn visit_arrow_function_expression(&mut self, _: &ArrowFunctionExpression<'a>) {}
    fn visit_class(&mut self, _: &Class<'a>) {}
}

impl Cmp<'_> {
    /// The key's own text, read from the item, so evaluating it subscribes the row to its item.
    fn is_key(&self, e: &Expression) -> bool {
        let s = e.span();
        if self.text[s.start as usize..s.end as usize].trim() != self.key {
            return false;
        }
        let mut e = e;
        loop {
            e = match e {
                Expression::Identifier(id) => return id.name.as_str() == self.item,
                Expression::StaticMemberExpression(m) => &m.object,
                Expression::ComputedMemberExpression(m) => &m.object,
                _ => return false,
            };
        }
    }
}
