//! Server rendering: a fragment's nodes as one string expression. Blocks, components and
//! slots sit between `<!--[-->` and `<!--]-->`, so hydration can step over what they rendered.

use winds_syntax::{AttrKind, AttrValue, Element};

use super::Gen;
use super::code::{Code, js_str};
use super::element::{is_directive, is_dynamic};
use super::html::is_void;
use super::tree::{K, Ns, P, TN};

/// A string expression: literal HTML and expressions joined with `+`.
#[derive(Default)]
struct Html {
    code: Code,
    lit: String,
}

impl Html {
    fn lit(&mut self, s: &str) {
        self.lit.push_str(s);
    }

    fn join(&mut self) {
        if !self.code.text.is_empty() {
            self.code.s(" + ");
        }
    }

    fn flush(&mut self) {
        if !self.lit.is_empty() {
            self.join();
            let lit = std::mem::take(&mut self.lit);
            self.code.s(&js_str(&lit));
        }
    }

    /// An empty expression is code an error left out, and adds nothing.
    fn expr(&mut self, c: Code) {
        if !c.text.is_empty() {
            self.flush();
            self.join();
            self.code.append(c);
        }
    }

    /// What a block, component or slot rendered, between hydration markers.
    fn range(&mut self, c: Code) {
        self.lit("<!--[-->");
        self.expr(c);
        self.lit("<!--]-->");
    }

    fn finish(mut self) -> Code {
        self.flush();
        if self.code.text.is_empty() {
            self.code.s("''");
        }
        self.code
    }
}

impl<'a> Gen<'a> {
    /// `return <html>;` for a fragment's nodes.
    pub(super) fn ssr_fragment(&mut self, items: &[TN<'a>], ns: Ns, code: &mut Code) {
        let mut h = Html::default();
        self.ssr_items(items, ns, &mut h);
        code.s("return ").append(h.finish()).s(";\n");
    }

    fn ssr_items(&mut self, items: &[TN<'a>], ns: Ns, h: &mut Html) {
        for it in items {
            let mut c = Code::default();
            match &it.kind {
                K::El { el, kids, ns } => self.ssr_element(el, kids, *ns, h),
                K::Text(parts) => {
                    for p in parts {
                        match p {
                            P::Text(t) => h.lit(t),
                            P::Expr(e) => {
                                c.s("$.t(").src(self.src, *e).s(")");
                                h.expr(std::mem::take(&mut c));
                            }
                        }
                    }
                }
                K::Sep => h.lit("<!---->"),
                K::Anchor(node) => {
                    self.block(node, "", ns, &mut c);
                    h.range(c);
                }
                K::Comp(el) => {
                    self.component_call(el, "", &mut c);
                    h.range(c);
                }
                K::Slot(el) => {
                    self.slot(el, "", ns, &mut c);
                    h.range(c);
                }
            }
        }
    }

    fn ssr_element(&mut self, el: &'a Element, kids: &[TN<'a>], ns: Ns, h: &mut Html) {
        // The DOM code reports the attribute errors; the server needs only its checks.
        let (mut checked_a, mut checked_c) = (Code::default(), Code::default());
        self.element(el, "", &mut checked_a, &mut checked_c);
        let mut content = None;
        if el.attrs.iter().any(|a| matches!(a.kind, AttrKind::Spread(_))) {
            // One object keeps the client's order, where a later attribute wins.
            h.lit("<");
            h.lit(&el.name);
            let mut o = Code::default();
            o.s("$.spread({ ");
            for attr in &el.attrs {
                match &attr.kind {
                    AttrKind::Spread(sp) => {
                        o.s("...(").src(self.src, *sp).s("), ");
                    }
                    AttrKind::Shorthand(sp) => {
                        o.s(&js_str(sp.of(self.src))).s(": (").src(self.src, *sp).s("), ");
                    }
                    AttrKind::Named { name, value, .. } if !is_directive(name) => {
                        o.s(&js_str(name)).s(": ");
                        self.value(value, &mut o);
                        o.s(", ");
                    }
                    AttrKind::Named { .. } => {}
                }
            }
            o.s("}").s(&self.class_arg()).s(")");
            h.expr(o);
        } else {
            let mut open = String::new();
            self.open_tag(el, &mut open);
            h.lit(&open);
            for attr in &el.attrs {
                match &attr.kind {
                    AttrKind::Shorthand(sp) => {
                        self.ssr_attr(el, sp.of(self.src), &AttrValue::Expr(*sp), h, &mut content);
                    }
                    AttrKind::Named { name, value, .. } if !is_directive(name) && is_dynamic(value) => {
                        self.ssr_attr(el, name, value, h, &mut content);
                    }
                    _ => {}
                }
            }
        }
        for attr in &el.attrs {
            let AttrKind::Named { name, value, .. } = &attr.kind else { continue };
            match name.as_str() {
                "bind" | "bind:value" | "bind:checked" | "bind:group" => self.ssr_bind(el, value, h, &mut content),
                "bind:this" => {}
                _ => {
                    if let Some(p) = name.strip_prefix("bind:") {
                        self.ssr_attr(el, p, value, h, &mut content);
                    }
                }
            }
        }
        h.lit(">");
        if is_void(&el.name) {
            return;
        }
        match content {
            Some(c) => h.expr(c),
            None => self.ssr_items(kids, ns, h),
        }
        h.lit("</");
        h.lit(&el.name);
        h.lit(">");
    }

    /// A dynamic attribute, or a property that the server prints as the element's content.
    fn ssr_attr(&mut self, el: &Element, name: &str, value: &AttrValue, h: &mut Html, content: &mut Option<Code>) {
        let mut c = Code::default();
        match (name, el.name.as_str()) {
            ("class", _) => {
                c.s("$.cls(");
                self.value(value, &mut c);
                c.s(&self.class_arg()).s(")");
            }
            ("style", _) => {
                c.s("$.style(");
                self.value(value, &mut c);
                c.s(")");
            }
            ("innerHTML", _) => {
                c.s("$.s(");
                self.value(value, &mut c);
                *content = Some(std::mem::take(c.s(")")));
                return;
            }
            ("textContent" | "innerText", _) | ("value", "textarea") => {
                c.s("$.t(");
                self.value(value, &mut c);
                *content = Some(std::mem::take(c.s(")")));
                return;
            }
            // shortcut: a `<select>` shows its first option until hydration, render `selected` on options when it matters
            ("value", "select") => return,
            _ => {
                c.s("$.attr(").s(&js_str(name)).s(", ");
                self.value(value, &mut c);
                c.s(")");
            }
        }
        h.expr(c);
    }

    /// `bind={x}` as the state the server sends: the value, the checked box or the text.
    fn ssr_bind(&mut self, el: &Element, value: &AttrValue, h: &mut Html, content: &mut Option<Code>) {
        let AttrValue::Expr(sp) = value else { return };
        let mut c = Code::default();
        match el.name.as_str() {
            "textarea" => {
                c.s("$.t(").src(self.src, *sp).s(")");
                *content = Some(c);
            }
            "input" => {
                c.s("$.bound(");
                self.attr_or(el, "type", "''", &mut c);
                c.s(", ");
                self.attr_or(el, "value", "undefined", &mut c);
                c.s(", ").src(self.src, *sp).s(")");
                h.expr(c);
            }
            _ => {}
        }
    }

    fn attr_or(&self, el: &Element, name: &str, or: &str, c: &mut Code) {
        for attr in &el.attrs {
            match &attr.kind {
                AttrKind::Named { name: n, value, .. } if n == name => return self.value(value, c),
                AttrKind::Shorthand(sp) if sp.of(self.src) == name => {
                    c.s("(").src(self.src, *sp).s(")");
                    return;
                }
                _ => {}
            }
        }
        c.s(or);
    }
}
