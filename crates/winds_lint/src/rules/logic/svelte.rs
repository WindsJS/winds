//! Svelte's runes and Svelte 4's reactivity: `$state` becomes `state`, `$derived` becomes
//! `derived`, `$effect` becomes `effect`, and `$props()` and `export let` become `prop` lines.
//! `$: x = …` becomes `derived` and any other `$:` statement an `effect`. In a Svelte 4 file,
//! one with `export let` or `$:`, a top-level `let` is reactive, so it becomes `state`.

use oxc::ast::ast::*;
use oxc::span::GetSpan;
use winds_syntax::{Edit, Span};

use super::{
    Code, called, callee, declared_call, edit, effect, member, members, prop_lines, text, type_of, unused_imports,
    value,
};
use crate::rules::Lint;

const HELP: &str =
    "Winds needs no runes: `prop title`, `state count = 0`, `derived double = count * 2`, `effect { … }`.";

pub fn run(l: &mut Lint, code: &Code, body: &[Statement]) {
    let src = l.src;
    let svelte4 = body.iter().any(|s| match s {
        Statement::ExportDeclaration(e) => {
            matches!(&e.declaration, Declaration::VariableDeclaration(d) if d.kind == VariableDeclarationKind::Let)
        }
        Statement::LabeledStatement(s) => s.label.name == "$",
        _ => false,
    });
    for stmt in body {
        let mut fix = Vec::new();
        let (span, what) = if let Some((d, decl, call)) = declared_call(stmt)
            && let Some(rune) = callee(call).filter(|n| n.starts_with('$'))
        {
            let id = match &decl.id {
                BindingPattern::BindingIdentifier(id) => Some(id.name.as_str()),
                _ => None,
            };
            let ty = type_of(src, decl, call);
            match (rune.as_str(), id) {
                ("$state" | "$state.raw", Some(id)) => value(d, call, &format!("state {id}{ty} = "), false, &mut fix),
                ("$derived", Some(id)) => value(d, call, &format!("derived {id}{ty} = "), false, &mut fix),
                ("$derived.by", Some(id)) => value(d, call, &format!("derived {id}{ty} = "), true, &mut fix),
                ("$props", None) => props(src, body, d, decl, &mut fix),
                _ => continue,
            }
            (d.span, format!("`{rune}`"))
        } else if let Some(call) = called(stmt) {
            let Some(rune) = callee(call).filter(|n| n == "$effect" || n == "$effect.pre") else { continue };
            if let Some(f) = call.arguments.first().and_then(Argument::as_expression) {
                effect(stmt.span(), call, f, false, &mut fix);
            }
            (stmt.span(), format!("`{rune}`"))
        } else if let Statement::ExportDeclaration(e) = stmt {
            let Declaration::VariableDeclaration(d) = &e.declaration else { continue };
            let [decl] = d.declarations.as_slice() else { continue };
            if d.kind != VariableDeclarationKind::Let {
                continue;
            }
            if let BindingPattern::BindingIdentifier(id) = &decl.id {
                fix.push(edit(e.span.start as usize, id.span.start as usize, "prop "));
            }
            (e.span, "`export let`".to_string())
        } else if let Statement::LabeledStatement(s) = stmt {
            if s.label.name != "$" {
                continue;
            }
            reactive(body, s, &mut fix);
            (s.span, "`$:`".to_string())
        } else if let Statement::VariableDeclaration(d) = stmt
            && svelte4
            && d.kind == VariableDeclarationKind::Let
            && let [decl] = d.declarations.as_slice()
            && matches!(decl.id, BindingPattern::BindingIdentifier(_))
        {
            fix.push(edit(d.span.start as usize, d.span.start as usize + 3, "state"));
            (d.span, "reactive `let`".to_string())
        } else {
            continue;
        };
        let message = format!("Winds has no {what}");
        l.report("W0413", Span::new(span.start as usize, span.end as usize), message, HELP, fix);
    }
    unused_imports(l, code, body, "svelte", "W0413");
}

/// `let { title, count = 0 }: Props = $props()` as `prop title: string` and `prop count: number = 0`.
fn props(src: &str, body: &[Statement], d: &VariableDeclaration, decl: &VariableDeclarator, fix: &mut Vec<Edit>) {
    let BindingPattern::ObjectPattern(pattern) = &decl.id else { return };
    let ty = decl.type_annotation.as_ref().map(|t| &t.type_annotation);
    let types = ty.and_then(|t| members(body, t));
    let mut lines = Vec::new();
    for p in &pattern.properties {
        let Some(name) = p.key.static_name().and_then(|n| n.as_str().map(str::to_string)).filter(|_| p.shorthand)
        else {
            return;
        };
        let mut default = match &p.value {
            BindingPattern::AssignmentPattern(a) => Some(&a.right),
            _ => None,
        };
        // `$bindable(x)` marks a prop a parent may bind; every Winds prop can be bound.
        let mut optional = false;
        if let Some(Expression::CallExpression(c)) = default
            && callee(c).as_deref() == Some("$bindable")
        {
            default = c.arguments.first().and_then(Argument::as_expression);
            optional = default.is_none();
        }
        let member = types.and_then(|ms| ms.iter().filter_map(|m| member(src, m)).find(|m| m.0 == name));
        let ty = match (&member, ty) {
            (Some((_, _, t)), _) => t.map(str::to_string),
            (None, Some(t)) => Some(format!("{}['{name}']", text(src, t.span()))),
            (None, None) => None,
        };
        optional |= member.is_some_and(|m| m.1);
        lines.push((name, optional, ty, default.map(|e| text(src, e.span()).to_string())));
    }
    if let Some(rest) = &pattern.rest {
        lines.push((format!("...{}", text(src, rest.argument.span())), false, None, None));
    }
    fix.push(edit(d.span.start as usize, d.span.end as usize, prop_lines(&lines)));
}

/// `$: total = a + b` as `derived total = a + b` when nothing else declares `total`; any other `$:` as an effect.
fn reactive(body: &[Statement], s: &LabeledStatement, fix: &mut Vec<Edit>) {
    let (start, inner) = (s.span.start as usize, s.body.span());
    if let Statement::ExpressionStatement(e) = &s.body
        && let Expression::AssignmentExpression(a) = &e.expression
        && a.operator == AssignmentOperator::Assign
        && let AssignmentTarget::AssignmentTargetIdentifier(id) = &a.left
        && !declares(body, &id.name)
    {
        fix.push(edit(start, inner.start as usize, "derived "));
        return;
    }
    if matches!(s.body, Statement::BlockStatement(_)) {
        fix.push(edit(start, inner.start as usize, "effect "));
    } else {
        fix.push(edit(start, inner.start as usize, "effect { "));
        fix.push(edit(inner.end as usize, inner.end as usize, " }"));
    }
}

fn declares(body: &[Statement], name: &str) -> bool {
    body.iter().any(|s| match s {
        Statement::VariableDeclaration(d) => {
            d.declarations.iter().any(|d| matches!(&d.id, BindingPattern::BindingIdentifier(id) if id.name == name))
        }
        _ => false,
    })
}
