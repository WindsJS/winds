//! Markup → DOM code: static HTML goes into a hoisted `<template>` that is cloned,
//! then the code walks to the dynamic nodes and binds one effect per dynamic part.
//! User expressions are copied verbatim; `lib.rs` rewrites reactive reads afterwards.

use std::collections::{BTreeSet, HashMap, HashSet};

use oxc::allocator::Allocator;
use oxc::ast::ast::{ChainElement, Expression};
use oxc::parser::Parser;
use oxc::span::SourceType;
use winds_syntax::js::{self, Tok};
use winds_syntax::{
    Attr, AttrKind, AttrValue, AwaitBlock, Diagnostic, Element, ForBlock, IfBlock, Node, Part, RenderTag, SnippetBlock,
    Span, SwitchBlock, Text,
};

/// How a template binding is read: `x.v` (signal) or `x()` (snippet parameter).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Value,
    Thunk,
}

/// Generated code, plus where copied source text and reactive bindings sit in it.
#[derive(Default, Debug)]
pub struct Code {
    pub text: String,
    /// `(offset in text, offset in source, len)`.
    pub segs: Vec<(usize, usize, usize)>,
    /// Offsets of binding identifiers whose reads must be rewritten.
    pub marks: Vec<(usize, Mark)>,
}

impl Code {
    fn s(&mut self, t: &str) -> &mut Self {
        self.text.push_str(t);
        self
    }
    fn src(&mut self, src: &str, span: Span) -> &mut Self {
        self.segs.push((self.text.len(), span.start as usize, (span.end - span.start) as usize));
        self.text.push_str(span.of(src));
        self
    }
    fn mark(&mut self, src: &str, span: Span, m: Mark) -> &mut Self {
        self.marks.push((self.text.len(), m));
        self.src(src, span)
    }
    fn append(&mut self, o: Code) -> &mut Self {
        let d = self.text.len();
        self.segs.extend(o.segs.into_iter().map(|(a, b, c)| (a + d, b, c)));
        self.marks.extend(o.marks.into_iter().map(|(a, m)| (a + d, m)));
        self.text.push_str(&o.text);
        self
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ns {
    Html,
    Svg,
}

/// Dynamic text part after whitespace handling.
enum P {
    Text(String),
    Expr(Span),
}

/// One node of the template being built.
struct TN<'a> {
    kind: K<'a>,
    var: Option<String>,
}

enum K<'a> {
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

fn sep<'a>() -> TN<'a> {
    TN { kind: K::Sep, var: None }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Ident,
    Member,
    Function,
    Literal,
    /// Call, assignment, update: reads as a statement in a handler.
    Action,
    Other,
}

fn classify(text: &str) -> Kind {
    let alloc = Allocator::default();
    let Ok(e) = Parser::new(&alloc, text, SourceType::ts()).parse_expression() else {
        return Kind::Other;
    };
    match e.get_inner_expression() {
        Expression::Identifier(_) => Kind::Ident,
        Expression::StaticMemberExpression(_)
        | Expression::ComputedMemberExpression(_)
        | Expression::PrivateFieldExpression(_) => Kind::Member,
        Expression::ChainExpression(c) => match c.expression {
            ChainElement::CallExpression(_) => Kind::Action,
            _ => Kind::Member,
        },
        Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_) => Kind::Function,
        Expression::StringLiteral(_)
        | Expression::NumericLiteral(_)
        | Expression::BooleanLiteral(_)
        | Expression::NullLiteral(_)
        | Expression::BigIntLiteral(_) => Kind::Literal,
        Expression::TemplateLiteral(t) if t.expressions.is_empty() => Kind::Literal,
        Expression::CallExpression(_)
        | Expression::NewExpression(_)
        | Expression::AssignmentExpression(_)
        | Expression::UpdateExpression(_)
        | Expression::SequenceExpression(_)
        | Expression::AwaitExpression(_) => Kind::Action,
        _ => Kind::Other,
    }
}

const VOID: [&str; 14] =
    ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"];

/// Bubbling events handled by one listener on the document.
const DELEGATED: [&str; 23] = [
    "beforeinput",
    "click",
    "change",
    "dblclick",
    "contextmenu",
    "focusin",
    "focusout",
    "input",
    "keydown",
    "keyup",
    "mousedown",
    "mousemove",
    "mouseout",
    "mouseover",
    "mouseup",
    "pointerdown",
    "pointermove",
    "pointerout",
    "pointerover",
    "pointerup",
    "touchend",
    "touchmove",
    "touchstart",
];

fn is_event(name: &str) -> bool {
    name.len() > 2 && name.starts_with("on") && name.as_bytes()[2].is_ascii_alphabetic()
}

fn is_dynamic(v: &AttrValue) -> bool {
    matches!(v, AttrValue::Expr(_) | AttrValue::Parts(_))
}

fn is_component(name: &str) -> bool {
    name.as_bytes()[0].is_ascii_uppercase() || name.contains('.')
}

fn is_ident(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && js::is_ident_start(b[0]) && b.iter().all(|&c| js::is_ident_char(c))
}

/// Attributes that the template cannot hold.
fn is_directive(name: &str) -> bool {
    is_event(name) || name == "bind" || name == "ref" || name.starts_with("bind:")
}

fn el_dynamic(el: &Element) -> bool {
    el.attrs.iter().any(|a| match &a.kind {
        AttrKind::Named { name, value, .. } => is_directive(name) || is_dynamic(value),
        _ => true,
    })
}

fn needs_var(t: &TN) -> bool {
    match &t.kind {
        K::El { el, kids, .. } => el_dynamic(el) || kids.iter().any(needs_var),
        K::Text(parts) => is_dyn(parts),
        K::Sep => false,
        _ => true,
    }
}

/// Object key: bare when it is an identifier.
fn key(name: &str) -> String {
    if is_ident(name) { name.to_string() } else { js_str(name) }
}

fn is_dyn(parts: &[P]) -> bool {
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

fn js_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('\'');
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '\'' => o.push_str("\\'"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\u{2028}' => o.push_str("\\u2028"),
            '\u{2029}' => o.push_str("\\u2029"),
            _ => o.push(c),
        }
    }
    o.push('\'');
    o
}

fn tpl_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('`', "\\`").replace("${", "\\${")
}

/// Decodes the HTML entities that matter in attribute and text values.
fn decode(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let semi = rest.find(';').filter(|&e| e <= 10);
        let ch = semi.and_then(|e| {
            let ent = &rest[1..e];
            match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                    u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
                }
                _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
                _ => None,
            }
        });
        match (ch, semi) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Collapses each whitespace run to one space.
fn collapse(s: &str) -> String {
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

/// Merges neighbouring text into one node, so the browser parses the
/// template into exactly these nodes.
fn fix(items: &mut Vec<TN>, block: bool) {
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

/// `callee(args)` → callee span (without `?.`) and argument spans.
fn split_call(b: &[u8], s: usize, e: usize) -> Option<(Span, Vec<Span>)> {
    if e == 0 || b[e - 1] != b')' {
        return None;
    }
    let lx = js::Lexer::new(&b[..e], s);
    let mut depth = 0i32;
    for (tok, ts, _) in lx {
        match tok {
            Tok::Punct(b'(') => {
                if depth == 0 && js::matching(&b[..e], ts) == Some(e - 1) {
                    let (cs, mut ce) = js::trim(b, s, ts);
                    if b[cs..ce].ends_with(b"?.") {
                        ce -= 2;
                    }
                    let (cs, ce) = js::trim(b, cs, ce);
                    let args = js::split_top(b, ts + 1, e - 1, b',')
                        .into_iter()
                        .map(|(a, z)| js::trim(b, a, z))
                        .filter(|(a, z)| a < z)
                        .map(|(a, z)| Span::new(a, z))
                        .collect();
                    return Some((Span::new(cs, ce), args));
                }
                depth += 1;
            }
            Tok::Punct(b'[' | b'{') => depth += 1,
            Tok::Punct(b')' | b']' | b'}') => depth -= 1,
            _ => {}
        }
    }
    None
}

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
    templates: HashMap<(String, u8), String>,
    n: usize,
    scopes: Vec<Vec<(String, Mark)>>,
}

impl<'a> Gen<'a> {
    pub fn new(src: &'a str, reactive: &'a HashSet<String>, class: Option<String>) -> Self {
        Self {
            src,
            reactive,
            class,
            hoisted: String::new(),
            delegated: BTreeSet::new(),
            diags: Vec::new(),
            components: Vec::new(),
            templates: HashMap::new(),
            n: 0,
            scopes: Vec::new(),
        }
    }

    /// Body of the component function: statements ending in `return <node>;`.
    pub fn component(&mut self, nodes: &'a [Node]) -> Code {
        self.fragment(nodes, Ns::Html, true, true).unwrap_or_default()
    }

    fn err(&mut self, code: &'static str, message: impl Into<String>, span: Span, help: Option<&str>) {
        self.diags.push(Diagnostic { code, message: message.into(), span, help: help.map(Into::into) });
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
            code.append(attrs).s("return null;\n");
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

    fn lower(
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

    fn html(&self, items: &[TN], out: &mut String) {
        for it in items {
            match &it.kind {
                K::El { el, kids, .. } => {
                    self.open_tag(el, out);
                    if !VOID.contains(&el.name.as_str()) {
                        self.html(kids, out);
                        out.push_str("</");
                        out.push_str(&el.name);
                        out.push('>');
                    }
                }
                K::Text(parts) if is_dyn(parts) => out.push(' '),
                K::Text(parts) => {
                    for p in parts {
                        if let P::Text(t) = p {
                            out.push_str(t);
                        }
                    }
                }
                _ => out.push_str("<!>"),
            }
        }
    }

    fn open_tag(&self, el: &Element, out: &mut String) {
        out.push('<');
        out.push_str(&el.name);
        let mut has_class = false;
        for a in &el.attrs {
            match &a.kind {
                AttrKind::Named { name, value, .. } => {
                    if name == "class" {
                        has_class = true;
                    }
                    if is_directive(name) || is_dynamic(value) {
                        continue;
                    }
                    out.push(' ');
                    match (&self.class, name.as_str(), value) {
                        (Some(c), "class", AttrValue::Text(sp)) => {
                            let text = sp.of(self.src).replace('"', "&quot;");
                            out.push_str(&format!("class=\"{} {c}\"", text.trim()));
                        }
                        (Some(c), "class", _) => out.push_str(&format!("class=\"{c}\"")),
                        _ => out.push_str(a.span.of(self.src)),
                    }
                }
                AttrKind::Shorthand(sp) if sp.of(self.src) == "class" => has_class = true,
                _ => {}
            }
        }
        if let (Some(c), false) = (&self.class, has_class) {
            out.push_str(&format!(" class=\"{c}\""));
        }
        out.push('>');
    }

    fn walk(&mut self, items: &mut [TN<'a>], parent: &str, code: &mut Code) {
        let mut prev: Option<(String, usize)> = None;
        for (i, item) in items.iter_mut().enumerate() {
            if !needs_var(item) {
                continue;
            }
            let expr = match &prev {
                None => format!("{parent}.firstChild{}", ".nextSibling".repeat(i)),
                Some((v, j)) => format!("{v}{}", ".nextSibling".repeat(i - j)),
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

    fn targets(&mut self, targets: &[&'a Element], a: &mut Code) {
        for el in targets {
            for attr in &el.attrs {
                match &attr.kind {
                    AttrKind::Named { name, value, .. } if is_event(name) => {
                        self.event(&el.name, attr, name, value, false, a);
                    }
                    _ => self.err(
                        "W0315",
                        format!("`<{}>` only takes event handlers", el.name),
                        attr.span,
                        Some("Write `<window onresize={…} />`."),
                    ),
                }
            }
        }
    }

    fn element(&mut self, el: &'a Element, var: &str, a: &mut Code, c: &mut Code) {
        for attr in &el.attrs {
            match &attr.kind {
                AttrKind::Spread(sp) => {
                    a.s("$.spread(").s(var).s(", () => (").src(self.src, *sp).s(")");
                    a.s(&self.class_arg()).s(");\n");
                }
                AttrKind::Shorthand(sp) => {
                    let name = sp.of(self.src);
                    self.dyn_attr(var, name, &AttrValue::Expr(*sp), a);
                }
                AttrKind::Named { name, value, .. } => {
                    if is_event(name) {
                        // A delegated handler is one property per event, so a repeated event needs real listeners.
                        let same = |a: &Attr| matches!(&a.kind, AttrKind::Named { name: n, .. } if is_event(n) && event_name(n) == event_name(name));
                        let delegate = el.attrs.iter().filter(|a| same(a)).count() == 1;
                        self.event(var, attr, name, value, delegate, a);
                    } else if name == "bind" {
                        self.bind(var, None, attr, value, c);
                    } else if name == "ref" || name == "bind:this" {
                        self.reference(var, attr, value, c);
                    } else if let Some(p) = name.strip_prefix("bind:") {
                        let p = if matches!(p, "value" | "checked" | "group") { None } else { Some(p) };
                        self.bind(var, p, attr, value, c);
                    } else if is_dynamic(value) {
                        self.dyn_attr(var, name, value, a);
                    }
                }
            }
        }
    }

    fn value(&self, v: &AttrValue, code: &mut Code) {
        match v {
            AttrValue::None => {
                code.s("true");
            }
            AttrValue::Text(sp) => {
                code.s(&js_str(&decode(sp.of(self.src))));
            }
            AttrValue::Expr(sp) => {
                code.s("(").src(self.src, *sp).s(")");
            }
            AttrValue::Parts(parts) => {
                code.s("`");
                for p in parts {
                    match p {
                        Part::Text(t) => code.s(&tpl_escape(&decode(t.of(self.src)))),
                        Part::Expr(e) => code.s("${$.s(").src(self.src, *e).s(")}"),
                    };
                }
                code.s("`");
            }
        }
    }

    fn dyn_attr(&mut self, var: &str, name: &str, value: &AttrValue, a: &mut Code) {
        match name {
            "class" => {
                a.s("$.cls(").s(var).s(", () => ");
                self.value(value, a);
                a.s(&self.class_arg()).s(");\n");
            }
            "style" => {
                a.s("$.style(").s(var).s(", () => ");
                self.value(value, a);
                a.s(");\n");
            }
            _ => {
                a.s("$.attr(").s(var).s(", ").s(&js_str(name)).s(", () => ");
                self.value(value, a);
                a.s(");\n");
            }
        }
    }

    /// `target` is an element variable, or `window`/`document` for their special elements.
    fn event(&mut self, target: &str, attr: &Attr, name: &str, value: &AttrValue, delegate: bool, code: &mut Code) {
        let global = matches!(target, "window" | "document");
        let ev = event_name(name);
        let it = name.split('.').skip(1);
        let AttrValue::Expr(sp) = value else {
            return self.err(
                "W0310",
                format!("`{name}` needs an expression"),
                attr.span,
                Some("Write `onclick={save}` or `onclick={count++}`."),
            );
        };
        let (mut keys, mut pre, mut opts, mut self_only) = (Vec::new(), String::new(), Vec::new(), false);
        for m in it {
            match m {
                "prevent" => pre += "event.preventDefault(); ",
                "stop" => pre += "event.stopPropagation(); ",
                "self" => self_only = true,
                "once" | "capture" | "passive" => opts.push(format!("{m}: true")),
                "enter" => keys.push("Enter"),
                "esc" => keys.push("Escape"),
                "space" => keys.push(" "),
                "tab" => keys.push("Tab"),
                "up" => keys.push("ArrowUp"),
                "down" => keys.push("ArrowDown"),
                "left" => keys.push("ArrowLeft"),
                "right" => keys.push("ArrowRight"),
                _ => {
                    return self.err(
                        "W0311",
                        format!("Unknown event modifier `.{m}`"),
                        attr.span,
                        Some("Modifiers: .prevent .stop .once .self .capture .passive .enter .esc .space .tab .up .down .left .right"),
                    );
                }
            }
        }
        let kind = classify(sp.of(self.src));
        let mut h = Code::default();
        if keys.is_empty() && !self_only && pre.is_empty() {
            match kind {
                Kind::Function => {
                    h.src(self.src, *sp);
                }
                Kind::Ident if !self.is_reactive(sp.of(self.src)) => {
                    h.src(self.src, *sp);
                }
                Kind::Ident | Kind::Member => {
                    h.s("(event) => ").src(self.src, *sp).s("?.(event)");
                }
                _ => {
                    h.s("(event) => { ").src(self.src, *sp).s("; }");
                }
            }
        } else {
            h.s("(event) => { ");
            if !keys.is_empty() {
                let test: Vec<String> = keys.iter().map(|k| format!("event.key !== {}", js_str(k))).collect();
                h.s(&format!("if ({}) return; ", test.join(" && ")));
            }
            if self_only {
                h.s("if (event.target !== event.currentTarget) return; ");
            }
            h.s(&pre);
            match kind {
                Kind::Function => h.s("(").src(self.src, *sp).s(")(event); "),
                Kind::Ident | Kind::Member => h.src(self.src, *sp).s("?.(event); "),
                _ => h.src(self.src, *sp).s("; "),
            };
            h.s("}");
        }
        if delegate && opts.is_empty() && DELEGATED.contains(&ev.as_str()) {
            code.s(&format!("{target}.$${ev} = ")).append(h).s(";\n");
            self.delegated.insert(ev);
        } else {
            code.s(if global { "$.listen(" } else { "$.on(" }).s(target).s(&format!(", '{ev}', ")).append(h);
            if !opts.is_empty() {
                code.s(&format!(", {{ {} }}", opts.join(", ")));
            }
            code.s(");\n");
        }
    }

    fn bind(&mut self, var: &str, prop: Option<&str>, attr: &Attr, value: &AttrValue, c: &mut Code) {
        let target = match value {
            AttrValue::Expr(sp) if matches!(classify(sp.of(self.src)), Kind::Ident | Kind::Member) => *sp,
            _ => {
                return self.err(
                    "W0312",
                    "`bind` needs a variable or property",
                    attr.span,
                    Some("Write `bind={text}` or `bind={user.name}`."),
                );
            }
        };
        match prop {
            None => c.s("$.bind(").s(var).s(", () => "),
            Some(p) => c.s("$.bind_prop(").s(var).s(", ").s(&js_str(p)).s(", () => "),
        };
        c.src(self.src, target).s(", ($$v) => ").src(self.src, target).s(" = $$v);\n");
    }

    fn reference(&mut self, var: &str, attr: &Attr, value: &AttrValue, c: &mut Code) {
        let AttrValue::Expr(sp) = value else {
            return self.err("W0312", "`ref` needs a variable", attr.span, Some("Write `ref={el}`."));
        };
        match classify(sp.of(self.src)) {
            Kind::Function => c.s("(").src(self.src, *sp).s(")(").s(var).s(");\n"),
            _ => c.src(self.src, *sp).s(" = ").s(var).s(";\n"),
        };
    }

    fn dyn_text(&mut self, parts: &[P], var: &str, a: &mut Code) {
        a.s("$.text(").s(var).s(", () => ");
        if let [P::Expr(e)] = parts {
            a.s("(").src(self.src, *e).s(")");
        } else {
            a.s("`");
            for p in parts {
                match p {
                    P::Text(t) => a.s(&tpl_escape(&decode(t))),
                    P::Expr(e) => a.s("${$.s(").src(self.src, *e).s(")}"),
                };
            }
            a.s("`");
        }
        a.s(");\n");
    }

    fn block(&mut self, node: &'a Node, var: &str, ns: Ns, b: &mut Code) {
        match node {
            Node::If(x) => self.if_block(x, var, ns, b),
            Node::For(x) => self.for_block(x, var, ns, b),
            Node::Switch(x) => self.switch_block(x, var, ns, b),
            Node::Await(x) => self.await_block(x, var, ns, b),
            Node::Render(x) => self.render_tag(x, var, b),
            Node::Element(el) => self.dynamic_component(el, var, b),
            _ => {}
        }
    }

    fn if_block(&mut self, x: &'a IfBlock, var: &str, ns: Ns, b: &mut Code) {
        b.s("$.if_block(").s(var).s(", () => ");
        let mut other = None;
        for (i, br) in x.branches.iter().enumerate() {
            match br.test {
                Some(t) => {
                    b.s("(").src(self.src, t).s(&format!(") ? {i} : "));
                }
                None => other = Some(i),
            }
        }
        b.s(&other.map_or("-1".to_string(), |i| i.to_string())).s(", [");
        for br in &x.branches {
            self.branch(&br.body, ns, b);
            b.s(", ");
        }
        b.s("]);\n");
    }

    fn switch_block(&mut self, x: &'a SwitchBlock, var: &str, ns: Ns, b: &mut Code) {
        b.s("$.if_block(").s(var).s(", () => { const $$s = (").src(self.src, x.subject).s("); return ");
        let mut default = None;
        for (i, c) in x.cases.iter().enumerate() {
            if c.tests.is_empty() {
                default = Some(i);
                continue;
            }
            b.s("(");
            for (j, t) in c.tests.iter().enumerate() {
                if j > 0 {
                    b.s(" || ");
                }
                b.s("$$s === (").src(self.src, *t).s(")");
            }
            b.s(&format!(") ? {i} : "));
        }
        b.s(&default.map_or("-1".to_string(), |i| i.to_string())).s("; }, [");
        for c in &x.cases {
            self.branch(&c.body, ns, b);
            b.s(", ");
        }
        b.s("]);\n");
    }

    fn for_block(&mut self, x: &'a ForBlock, var: &str, ns: Ns, b: &mut Code) {
        let item = x.item.of(self.src);
        if !is_ident(item) {
            return self.err(
                "W0303",
                "`@for` needs a plain name for the item",
                x.item,
                Some("Write `@for (user of users)` and use `user.name` inside."),
            );
        }
        b.s("$.each(").s(var).s(", () => (").src(self.src, x.list).s("), ");
        match x.key {
            Some(k) => {
                b.s("(").src(self.src, x.item);
                if let Some(i) = x.index {
                    b.s(", ").src(self.src, i);
                }
                b.s(") => (").src(self.src, k).s("), ");
            }
            None => {
                b.s("null, ");
            }
        }
        let mut head = Code::default();
        head.s("(").mark(self.src, x.item, Mark::Value);
        let mut scope = vec![(item.to_string(), Mark::Value)];
        if let Some(i) = x.index {
            head.s(", ").mark(self.src, i, Mark::Value);
            scope.push((i.of(self.src).to_string(), Mark::Value));
        }
        head.s(")");
        self.scopes.push(scope);
        let body = self.arrow(&x.body, ns, head, true);
        self.scopes.pop();
        match body {
            Some(f) => b.append(f),
            None => b.s("null"),
        };
        if let Some(e) = &x.empty {
            b.s(", ");
            self.branch(e, ns, b);
        }
        b.s(");\n");
    }

    fn await_block(&mut self, x: &'a AwaitBlock, var: &str, ns: Ns, b: &mut Code) {
        b.s("$.await_block(").s(var).s(", () => (").src(self.src, x.promise).s("), ");
        self.branch(&x.pending, ns, b);
        b.s(", ");
        self.bound_branch(x.then.as_ref(), ns, b);
        b.s(", ");
        self.bound_branch(x.catch.as_ref(), ns, b);
        b.s(");\n");
    }

    fn bound_branch(&mut self, br: Option<&'a (Option<Span>, Vec<Node>)>, ns: Ns, b: &mut Code) {
        let Some((binding, body)) = br else {
            b.s("null");
            return;
        };
        let mut head = Code::default();
        head.s("(");
        let mut scope = Vec::new();
        if let Some(sp) = binding {
            let name = sp.of(self.src);
            if !is_ident(name) {
                self.err("W0303", "`@then`/`@catch` need a plain name", *sp, Some("Write `@then (user)`."));
            }
            head.mark(self.src, *sp, Mark::Value);
            scope.push((name.to_string(), Mark::Value));
        }
        head.s(")");
        self.scopes.push(scope);
        let f = self.arrow(body, ns, head, true);
        self.scopes.pop();
        match f {
            Some(f) => b.append(f),
            None => b.s("null"),
        };
    }

    fn render_tag(&mut self, r: &RenderTag, var: &str, b: &mut Code) {
        let bytes = self.src.as_bytes();
        let Some((callee, args)) = split_call(bytes, r.expr.start as usize, r.expr.end as usize) else {
            return self.err("W0214", "`@render` needs a call", r.expr, Some("Write `@render row(item)`."));
        };
        b.s("$.render(").s(var).s(", () => ").src(self.src, callee).s(", [");
        for a in args {
            b.s("() => (").src(self.src, a).s("), ");
        }
        b.s("]);\n");
    }

    fn snippet(&mut self, s: &'a SnippetBlock, ns: Ns, out: &mut Code) {
        let b = self.src.as_bytes();
        let mut head = Code::default();
        head.s("function ").src(self.src, s.name).s("(");
        let mut scope = Vec::new();
        for (ps, pe) in js::split_top(b, s.params.start as usize, s.params.end as usize, b',') {
            let (ps, pe) = js::trim(b, ps, pe);
            if ps == pe {
                continue;
            }
            let mut ie = ps;
            while ie < pe && js::is_ident_char(b[ie]) {
                ie += 1;
            }
            if ie == ps || !js::is_ident_start(b[ps]) {
                return self.err(
                    "W0313",
                    "Snippet parameters must be plain names",
                    Span::new(ps, pe),
                    Some("Write `@snippet row(item)` and use `item.name` inside."),
                );
            }
            if !scope.is_empty() {
                head.s(", ");
            }
            head.mark(self.src, Span::new(ps, ie), Mark::Thunk);
            if ie < pe {
                head.src(self.src, Span::new(ie, pe));
            }
            scope.push((self.src[ps..ie].to_string(), Mark::Thunk));
        }
        head.s(") {\n");
        self.scopes.push(scope);
        let body = self.fragment(&s.body, ns, false, true);
        self.scopes.pop();
        out.append(head);
        match body {
            Some(c) => out.append(c),
            None => out.s("return null;\n"),
        };
        out.s("}\n");
    }

    fn slot(&mut self, el: &'a Element, var: &str, ns: Ns, b: &mut Code) {
        b.s("$.slot(").s(var).s(", $$props.children");
        let mut head = Code::default();
        head.s("()");
        if let Some(f) = self.arrow(&el.children, ns, head, true) {
            b.s(", ").append(f);
        }
        b.s(");\n");
    }

    fn component_call(&mut self, el: &'a Element, var: &str, b: &mut Code) {
        self.components.push((el.name.clone(), el.name_span));
        self.with_snippets(el, b, |g, snippets, b| {
            b.s(var).s(".replaceWith(").src(g.src, el.name_span).s("(");
            g.props(el, snippets, b);
            b.s("));\n");
        });
    }

    fn dynamic_component(&mut self, el: &'a Element, var: &str, b: &mut Code) {
        self.with_snippets(el, b, |g, snippets, b| {
            b.s("$.component(").s(var).s(", () => ").src(g.src, el.name_span).s(", ");
            g.props(el, snippets, b);
            b.s(");\n");
        });
    }

    /// Snippets written inside a component tag are declared in a block around
    /// the call, so two components may each pass a snippet with the same name.
    fn with_snippets(
        &mut self,
        el: &'a Element,
        b: &mut Code,
        f: impl FnOnce(&mut Self, &[&'a SnippetBlock], &mut Code),
    ) {
        let snippets: Vec<&'a SnippetBlock> =
            el.children.iter().filter_map(|n| if let Node::Snippet(s) = n { Some(s) } else { None }).collect();
        if snippets.is_empty() {
            return f(self, &[], b);
        }
        b.s("{\n");
        for s in &snippets {
            self.snippet(s, Ns::Html, b);
        }
        f(self, &snippets, b);
        b.s("}\n");
    }

    /// The props object for a component: getters for anything that can change.
    fn props(&mut self, el: &'a Element, snippets: &[&'a SnippetBlock], out: &mut Code) {
        let src = self.src;
        let mut parts: Vec<Code> = Vec::new();
        let mut cur = Code::default();
        for attr in &el.attrs {
            match &attr.kind {
                AttrKind::Spread(sp) => {
                    if !cur.text.is_empty() {
                        parts.push(object(std::mem::take(&mut cur)));
                    }
                    let mut t = Code::default();
                    t.s("() => (").src(src, *sp).s(")");
                    parts.push(t);
                }
                AttrKind::Shorthand(sp) => {
                    cur.s("get ").s(&key(sp.of(src))).s("() { return ").src(src, *sp).s(" }, ");
                }
                AttrKind::Named { name, value, .. } => {
                    if let Some(p) = name.strip_prefix("bind:") {
                        let AttrValue::Expr(sp) = value else {
                            self.err("W0312", "`bind` needs a variable", attr.span, Some("Write `bind:open={show}`."));
                            continue;
                        };
                        let k = key(p);
                        cur.s("get ").s(&k).s("() { return ").src(src, *sp).s(" }, ");
                        cur.s("set ").s(&k).s("($$v) { ").src(src, *sp).s(" = $$v }, ");
                    } else if name == "bind" || name == "ref" {
                        self.err(
                            "W0314",
                            format!("`{name}` on a component needs a prop name"),
                            attr.span,
                            Some("Write `bind:value={x}`."),
                        );
                    } else {
                        let k = key(name);
                        match value {
                            AttrValue::Expr(sp) => {
                                let kind = classify(sp.of(src));
                                if is_event(name) && kind == Kind::Action {
                                    cur.s(&k).s(": (event) => { ").src(src, *sp).s("; }, ");
                                } else if matches!(kind, Kind::Literal | Kind::Function)
                                    || (kind == Kind::Ident && !self.is_reactive(sp.of(src)))
                                {
                                    cur.s(&k).s(": ").src(src, *sp).s(", ");
                                } else {
                                    cur.s("get ").s(&k).s("() { return (").src(src, *sp).s(") }, ");
                                }
                            }
                            AttrValue::Parts(_) => {
                                cur.s("get ").s(&k).s("() { return ");
                                self.value(value, &mut cur);
                                cur.s(" }, ");
                            }
                            _ => {
                                cur.s(&k).s(": ");
                                self.value(value, &mut cur);
                                cur.s(", ");
                            }
                        }
                    }
                }
            }
        }
        for s in snippets {
            cur.s(&key(s.name.of(src))).s(": ").src(src, s.name).s(", ");
        }
        let mut head = Code::default();
        head.s("()");
        if let Some(f) = self.arrow(&el.children, Ns::Html, head, false) {
            cur.s("children: ").append(f).s(", ");
        }
        if !cur.text.is_empty() || parts.is_empty() {
            parts.push(object(cur));
        }
        if parts.len() == 1 && !parts[0].text.starts_with("()") {
            out.append(parts.pop().unwrap());
            return;
        }
        out.s("$.merge(");
        for (i, p) in parts.into_iter().enumerate() {
            if i > 0 {
                out.s(", ");
            }
            out.append(p);
        }
        out.s(")");
    }
}

/// `onkeydown.enter` → `keydown`.
fn event_name(attr: &str) -> String {
    attr[2..].split('.').next().unwrap_or("").to_ascii_lowercase()
}

fn object(c: Code) -> Code {
    let mut o = Code::default();
    o.s("{ ").append(c).s("}");
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace() {
        assert_eq!(collapse("\n  Hello\n  world  \n"), " Hello world ");
        assert_eq!(collapse("x"), "x");
    }

    #[test]
    fn entities() {
        assert_eq!(decode("a &amp; b &lt;&#65;&#x42;&nbsp;&bogus; &"), "a & b <AB\u{a0}&bogus; &");
    }

    #[test]
    fn calls() {
        let s = "row?.(a, f(b, c))";
        let (callee, args) = split_call(s.as_bytes(), 0, s.len()).unwrap();
        assert_eq!(callee.of(s), "row");
        assert_eq!(args.iter().map(|a| a.of(s)).collect::<Vec<_>>(), ["a", "f(b, c)"]);
        assert!(split_call(b"row", 0, 3).is_none());
    }

    #[test]
    fn expression_kinds() {
        assert_eq!(classify("save"), Kind::Ident);
        assert_eq!(classify("cart.add"), Kind::Member);
        assert_eq!(classify("() => n++"), Kind::Function);
        assert_eq!(classify("n++"), Kind::Action);
        assert_eq!(classify("onsave?.(todo)"), Kind::Action);
        assert_eq!(classify("'x'"), Kind::Literal);
        assert_eq!(classify("a + b"), Kind::Other);
    }
}
