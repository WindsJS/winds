//! Attribute habits: React's `className` and `onClick`, Vue's `:attr`, `@event` and `v-model`,
//! Angular's `[attr]`, `(event)` and `[(ngModel)]`, and Svelte's `on:event`, `class:name` and
//! `bind:this`. Classes from several attributes merge into one `class={…}`.

use winds_syntax::*;

use super::{Lint, code, quote, remove};

pub fn run(l: &mut Lint, e: &Element) {
    let html = e.name.starts_with(|c: char| c.is_ascii_lowercase());
    for a in &e.attrs {
        let AttrKind::Named { name, name_span, .. } = &a.kind else { continue };
        if html && (name == "className" || name == "htmlFor") {
            let to = if name == "className" { "class" } else { "for" };
            let help = format!("Winds uses the HTML attribute names: write `{to}`.");
            l.report("W0402", *name_span, format!("Use `{to}`, not `{name}`"), &help, vec![Edit::new(*name_span, to)]);
        } else if let Some(event) = event(name, html) {
            let fix = if name.starts_with("on") && !name.starts_with("on:") {
                vec![Edit::new(*name_span, event.clone())]
            } else {
                code(l.src, a)
                    .map(|c| vec![Edit::new(a.span, format!("{event}={{{}}}", rename(c, "$event", "event")))])
                    .unwrap_or_default()
            };
            let help = "Events are `on` plus the lowercase event name, with `.modifiers`: `onclick.prevent={save}`.";
            l.report("W0403", a.span, format!("Write `{event}={{…}}`, not `{name}`"), help, fix);
        } else if let Some(to) = binding(name) {
            let value = code(l.src, a);
            let text = match to.as_str() {
                "{...}" => value.map(|v| format!("{{...{v}}}")),
                "hidden" => value.map(|v| format!("hidden={{!({v})}}")),
                _ => value.map(|v| format!("{to}={{{v}}}")),
            };
            let shown = if to == "{...}" { "{...props}".to_string() } else { format!("{to}={{…}}") };
            let help = "Attribute values are `{expression}` or \"text\", with no prefix on the name.";
            let fix = text.map(|t| vec![Edit::new(a.span, t)]).unwrap_or_default();
            l.report("W0404", a.span, format!("Write `{shown}`, not `{name}`"), help, fix);
        } else if let Some(to) = two_way(name) {
            let fix = match code(l.src, a) {
                Some(v) if !to.contains('.') => vec![Edit::new(a.span, format!("{to}={{{v}}}"))],
                _ => Vec::new(),
            };
            let help = "`bind={x}` picks value, checked or number from the element; `bind:prop={x}` binds a prop.";
            l.report(
                "W0405",
                a.span,
                format!("Write `{}={{…}}`, not `{name}`", to.split('.').next().unwrap_or("bind")),
                help,
                fix,
            );
        } else if bad_name(name) && !is_merged_class(name) && !is_directive(name) {
            let help = "Write `name={expression}`. Styles take an object: `style={{ color: c }}`.";
            l.report("W0404", a.span, format!("`{name}` is not a Winds attribute"), help, Vec::new());
        }
    }
    classes(l, e);
}

/// `onclick.prevent` for an event habit: `onClick`, `@click.prevent`, `v-on:click`, `(click)`, `on:click|preventDefault`.
fn event(name: &str, html: bool) -> Option<String> {
    let (event, mods): (&str, Vec<&str>) = if let Some(rest) = name.strip_prefix('@').or(name.strip_prefix("v-on:")) {
        let mut parts = rest.split('.');
        (parts.next()?, parts.collect())
    } else if let Some(rest) = name.strip_prefix('(').and_then(|n| n.strip_suffix(')')) {
        let mut parts = rest.split('.');
        (parts.next()?, parts.collect())
    } else if let Some(rest) = name.strip_prefix("on:") {
        let mut parts = rest.split('|');
        let event = parts.next()?;
        let mods = parts.map(|m| match m {
            "preventDefault" => "prevent",
            "stopPropagation" => "stop",
            m => m,
        });
        (event, mods.collect())
    } else if html && name.len() > 2 && name.starts_with("on") && name.as_bytes()[2].is_ascii_uppercase() {
        let mut parts = name[2..].split('.');
        (parts.next()?, parts.collect())
    } else {
        return None;
    };
    if event.is_empty() || !event.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
        return None;
    }
    Some(format!("on{}{}", event.to_ascii_lowercase(), mods.iter().map(|m| format!(".{m}")).collect::<String>()))
}

/// The Winds attribute for a one-way binding habit: `:title`, `v-bind:title`, `[title]`, `[attr.title]`,
/// `v-show`, `v-html`, `v-text`, `v-bind`, `bind:this`. Classes and keys are left to other rules.
fn binding(name: &str) -> Option<String> {
    let to = match name {
        "v-show" => "hidden",
        "v-html" => "innerHTML",
        "v-text" => "textContent",
        "v-bind" => "{...}",
        "bind:this" => "ref",
        _ => {
            let attr =
                name.strip_prefix(':').or(name.strip_prefix("v-bind:")).map(|n| n.split('.').next().unwrap_or(n)).or(
                    name.strip_prefix('[')
                        .and_then(|n| n.strip_suffix(']'))
                        .map(|n| n.strip_prefix("attr.").unwrap_or(n)),
                )?;
            let plain = !attr.is_empty() && attr.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-');
            return (plain && attr != "class" && attr != "key").then(|| attr.to_string());
        }
    };
    Some(to.to_string())
}

/// `bind` or `bind:prop` for `v-model`, `v-model:prop` and `[(ngModel)]`. A modifier keeps its `.` so no fix is offered.
fn two_way(name: &str) -> Option<String> {
    if name == "[(ngModel)]" {
        return Some("bind".into());
    }
    if let Some(prop) = name.strip_prefix("[(").and_then(|n| n.strip_suffix(")]")) {
        return Some(format!("bind:{prop}"));
    }
    let rest = name.strip_prefix("v-model")?;
    match rest.strip_prefix(':') {
        Some(prop) => Some(format!("bind:{prop}")),
        None if rest.is_empty() || rest.starts_with('.') => Some(format!("bind{rest}")),
        None => None,
    }
}

/// A name no HTML attribute or Winds directive can have, such as `[style.color]` or `#default`.
fn bad_name(name: &str) -> bool {
    name.starts_with(['[', '(', '#', '*', ':', '@']) || name.starts_with("v-") || name.starts_with("style:")
}

fn is_merged_class(name: &str) -> bool {
    matches!(name, ":class" | "v-bind:class" | "[class]" | "[ngClass]")
        || name.starts_with("class:")
        || (name.starts_with("[class.") && name.ends_with(']'))
}

/// Handled by the directive rules.
fn is_directive(name: &str) -> bool {
    matches!(name, "v-if" | "v-else-if" | "v-else" | "v-for" | "*ngIf" | "*ngFor" | ":key" | "v-bind:key" | "[key]")
}

/// Merges `class`, `:class`, `[ngClass]`, `class:name` and `[class.name]` into one `class={…}`.
fn classes(l: &mut Lint, e: &Element) {
    let src = l.src;
    let (mut parts, mut toggles, mut all, mut habits) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for a in &e.attrs {
        let AttrKind::Named { name, value, .. } = &a.kind else { continue };
        if name == "class" {
            all.push(a);
            match value {
                AttrValue::Text(s) => parts.push(quote(s.of(src))),
                AttrValue::Expr(s) => parts.push(s.of(src).to_string()),
                AttrValue::Parts(ps) => parts.push(template(src, ps)),
                AttrValue::None => {}
            }
        } else if is_merged_class(name) {
            all.push(a);
            habits.push((a, name));
            let toggle = name.strip_prefix("class:").or(name.strip_prefix("[class.").and_then(|n| n.strip_suffix(']')));
            match (toggle, code(src, a)) {
                (Some(t), Some(v)) => toggles.push((t, v.to_string())),
                (Some(t), None) => toggles.push((t, t.to_string())),
                (None, Some(v)) => parts.push(v.to_string()),
                (None, None) => {}
            }
        }
    }
    if habits.is_empty() {
        return;
    }
    if !toggles.is_empty() {
        let key =
            |k: &str| if k.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') { k.to_string() } else { quote(k) };
        let entries: Vec<String> =
            toggles.iter().map(|(k, v)| if k == v { k.to_string() } else { format!("{}: {v}", key(k)) }).collect();
        parts.push(format!("{{ {} }}", entries.join(", ")));
    }
    let value = if parts.len() == 1 { parts.remove(0) } else { format!("[{}]", parts.join(", ")) };
    let mut fix = vec![Edit::new(all[0].span, format!("class={{{value}}}"))];
    fix.extend(all[1..].iter().map(|a| remove(e, a)));
    for (a, name) in habits {
        let help = "`class` takes a string, an array or an object: `class={['card', { active }]}`.";
        l.report("W0404", a.span, format!("Write `class={{…}}`, not `{name}`"), help, fix.clone());
    }
}

/// `"a {b}"` as a template literal.
fn template(src: &str, parts: &[Part]) -> String {
    let body: String = parts
        .iter()
        .map(|p| match p {
            Part::Text(s) => s.of(src).replace('\\', "\\\\").replace('`', "\\`").replace("${", "\\${"),
            Part::Expr(s) => format!("${{{}}}", s.of(src)),
        })
        .collect();
    format!("`{body}`")
}

/// Renames the identifier `from` where it stands alone, not as a property.
pub fn rename(code: &str, from: &str, to: &str) -> String {
    let b = code.as_bytes();
    let mut out = String::new();
    let mut at = 0;
    for (tok, s, e) in js::Lexer::new(b, 0) {
        let property = code[..s].trim_end().ends_with('.');
        if tok == js::Tok::Ident && &code[s..e] == from && !property {
            out.push_str(&code[at..s]);
            out.push_str(to);
            at = e;
        }
    }
    out.push_str(&code[at..]);
    out
}
