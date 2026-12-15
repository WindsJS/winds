//! Parse #1: the logic alone, whose offsets are source offsets. It finds the
//! statements that move to module level and the names that become signals.

use std::collections::{HashMap, HashSet};

use oxc::allocator::Allocator;
use oxc::ast::ast::{Declaration, ImportDeclarationSpecifier, Statement};
use oxc::parser::{ParseOptions, Parser};
use oxc::span::GetSpan;
use winds_syntax::{DeclKind, Diagnostic, Logic, Span};

use crate::diagnostics::{error, from_oxc};

pub struct Analysis {
    /// Imports and exports: they move to module level.
    pub hoisted: Vec<oxc::span::Span>,
    /// Top-level `state`, `derived` and `prop` names.
    pub reactive: HashSet<String>,
    /// Every top-level name, and whether it is a `state`: the members of a store.
    pub members: Vec<(String, bool)>,
    /// Names imported from another framework's files, and that framework.
    pub foreign: HashMap<String, &'static str>,
}

/// The framework whose components a file holds, by the extension in its import path.
pub fn framework(path: &str) -> Option<&'static str> {
    let ends = |e: &[&str]| e.iter().any(|e| path.ends_with(e));
    if ends(&[".svelte", ".svelte.js", ".svelte.ts"]) {
        Some("svelte")
    } else if ends(&[".vue"]) {
        Some("vue")
    } else if ends(&[".jsx", ".tsx"]) {
        Some("react")
    } else if ends(&[".tsrx"]) {
        Some("ripple")
    } else {
        None
    }
}

/// `None` when the logic does not parse; its errors are then in `diags`.
pub fn analyze(logic: &Logic, diags: &mut Vec<Diagnostic>) -> Option<Analysis> {
    let alloc = Allocator::default();
    let options = ParseOptions { allow_return_outside_function: true, ..ParseOptions::default() };
    let parsed = Parser::new(&alloc, &logic.code, crate::ts()).with_options(options).parse();
    if !parsed.diagnostics.is_empty() {
        diags.extend(parsed.diagnostics.iter().map(|d| from_oxc(d, |p| p)));
        return None;
    }
    let top: HashMap<u32, DeclKind> =
        logic.decls.iter().filter(|d| d.top_level).map(|d| (d.span.start, d.kind)).collect();
    let mut reactive = HashSet::new();
    let mut hoisted = Vec::new();
    let mut members = Vec::new();
    let mut foreign = HashMap::new();
    for stmt in &parsed.program.body {
        let decl = match stmt {
            Statement::ImportDeclaration(d) => {
                if let Some(f) = d.source.value.as_str().and_then(framework) {
                    for s in d.specifiers.iter().flatten() {
                        if !matches!(s, ImportDeclarationSpecifier::ImportNamespaceSpecifier(_)) {
                            foreign.insert(s.local().name.to_string(), f);
                        }
                    }
                }
                hoisted.push(stmt.span());
                continue;
            }
            Statement::ExportNamedDeclaration(_)
            | Statement::ExportFromDeclaration(_)
            | Statement::ExportAllDeclaration(_) => {
                hoisted.push(stmt.span());
                continue;
            }
            // `export const x = 1` stays at module level, and a store still shows `x`.
            Statement::ExportDeclaration(e) => {
                hoisted.push(stmt.span());
                &e.declaration
            }
            Statement::ExportDefaultDeclaration(d) => {
                diags.push(error(
                    "W0306",
                    "A `.winds` file cannot have `export default`",
                    Span { start: d.span.start, end: d.span.end },
                    "The file itself is the default export: its component or its store.",
                ));
                continue;
            }
            _ => match stmt.as_declaration() {
                Some(d) => d,
                None => continue,
            },
        };
        match decl {
            Declaration::VariableDeclaration(v) if !v.declare => {
                let kind = top.get(&v.span.start);
                let signal =
                    matches!(kind, Some(DeclKind::State | DeclKind::Derived | DeclKind::Prop { rest: false, .. }));
                for d in &v.declarations {
                    for id in d.id.get_binding_identifiers() {
                        if signal {
                            reactive.insert(id.name.to_string());
                        }
                        members.push((id.name.to_string(), kind == Some(&DeclKind::State)));
                    }
                }
            }
            // An overload signature has no body; its implementation adds the name.
            Declaration::FunctionDeclaration(f) if !f.declare && f.body.is_some() => {
                members.extend(f.id.iter().map(|id| (id.name.to_string(), false)));
            }
            Declaration::ClassDeclaration(c) if !c.declare => {
                members.extend(c.id.iter().map(|id| (id.name.to_string(), false)));
            }
            _ => {}
        }
    }
    Some(Analysis { hoisted, reactive, members, foreign })
}
