//! React hooks: `useState` becomes `state` and its setter an assignment, `useMemo` becomes
//! `derived`, `useEffect` becomes `effect`, `useRef` a plain variable, and `useCallback` goes.

use oxc::ast::ast::*;
use oxc::span::GetSpan;
use winds_syntax::{Edit, Span};

use super::{Code, called, callee, declared_call, edit, effect, type_of, unused_imports, value};
use crate::rules::Lint;

const HELP: &str = "Winds has no hooks: `state count = 0` and `count++`, `derived double = count * 2`, `effect { … }`.";
const HOOKS: [&str; 6] = ["useState", "useMemo", "useCallback", "useEffect", "useLayoutEffect", "useRef"];

pub fn run(l: &mut Lint, code: &Code, body: &[Statement]) {
    let src = l.src;
    for stmt in body {
        let mut fix = Vec::new();
        let (span, hook) = if let Some((d, decl, call)) = declared_call(stmt) {
            let Some(hook) = callee(call).filter(|h| HOOKS.contains(&h.as_str())) else { continue };
            match hook.as_str() {
                "useState" => state(code, d, decl, call, &mut fix),
                "useMemo" => memo(src, d, decl, call, &mut fix),
                "useRef" => reference(code, d, decl, call, &mut fix),
                _ => {
                    if let Some(f) = call.arguments.first().and_then(Argument::as_expression) {
                        fix.push(edit(call.span.start as usize, f.span().start as usize, ""));
                        fix.push(edit(f.span().end as usize, call.span.end as usize, ""));
                    }
                }
            }
            (d.span, hook)
        } else if let Some(call) = called(stmt) {
            let Some(hook) = callee(call).filter(|h| h == "useEffect" || h == "useLayoutEffect") else { continue };
            let once = matches!(call.arguments.get(1), Some(Argument::ArrayExpression(a)) if a.elements.is_empty());
            if let Some(f) = call.arguments.first().and_then(Argument::as_expression) {
                effect(stmt.span(), call, f, once, &mut fix);
            }
            (stmt.span(), hook)
        } else {
            continue;
        };
        let message = format!("Winds has no `{hook}`");
        l.report("W0411", Span::new(span.start as usize, span.end as usize), message, HELP, fix);
    }
    unused_imports(l, code, body, "react", "W0411");
}

/// `const [count, setCount] = useState(0)` as `state count = 0`, with each `setCount(x)` as `count = x`.
fn state(code: &Code, d: &VariableDeclaration, decl: &VariableDeclarator, call: &CallExpression, fix: &mut Vec<Edit>) {
    let BindingPattern::ArrayPattern(pair) = &decl.id else { return };
    let names: Vec<&str> = pair
        .elements
        .iter()
        .map_while(|e| match e {
            Some(BindingPattern::BindingIdentifier(id)) => Some(id.name.as_str()),
            _ => None,
        })
        .collect();
    if names.is_empty() || names.len() != pair.elements.len() || names.len() > 2 || pair.rest.is_some() {
        return;
    }
    let head = format!("state {}{} = ", names[0], type_of(code.src, decl, call));
    value(d, call, &head, true, fix);
    if let Some(setter) = names.get(1) {
        code.setter(setter, names[0], fix);
    }
}

/// `const double = useMemo(() => count * 2, [count])` as `derived double = count * 2`.
fn memo(src: &str, d: &VariableDeclaration, decl: &VariableDeclarator, call: &CallExpression, fix: &mut Vec<Edit>) {
    let BindingPattern::BindingIdentifier(id) = &decl.id else { return };
    let Some(f) = call.arguments.first().and_then(Argument::as_expression) else { return };
    let head = format!("derived {}{} = ", id.name, type_of(src, decl, call));
    let (start, end) = (d.span.start as usize, call.span.end as usize);
    match super::body_of(f) {
        Some((body, true)) => {
            fix.push(edit(start, body.start as usize, head));
            fix.push(edit(body.end as usize, end, ""));
        }
        _ => {
            fix.push(edit(start, f.span().start as usize, format!("{head}(")));
            fix.push(edit(f.span().end as usize, end, ")()"));
        }
    }
}

/// `const input = useRef(null)` as `let input = null`, with each `input.current` as `input`.
fn reference(
    code: &Code,
    d: &VariableDeclaration,
    decl: &VariableDeclarator,
    call: &CallExpression,
    fix: &mut Vec<Edit>,
) {
    let BindingPattern::BindingIdentifier(id) = &decl.id else { return };
    let mut ty = type_of(code.src, decl, call);
    let null = matches!(call.arguments.first(), Some(Argument::NullLiteral(_)));
    if null && !ty.is_empty() {
        ty.push_str(" | null");
    }
    value(d, call, &format!("let {}{ty} = ", id.name), false, fix);
    code.unwrap(&id.name, "current", fix);
}
