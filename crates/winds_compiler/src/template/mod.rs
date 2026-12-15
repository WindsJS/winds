//! Markup → DOM code: static HTML goes into a hoisted `<template>` that is cloned,
//! then the code walks to the dynamic nodes and binds one effect per dynamic part.
//! User expressions are copied verbatim; `reactive.rs` rewrites reactive reads afterwards.
//!
//! `fragment` below drives each piece of markup: `tree` lowers it to template nodes,
//! `html` prints their static HTML, and `element`, `events`, `blocks` and
//! `components` emit the code for the dynamic parts. On the server, `ssr` prints the
//! same nodes as one string instead, and the blocks return strings.

mod blocks;
mod code;
mod components;
mod element;
mod events;
mod expr;
mod html;
mod selector;
mod ssr;
mod tree;

use std::collections::{BTreeSet, HashMap, HashSet};

use winds_syntax::{Diagnostic, Node, Span};

pub(crate) use code::js_str;
pub use code::{Code, Mark};
pub(crate) use components::is_component;
pub(crate) use events::{event_name, is_event};
pub(crate) use expr::{Kind, classify, is_ident, split_call};
use tree::{K, Ns, TN, fix, is_dyn, needs_var, sep};

pub struct Gen<'a> {
    src: &'a str,
    /// Top-level `state`, `derived` and `prop` names.
    reactive: &'a HashSet<String>,
    /// Scope class, when the component has a `<style>`.
    class: Option<String>,
    /// Module-level template constants.
    pub hoisted: String,
    pub delegated: BTreeSet<String>,
    pub diags: Vec<Diagnostic>,
    /// Static components used, for the unknown-component check.
    pub components: Vec<(String, Span)>,
    /// Names imported from another framework's files, and that framework.
    foreign: &'a HashMap<String, &'static str>,
    /// The frameworks whose components the DOM code renders, each through `windsjs/<framework>`.
    pub frameworks: BTreeSet<&'static str>,
    templates: HashMap<(String, u8), String>,
    n: usize,
    scopes: Vec<Vec<(String, Mark)>>,
    ssr: bool,
}

impl<'a> Gen<'a> {
    pub fn new(
        src: &'a str,
        reactive: &'a HashSet<String>,
        foreign: &'a HashMap<String, &'static str>,
        class: Option<String>,
        ssr: bool,
    ) -> Self {
        Self {
            src,
            reactive,
            class,
            hoisted: String::new(),
            delegated: BTreeSet::new(),
            diags: Vec::new(),
            components: Vec::new(),
            foreign,
            frameworks: BTreeSet::new(),
            templates: HashMap::new(),
            n: 0,
            scopes: Vec::new(),
            ssr,
        }
    }

    /// `$.name(var, ` for the DOM, where a block is a statement at its anchor; `$.name(` on the
    /// server, where it is an expression that returns its HTML.
    fn open(&self, b: &mut Code, name: &str, var: &str) {
        b.s("$.").s(name).s("(");
        if !self.ssr {
            b.s(var).s(", ");
        }
    }

    fn close(&self, b: &mut Code) {
        b.s(if self.ssr { ")" } else { ");\n" });
    }

    /// Body of the component function: statements ending in `return <node>;`.
    pub fn component(&mut self, nodes: &'a [Node]) -> Code {
        self.fragment(nodes, Ns::Html, true, true).unwrap_or_default()
    }

    fn err(&mut self, code: &'static str, message: impl Into<String>, span: Span, help: Option<&str>) {
        self.diags.push(Diagnostic {
            code,
            message: message.into(),
            span,
            help: help.map(Into::into),
            fix: Vec::new(),
        });
    }

    fn var(&mut self, prefix: &str) -> String {
        self.n += 1;
        format!("$${prefix}{}", self.n)
    }

    fn is_reactive(&self, name: &str) -> bool {
        for s in self.scopes.iter().rev() {
            if s.iter().any(|(n, _)| n == name) {
                return true;
            }
        }
        self.reactive.contains(name)
    }

    fn class_arg(&self) -> String {
        self.class.as_ref().map_or(String::new(), |c| format!(", '{c}'"))
    }

    fn template(&mut self, html: String, single: bool, ns: Ns) -> String {
        let flags = u8::from(single) | if ns == Ns::Svg { 2 } else { 0 };
        if let Some(t) = self.templates.get(&(html.clone(), flags)) {
            return t.clone();
        }
        let name = self.var("t");
        let flag_arg = if flags > 0 { format!(", {flags}") } else { String::new() };
        self.hoisted += &format!("const {name} = $.template({}{flag_arg});\n", js_str(&html));
        self.templates.insert((html, flags), name.clone());
        name
    }

    /// Statements that build `nodes` and end in `return <node>;` (`None` when nothing renders).
    fn fragment(&mut self, nodes: &'a [Node], ns: Ns, root: bool, declare_snippets: bool) -> Option<Code> {
        let (mut items, mut snippets, mut targets) = (Vec::new(), Vec::new(), Vec::new());
        self.lower(nodes, ns, false, &mut items, &mut snippets, &mut targets);
        fix(&mut items, true);
        if root && items.is_empty() {
            items.push(sep());
        }
        if items.is_empty() && targets.is_empty() {
            return None;
        }
        let mut code = Code::default();
        if declare_snippets {
            for s in snippets {
                self.snippet(s, ns, &mut code);
            }
        }
        let mut attrs = Code::default();
        self.targets(&targets, &mut attrs);
        if items.is_empty() {
            code.append(attrs).s(if self.ssr { "return '';\n" } else { "return null;\n" });
            return Some(code);
        }

        // One component and nothing else: return its nodes directly.
        if let [TN { kind: K::Comp(el), .. }] = items.as_slice()
            && targets.is_empty()
            && !el.children.iter().any(|n| matches!(n, Node::Snippet(_)))
        {
            self.components.push((el.name.clone(), el.name_span));
            code.s("return ").src(self.src, el.name_span).s("(");
            self.props(el, &[], &mut code);
            code.s(");\n");
            return Some(code);
        }

        if self.ssr {
            code.append(attrs);
            self.ssr_fragment(&items, ns, &mut code);
            return Some(code);
        }
        let single = matches!(items.as_slice(), [TN { kind: K::El { .. }, .. }]);
        let mut html = String::new();
        self.html(&items, &mut html);
        let t = self.template(html, single, ns);
        let r = self.var("r");
        code.s(&format!("const {r} = {t}();\n"));
        if single {
            if let K::El { kids, .. } = &mut items[0].kind {
                self.walk(kids, &r, &mut code);
            }
            items[0].var = Some(r.clone());
        } else {
            self.walk(&mut items, &r, &mut code);
        }
        let (mut blocks, mut late) = (Code::default(), Code::default());
        self.emit(&items, ns, &mut attrs, &mut blocks, &mut late);
        code.append(attrs).append(blocks).append(late);
        code.s(&format!("return {r};\n"));
        Some(code)
    }

    /// `head => { … }`, or `None` when nothing renders.
    fn arrow(&mut self, nodes: &'a [Node], ns: Ns, mut head: Code, declare_snippets: bool) -> Option<Code> {
        let body = self.fragment(nodes, ns, false, declare_snippets)?;
        head.s(" => {\n").append(body).s("}");
        Some(head)
    }

    fn branch(&mut self, nodes: &'a [Node], ns: Ns, out: &mut Code) {
        let mut head = Code::default();
        head.s("()");
        match self.arrow(nodes, ns, head, true) {
            Some(f) => out.append(f),
            None => out.s("null"),
        };
    }

    fn walk(&mut self, items: &mut [TN<'a>], parent: &str, code: &mut Code) {
        let mut prev: Option<(String, usize)> = None;
        for (i, item) in items.iter_mut().enumerate() {
            if !needs_var(item) {
                continue;
            }
            // Server HTML holds no node for dynamic text that was empty, so the walk makes one.
            let text = if matches!(item.kind, K::Text(_)) { ", true" } else { "" };
            let (from, k) = match &prev {
                None => (format!("$.child({parent})"), i),
                Some((v, j)) => (v.clone(), i - j),
            };
            let expr = match k {
                0 => format!("$.child({parent}{text})"),
                1 if text.is_empty() => format!("$.next({from})"),
                _ => format!("$.next({from}, {k}{text})"),
            };
            let v = self.var("n");
            code.s(&format!("const {v} = {expr};\n"));
            if let K::El { kids, .. } = &mut item.kind {
                self.walk(kids, &v, code);
            }
            item.var = Some(v.clone());
            prev = Some((v, i));
        }
    }

    /// Attribute effects and events go to `a`, blocks and components to `b`,
    /// and `bind`/`ref` to `c` so they run after the content they depend on exists.
    fn emit(&mut self, items: &[TN<'a>], ns: Ns, a: &mut Code, b: &mut Code, c: &mut Code) {
        for it in items {
            let var = it.var.as_deref().unwrap_or("");
            match &it.kind {
                K::El { el, kids, ns: kns } => {
                    self.element(el, var, a, c);
                    self.emit(kids, *kns, a, b, c);
                }
                K::Text(parts) if is_dyn(parts) => self.dyn_text(parts, var, a),
                K::Anchor(node) => self.block(node, var, ns, b),
                K::Comp(el) => self.component_call(el, var, b),
                K::Slot(el) => self.slot(el, var, ns, b),
                K::Text(_) | K::Sep => {}
            }
        }
    }
}
