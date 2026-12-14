//! Parse #1: the logic alone, whose offsets are source offsets. It finds the
//! statements that move to module level and the names that become signals.

use std::collections::{HashMap, HashSet};

use oxc::allocator::Allocator;
use oxc::ast::ast::Statement;
use oxc::parser::{ParseOptions, Parser};
use oxc::span::GetSpan;
use winds_syntax::{DeclKind, Diagnostic, Logic, Span};

use crate::diagnostics::{error, from_oxc};

pub struct Analysis {
    /// Imports and exports: they move to module level.
    pub hoisted: Vec<oxc::span::Span>,
    /// Top-level `state`, `derived` and `prop` names.
    pub reactive: HashSet<String>,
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
    for stmt in &parsed.program.body {
        match stmt {
            Statement::ImportDeclaration(_)
            | Statement::ExportNamedDeclaration(_)
            | Statement::ExportAllDeclaration(_) => hoisted.push(stmt.span()),
            Statement::ExportDefaultDeclaration(d) => diags.push(error(
                "W0306",
                "A component cannot have `export default`",
                Span { start: d.span.start, end: d.span.end },
                "The file itself is the default export.",
            )),
            Statement::VariableDeclaration(v) => {
                if let Some(DeclKind::State | DeclKind::Derived | DeclKind::Prop { rest: false, .. }) =
                    top.get(&v.span.start)
                {
                    for d in &v.declarations {
                        reactive.extend(d.id.get_binding_identifiers().iter().map(|id| id.name.to_string()));
                    }
                }
            }
            _ => {}
        }
    }
    Some(Analysis { hoisted, reactive })
}
