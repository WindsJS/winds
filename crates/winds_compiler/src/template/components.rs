//! Components: static and dynamic calls, their props object, and `<slot>`.

use winds_syntax::{AttrKind, AttrValue, Element, Node, SnippetBlock};

use super::Gen;
use super::code::{Code, js_str};
use super::events::is_event;
use super::expr::{Kind, classify, is_ident};
use super::tree::Ns;

pub(crate) fn is_component(name: &str) -> bool {
    name.as_bytes()[0].is_ascii_uppercase() || name.contains('.')
}

/// Object key: bare when it is an identifier.
fn key(name: &str) -> String {
    if is_ident(name) { name.to_string() } else { js_str(name) }
}

fn object(c: Code) -> Code {
    let mut o = Code::default();
    o.s("{ ").append(c).s("}");
    o
}

impl<'a> Gen<'a> {
    pub(super) fn slot(&mut self, el: &'a Element, var: &str, ns: Ns, b: &mut Code) {
        self.open(b, "slot", var);
        b.s("$$props.children");
        let mut head = Code::default();
        head.s("()");
        if let Some(f) = self.arrow(&el.children, ns, head, true) {
            b.s(", ").append(f);
        }
        self.close(b);
    }

    pub(super) fn component_call(&mut self, el: &'a Element, var: &str, b: &mut Code) {
        self.components.push((el.name.clone(), el.name_span));
        let foreign = self.foreign.get(&el.name).copied();
        if let Some(f) = foreign {
            // shortcut: the server sends an empty host that the browser renders into; render it on the server when a framework's SSR is wanted.
            if self.ssr {
                b.s(&js_str(&format!("<winds-{f} style=\"display:contents\"></winds-{f}>")));
                return;
            }
            self.frameworks.insert(f);
        }
        self.with_snippets(el, b, |g, snippets, b| {
            // The server calls the component in place; the DOM swaps its anchor for the nodes.
            if !g.ssr {
                b.s("$.replace(").s(var).s(", () => ");
            }
            // Another framework's component goes through its adapter, which mounts it in a host element.
            if let Some(f) = foreign {
                b.s("$$").s(f).s("(").src(g.src, el.name_span).s(")(");
            } else {
                b.src(g.src, el.name_span).s("(");
            }
            g.props(el, snippets, b);
            b.s(")");
            if !g.ssr {
                b.s(");\n");
            }
        });
    }

    pub(super) fn dynamic_component(&mut self, el: &'a Element, var: &str, b: &mut Code) {
        self.with_snippets(el, b, |g, snippets, b| {
            g.open(b, "component", var);
            b.s("() => ").src(g.src, el.name_span).s(", ");
            g.props(el, snippets, b);
            g.close(b);
        });
    }

    /// Snippets written inside a component tag are declared in a block around
    /// the call, so two components may each pass a snippet with the same name.
    /// On the server the call is an expression, so the block is a function called in place.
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
        b.s(if self.ssr { "(() => {\n" } else { "{\n" });
        for s in &snippets {
            self.snippet(s, Ns::Html, b);
        }
        if self.ssr {
            b.s("return ");
        }
        f(self, &snippets, b);
        b.s(if self.ssr { ";\n})()" } else { "}\n" });
    }

    /// The props object for a component: getters for anything that can change.
    pub(super) fn props(&mut self, el: &'a Element, snippets: &[&'a SnippetBlock], out: &mut Code) {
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
