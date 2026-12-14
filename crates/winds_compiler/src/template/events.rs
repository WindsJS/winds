//! Event handlers: modifiers, delegation to one listener on the document, the
//! listeners of `<window>` and `<document>`, and the content of `<head>`.

use winds_syntax::{Attr, AttrKind, AttrValue, Element};

use super::Gen;
use super::code::{Code, js_str};
use super::expr::{Kind, classify};
use super::tree::Ns;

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

pub(super) fn is_event(name: &str) -> bool {
    name.len() > 2 && name.starts_with("on") && name.as_bytes()[2].is_ascii_alphabetic()
}

/// `onkeydown.enter` → `keydown`.
pub(super) fn event_name(attr: &str) -> String {
    attr[2..].split('.').next().unwrap_or("").to_ascii_lowercase()
}

impl<'a> Gen<'a> {
    pub(super) fn targets(&mut self, targets: &[&'a Element], a: &mut Code) {
        for el in targets {
            if el.name == "head" {
                let mut head = Code::default();
                head.s("()");
                // The component's styles reach nothing in <head>, so its elements get no scope class.
                let class = self.class.take();
                let f = self.arrow(&el.children, Ns::Html, head, true);
                self.class = class;
                if let Some(f) = f {
                    a.s("$.head(").append(f).s(");\n");
                }
                continue;
            }
            // The server attaches no listeners, but still reports their errors.
            let mut skipped = Code::default();
            let out = if self.ssr { &mut skipped } else { &mut *a };
            for attr in &el.attrs {
                match &attr.kind {
                    AttrKind::Named { name, value, .. } if is_event(name) => {
                        self.event(&el.name, attr, name, value, false, out);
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

    /// `target` is an element variable, or `window`/`document` for their special elements.
    pub(super) fn event(
        &mut self,
        target: &str,
        attr: &Attr,
        name: &str,
        value: &AttrValue,
        delegate: bool,
        code: &mut Code,
    ) {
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
}
