//! Parse #2: the whole module through oxc's semantic analysis. Each reference to a
//! reactive binding becomes a signal read or write, names nobody declares become
//! auto-imports, and misuse is reported.

use std::collections::HashMap;

use oxc::allocator::Allocator;
use oxc::ast::AstKind;
use oxc::ast::ast::{BindingPattern, Expression, UnaryOperator};
use oxc::parser::Parser;
use oxc::semantic::{AstNodes, Scoping, Semantic, SemanticBuilder, SymbolId};
use oxc::span::GetSpan;
use winds_syntax::{DeclKind, Diagnostic, Span};

use crate::diagnostics::{error, from_oxc};
use crate::module::Module;
use crate::sourcemap::Seg;
use crate::template::Mark;

/// Exports of the `windsjs` package that components may use without an import.
const BUILTINS: [&str; 3] = ["untrack", "navigate", "route"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sym {
    /// `x.v`
    Value,
    /// `x.v`, read-only.
    Derived,
    /// `x()`
    Thunk,
}

/// `(offset, order, text)`: at one offset a reference suffix (0) goes before the
/// end of a wrapper (1), which goes before the start of the next one (2).
type Edit = (u32, u8, String);

/// The module with reactive references rewritten and imports added, with the chunks
/// of it copied from the module, or `None` when it does not parse. Misuse is
/// reported to `diags`.
pub fn rewrite(
    module: &Module,
    components: &[(String, Span)],
    auto_imports: &HashMap<String, String>,
    diags: &mut Vec<Diagnostic>,
) -> Option<(String, Vec<Seg>)> {
    let alloc = Allocator::default();
    let parsed = Parser::new(&alloc, &module.text, crate::ts()).parse();
    let sem = SemanticBuilder::new().with_build_nodes(true).with_check_syntax_error(true).build(&parsed.program);
    if !parsed.diagnostics.is_empty() || !sem.diagnostics.is_empty() {
        diags.extend(parsed.diagnostics.iter().chain(&sem.diagnostics).map(|d| from_oxc(d, |p| module.to_src(p))));
        return None;
    }
    let semantic = &sem.semantic;
    let (mut edits, syms) = declarations(module, semantic.nodes(), diags);
    references(module, semantic, &syms, &mut edits, diags);
    let scoping = semantic.scoping();
    if let Some(own) = scoping.symbol_ids().filter(|&s| scoping.symbol_name(s) == "$").nth(1) {
        diags.push(error(
            "W0307",
            "`$` is reserved for the Winds runtime",
            module.src_span(scoping.symbol_span(own)),
            "Pick another name.",
        ));
    }

    let mut js = imports(scoping, components, auto_imports, diags);
    edits.sort_by_key(|e| (e.0, e.1));
    let mut chunks = Vec::new();
    let mut last = 0;
    for (pos, _, s) in &edits {
        chunks.push((js.len(), last, *pos as usize - last));
        js += &module.text[last..*pos as usize];
        js += s;
        last = *pos as usize;
    }
    chunks.push((js.len(), last, module.text.len() - last));
    js += &module.text[last..];
    Some((js, chunks))
}

/// Wraps reactive declarations and effects in runtime calls, and finds the symbols
/// whose references change.
fn declarations(module: &Module, nodes: &AstNodes, diags: &mut Vec<Diagnostic>) -> (Vec<Edit>, HashMap<SymbolId, Sym>) {
    let mut edits = Vec::new();
    let mut syms = HashMap::new();
    let (mut props, mut rests) = (Vec::new(), Vec::new());
    for node in nodes.iter() {
        match node.kind() {
            AstKind::VariableDeclaration(v) => {
                let Some(&kind) = module.decls.get(&v.span.start) else { continue };
                for d in &v.declarations {
                    let BindingPattern::BindingIdentifier(id) = &d.id else {
                        diags.push(error(
                            "W0305",
                            "Reactive declarations need a plain name",
                            module.src_span(d.id.span()),
                            "Write `state user = …` and read `user.name`.",
                        ));
                        continue;
                    };
                    let name = id.name.as_str();
                    let (open, close, empty): (String, String, String) = match kind {
                        DeclKind::State => {
                            syms.insert(id.symbol_id(), Sym::Value);
                            // A literal with no type never holds an object: it skips the proxy, which a bundle without object state leaves out.
                            let plain = d.type_annotation.is_none() && d.init.as_ref().is_some_and(primitive);
                            let open = if plain { "$.cell(" } else { "$.state(" };
                            match module.hmr {
                                true => {
                                    (open.into(), format!(", '{name}')"), format!(" = $.state(undefined, '{name}')"))
                                }
                                false => (open.into(), ")".into(), " = $.state()".into()),
                            }
                        }
                        DeclKind::Derived => {
                            syms.insert(id.symbol_id(), Sym::Derived);
                            if d.init.is_none() {
                                diags.push(error(
                                    "W0302",
                                    format!("`derived {name}` needs a value"),
                                    module.src_span(d.span),
                                    "Write `derived total = price * qty`.",
                                ));
                            }
                            ("$.derived(() => (".into(), "))".into(), String::new())
                        }
                        DeclKind::Prop { rest: false, .. } => {
                            syms.insert(id.symbol_id(), Sym::Value);
                            props.push(format!("'{name}'"));
                            (format!("$.prop($$props, '{name}', "), ")".into(), format!(" = $.prop($$props, '{name}')"))
                        }
                        DeclKind::Prop { rest: true, .. } => {
                            rests.push(d.span.end);
                            continue;
                        }
                        DeclKind::Effect => continue,
                    };
                    match &d.init {
                        Some(init) => {
                            edits.push((init.span().start, 2, open));
                            edits.push((init.span().end, 1, close));
                        }
                        None => edits.push((d.span.end, 1, empty)),
                    }
                }
            }
            AstKind::BlockStatement(s) if module.effects.contains(&s.span.start) => {
                edits.push((s.span.start, 2, ";$.user_effect(() => ".to_string()));
                edits.push((s.span.end, 1, ");".to_string()));
            }
            AstKind::BindingIdentifier(id) => {
                if let Some(&m) = module.marks.get(&id.span.start) {
                    syms.insert(id.symbol_id(), if m == Mark::Thunk { Sym::Thunk } else { Sym::Value });
                }
            }
            _ => {}
        }
    }
    for end in rests {
        edits.push((end, 1, format!(" = $.rest($$props, [{}])", props.join(", "))));
    }
    (edits, syms)
}

/// A number, string or boolean literal, a negative number, or a template, which is always a string.
fn primitive(e: &Expression) -> bool {
    match e {
        Expression::NumericLiteral(_)
        | Expression::StringLiteral(_)
        | Expression::BooleanLiteral(_)
        | Expression::BigIntLiteral(_)
        | Expression::TemplateLiteral(_) => true,
        Expression::UnaryExpression(u) => {
            u.operator == UnaryOperator::UnaryNegation && matches!(u.argument, Expression::NumericLiteral(_))
        }
        _ => false,
    }
}

/// Each read or write of a reactive symbol: `x` → `x.v`, or `x()` for a snippet parameter.
fn references(
    module: &Module,
    semantic: &Semantic,
    syms: &HashMap<SymbolId, Sym>,
    edits: &mut Vec<Edit>,
    diags: &mut Vec<Diagnostic>,
) {
    let (scoping, nodes) = (semantic.scoping(), semantic.nodes());
    for (&sym, &kind) in syms {
        for &rid in scoping.get_resolved_reference_ids(sym) {
            let r = scoping.get_reference(rid);
            let AstKind::IdentifierReference(ident) = nodes.kind(r.node_id()) else { continue };
            if r.is_type() {
                continue;
            }
            if kind == Sym::Derived && r.is_write() {
                diags.push(error(
                    "W0304",
                    format!("`{}` is derived and cannot be assigned", ident.name),
                    module.src_span(ident.span),
                    "Assign to the state it is derived from, or declare it with `state`.",
                ));
                continue;
            }
            let suffix = if kind == Sym::Thunk { "()" } else { ".v" };
            let shorthand = match nodes.parent_kind(r.node_id()) {
                AstKind::ObjectProperty(p) => p.shorthand,
                AstKind::AssignmentTargetPropertyIdentifier(_) => true,
                _ => false,
            };
            let text = if shorthand { format!(": {}{suffix}", ident.name) } else { suffix.to_string() };
            edits.push((ident.span.end, 0, text));
        }
    }
}

/// Imports for names the module uses but does not declare: auto-imported components
/// and `windsjs` builtins. Any other unknown component is an error.
pub(crate) fn imports(
    scoping: &Scoping,
    components: &[(String, Span)],
    auto_imports: &HashMap<String, String>,
    diags: &mut Vec<Diagnostic>,
) -> String {
    let mut names: Vec<&str> = scoping.root_unresolved_references().keys().map(|k| k.as_str()).collect();
    names.sort_unstable();
    let mut js = String::new();
    for name in names {
        if let Some(path) = auto_imports.get(name) {
            js += &format!("import {name} from {path:?};\n");
        } else if BUILTINS.contains(&name) {
            js += &format!("import {{ {name} }} from 'windsjs';\n");
        } else if let Some((tag, at)) = components.iter().find(|(n, _)| n.split('.').next() == Some(name)) {
            diags.push(error(
                "W0316",
                format!("Unknown component `{tag}`"),
                *at,
                "Put it in src/components/ or import it.",
            ));
        }
    }
    js
}
