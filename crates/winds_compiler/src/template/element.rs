//! One element's attributes: dynamic values, `bind`, `ref`, and its dynamic text.

use winds_syntax::{Attr, AttrKind, AttrValue, Element, Part};

use super::Gen;
use super::code::{Code, js_str, tpl_escape};
use super::events::{event_name, is_event};
use super::expr::{Kind, classify};
use super::html::decode;
use super::tree::P;

pub(super) fn is_dynamic(v: &AttrValue) -> bool {
    matches!(v, AttrValue::Expr(_) | AttrValue::Parts(_))
}

/// Attributes that the template cannot hold.
pub(super) fn is_directive(name: &str) -> bool {
    is_event(name) || name == "bind" || name == "ref" || name.starts_with("bind:")
}

impl<'a> Gen<'a> {
    pub(super) fn element(&mut self, el: &'a Element, var: &str, a: &mut Code, c: &mut Code) {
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

    pub(super) fn value(&self, v: &AttrValue, code: &mut Code) {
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

    pub(super) fn dyn_text(&mut self, parts: &[P], var: &str, a: &mut Code) {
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
}
