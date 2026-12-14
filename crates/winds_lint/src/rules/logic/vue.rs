//! Vue's reactivity: `ref` and `reactive` become `state` and `.value` goes, `computed` becomes
//! `derived`, `watchEffect` becomes `effect`, and `defineProps<{…}>()` becomes `prop` lines.

use oxc::ast::ast::*;
use oxc::span::GetSpan;
use winds_syntax::{Edit, Span};

use super::{
    Code, body_of, called, callee, declared_call, edit, effect, member, members, prop_lines, text, type_of,
    unused_imports, value,
};
use crate::rules::Lint;

const HELP: &str = "Winds tracks plain variables: `state count = 0`, `derived double = count * 2`, `effect { … }`.";
const API: [&str; 9] = [
    "ref",
    "shallowRef",
    "reactive",
    "shallowReactive",
    "computed",
    "watchEffect",
    "watch",
    "defineProps",
    "withDefaults",
];

pub fn run(l: &mut Lint, code: &Code, body: &[Statement]) {
    let src = l.src;
    for stmt in body {
        let mut fix = Vec::new();
        let (span, name) = if let Some((d, decl, call)) = declared_call(stmt) {
            let Some(name) = callee(call).filter(|n| API.contains(&n.as_str()) && !shadowed(body, n)) else { continue };
            let id = match &decl.id {
                BindingPattern::BindingIdentifier(id) => Some(id.name.as_str()),
                _ => None,
            };
            match (name.as_str(), id) {
                ("ref" | "shallowRef" | "reactive" | "shallowReactive", Some(id)) => {
                    value(d, call, &format!("state {id}{} = ", type_of(src, decl, call)), false, &mut fix);
                    if name.ends_with("ef") {
                        code.unwrap(id, "value", &mut fix);
                    }
                }
                ("computed", Some(id)) => {
                    let head = format!("derived {id}{} = ", type_of(src, decl, call));
                    let f = call.arguments.first().and_then(Argument::as_expression);
                    match f.and_then(body_of) {
                        Some((b, true)) => {
                            fix.push(edit(d.span.start as usize, b.start as usize, head));
                            fix.push(edit(b.end as usize, call.span.end as usize, ""));
                        }
                        Some(_) => value(d, call, &head, true, &mut fix),
                        None => {}
                    }
                    code.unwrap(id, "value", &mut fix);
                }
                ("defineProps" | "withDefaults", _) => {
                    if props(src, body, call, &mut fix, d.span)
                        && let Some(id) = id
                    {
                        code.unprefix(id, &mut fix);
                    }
                }
                _ => {}
            }
            (d.span, name)
        } else if let Some(call) = called(stmt) {
            let Some(name) = callee(call).filter(|n| API.contains(&n.as_str()) && !shadowed(body, n)) else { continue };
            match name.as_str() {
                "watchEffect" => {
                    if let Some(f) = call.arguments.first().and_then(Argument::as_expression) {
                        effect(stmt.span(), call, f, false, &mut fix);
                    }
                }
                "defineProps" | "withDefaults" => {
                    props(src, body, call, &mut fix, stmt.span());
                }
                "watch" => {}
                _ => continue,
            }
            (stmt.span(), name)
        } else {
            continue;
        };
        let message = format!("Winds has no `{name}`");
        l.report("W0412", Span::new(span.start as usize, span.end as usize), message, HELP, fix);
    }
    unused_imports(l, code, body, "vue", "W0412");
}

/// `defineProps<{ title: string }>()`, maybe inside `withDefaults(…, { … })`, as `prop` lines.
fn props(src: &str, body: &[Statement], call: &CallExpression, fix: &mut Vec<Edit>, stmt: oxc::span::Span) -> bool {
    let (define, defaults) = match callee(call).as_deref() {
        Some("withDefaults") => match call.arguments.as_slice() {
            [Argument::CallExpression(c), Argument::ObjectExpression(o)] => (&**c, Some(&**o)),
            _ => return false,
        },
        _ => (call, None),
    };
    let Some(ty) = define.type_arguments.as_ref().and_then(|t| t.params.first()) else { return false };
    let Some(members) = members(body, ty) else { return false };
    let default = |name: &str| {
        defaults?.properties.iter().find_map(|p| match p {
            ObjectPropertyKind::ObjectProperty(p) if p.key.static_name().is_some_and(|n| n.as_str() == Some(name)) => {
                Some(text(src, p.value.span()).to_string())
            }
            _ => None,
        })
    };
    let mut lines = Vec::new();
    for m in members {
        let Some((name, optional, ty)) = member(src, m) else { return false };
        let value = default(&name);
        lines.push((name, optional, ty.map(str::to_string), value));
    }
    fix.push(edit(stmt.start as usize, stmt.end as usize, prop_lines(&lines)));
    true
}

/// A name the file declares or imports from somewhere other than Vue, so it is not Vue's.
fn shadowed(body: &[Statement], name: &str) -> bool {
    body.iter().any(|s| match s {
        Statement::ImportDeclaration(i) => {
            i.source.value != "vue" && i.specifiers.iter().flatten().any(|s| s.local().name == name)
        }
        Statement::FunctionDeclaration(f) => f.id.as_ref().is_some_and(|id| id.name == name),
        Statement::VariableDeclaration(d) => {
            d.declarations.iter().any(|d| matches!(&d.id, BindingPattern::BindingIdentifier(id) if id.name == name))
        }
        _ => false,
    })
}
