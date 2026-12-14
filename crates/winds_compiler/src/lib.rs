//! `.winds` → JavaScript for the DOM, plus scoped CSS.
//!
//! 1. `winds_syntax` splits the file and desugars keywords to same-length TS.
//! 2. Parse #1 reads the logic alone: imports, exports and reactive names.
//! 3. `template` turns markup into DOM code with user expressions copied verbatim.
//! 4. Parse #2 reads logic + template as one TS module; oxc's semantic analysis finds
//!    every reference to reactive bindings, which become `.v` reads and writes.
//! 5. Parse #3 reads the edited module; oxc strips the types and prints JS.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use oxc::allocator::Allocator;
use oxc::ast::AstKind;
use oxc::ast::ast::{BindingPattern, Statement};
use oxc::codegen::Codegen;
use oxc::diagnostics::OxcDiagnostic;
use oxc::parser::{ParseOptions, Parser};
use oxc::semantic::{SemanticBuilder, SymbolId};
use oxc::span::{GetSpan, SourceType};
use oxc::transformer::{TransformOptions, Transformer};
use winds_syntax::{DeclKind, Diagnostic, Span};

pub mod css;
mod template;

use template::{Gen, Mark};

pub struct Options<'a> {
    /// Path of the file: names the component and seeds the CSS scope class.
    pub filename: &'a str,
    /// Name → import path, for components used without an import.
    pub auto_imports: &'a HashMap<String, String>,
}

#[derive(Debug, Default)]
pub struct Output {
    pub js: String,
    pub css: Option<String>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Exports of the `windsjs` package that components may use without an import.
const BUILTINS: [&str; 1] = ["untrack"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sym {
    /// `x.v`
    Value,
    /// `x.v`, read-only.
    Derived,
    /// `x()`
    Thunk,
}

fn ts() -> SourceType {
    SourceType::ts().with_module(true)
}

fn span(s: oxc::span::Span) -> Span {
    Span { start: s.start, end: s.end }
}

fn error(code: &'static str, message: impl Into<String>, span: Span, help: &str) -> Diagnostic {
    Diagnostic { code, message: message.into(), span, help: Some(help.into()) }
}

/// An oxc diagnostic, with its offsets mapped back to the source by `map`.
fn from_oxc(d: &OxcDiagnostic, map: impl Fn(usize) -> usize) -> Diagnostic {
    let span = d.labels.first().map_or(Span::default(), |l| {
        let (offset, len) = (l.offset() as usize, l.len() as usize);
        let start = map(offset);
        Span::new(start, map(offset + len).max(start))
    });
    Diagnostic { code: "W0001", message: d.message.to_string(), span, help: d.help.as_ref().map(|h| h.to_string()) }
}

fn component_name(filename: &str) -> String {
    let stem = Path::new(filename).file_stem().and_then(|s| s.to_str()).unwrap_or("Component");
    let mut name: String =
        stem.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '$' { c } else { '_' }).collect();
    if name.is_empty() || name.as_bytes()[0].is_ascii_digit() {
        name.insert(0, '_');
    }
    name
}

pub fn compile(src: &str, opts: &Options) -> Output {
    let doc = winds_syntax::parse(src);
    let mut out = Output { diagnostics: doc.diagnostics.clone(), ..Output::default() };
    if !out.diagnostics.is_empty() {
        return out;
    }
    let code = &doc.logic.code;

    // Parse #1: the logic alone. Its offsets are source offsets.
    let alloc = Allocator::default();
    let options = ParseOptions { allow_return_outside_function: true, ..ParseOptions::default() };
    let p1 = Parser::new(&alloc, code, ts()).with_options(options).parse();
    if !p1.diagnostics.is_empty() {
        out.diagnostics.extend(p1.diagnostics.iter().map(|d| from_oxc(d, |p| p)));
        return out;
    }
    let top: HashMap<u32, DeclKind> =
        doc.logic.decls.iter().filter(|d| d.top_level).map(|d| (d.span.start, d.kind)).collect();
    let mut reactive = HashSet::new();
    let mut hoist = Vec::new();
    for stmt in &p1.program.body {
        match stmt {
            Statement::ImportDeclaration(_)
            | Statement::ExportNamedDeclaration(_)
            | Statement::ExportAllDeclaration(_) => hoist.push(stmt.span()),
            Statement::ExportDefaultDeclaration(d) => out.diagnostics.push(error(
                "W0306",
                "A component cannot have `export default`",
                span(d.span),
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

    let class = doc.style.as_ref().map(|_| css::class_name(opts.filename));
    let mut generator = Gen::new(src, &reactive, class.clone());
    let body = generator.component(&doc.nodes);
    // Template errors skip their code, so the checks below still run.
    out.diagnostics.append(&mut generator.diags);

    // One TS module: hoisted imports, the runtime, templates, then the component
    // function holding the logic and the render code.
    let mut text = String::new();
    // (offset in `text`, offset in source, length), sorted by the first field.
    let mut segs = Vec::new();
    for s in &hoist {
        segs.push((text.len(), s.start as usize, (s.end - s.start) as usize));
        text += &code[s.start as usize..s.end as usize];
        text.push('\n');
    }
    text += "import * as $ from 'windsjs/internal';\n";
    text += &generator.hoisted;
    text += &format!("export default function {}($$props) {{\n", component_name(opts.filename));
    let l = text.len();
    segs.push((l, 0, code.len()));
    let mut logic = code.clone().into_bytes();
    for s in &hoist {
        for c in &mut logic[s.start as usize..s.end as usize] {
            if *c != b'\n' {
                *c = b' ';
            }
        }
    }
    text += &String::from_utf8(logic).expect("only whole statements are blanked");
    text += "\n;\n";
    let t = text.len();
    segs.extend(body.segs.iter().map(|&(a, b, c)| (a + t, b, c)));
    text += &body.text;
    text += "}\n";
    if !generator.delegated.is_empty() {
        let events: Vec<String> = generator.delegated.iter().map(|e| format!("'{e}'")).collect();
        text += &format!("$.delegate([{}]);\n", events.join(", "));
    }
    let to_src = |pos: usize| match segs.iter().rev().find(|s| s.0 <= pos) {
        Some(&(a, b, c)) => b + (pos - a).min(c),
        None => 0,
    };
    let src_span = |s: oxc::span::Span| {
        let start = to_src(s.start as usize);
        Span::new(start, to_src(s.end as usize).max(start))
    };

    // Parse #2: find what to rewrite.
    let alloc2 = Allocator::default();
    let p2 = Parser::new(&alloc2, &text, ts()).parse();
    let sem = SemanticBuilder::new().with_build_nodes(true).with_check_syntax_error(true).build(&p2.program);
    if !p2.diagnostics.is_empty() || !sem.diagnostics.is_empty() {
        out.diagnostics.extend(p2.diagnostics.iter().chain(&sem.diagnostics).map(|d| from_oxc(d, to_src)));
        return out;
    }
    let (scoping, nodes) = (sem.semantic.scoping(), sem.semantic.nodes());

    let b = code.as_bytes();
    let mut decl_at = HashMap::new();
    let mut effect_at = HashSet::new();
    for d in &doc.logic.decls {
        if d.kind == DeclKind::Effect {
            let brace = (d.span.end as usize..b.len()).find(|&i| b[i] == b'{').unwrap_or(b.len());
            effect_at.insert((l + brace) as u32);
        } else {
            decl_at.insert((l + d.span.start as usize) as u32, d.kind);
        }
    }
    let mark_at: HashMap<u32, Mark> = body.marks.iter().map(|&(p, m)| ((t + p) as u32, m)).collect();

    // (offset, order, text): at one offset a reference suffix (0) goes before the
    // end of a wrapper (1), which goes before the start of the next one (2).
    let mut edits: Vec<(u32, u8, String)> = Vec::new();
    let mut syms: HashMap<SymbolId, Sym> = HashMap::new();
    let (mut props, mut rests) = (Vec::new(), Vec::new());
    for node in nodes.iter() {
        match node.kind() {
            AstKind::VariableDeclaration(v) => {
                let Some(&kind) = decl_at.get(&v.span.start) else { continue };
                for d in &v.declarations {
                    let BindingPattern::BindingIdentifier(id) = &d.id else {
                        out.diagnostics.push(error(
                            "W0305",
                            "Reactive declarations need a plain name",
                            src_span(d.id.span()),
                            "Write `state user = …` and read `user.name`.",
                        ));
                        continue;
                    };
                    let name = id.name.as_str();
                    let (open, close, empty) = match kind {
                        DeclKind::State => {
                            syms.insert(id.symbol_id(), Sym::Value);
                            ("$.state(".to_string(), ")", " = $.state()".to_string())
                        }
                        DeclKind::Derived => {
                            syms.insert(id.symbol_id(), Sym::Derived);
                            if d.init.is_none() {
                                out.diagnostics.push(error(
                                    "W0302",
                                    format!("`derived {name}` needs a value"),
                                    src_span(d.span),
                                    "Write `derived total = price * qty`.",
                                ));
                            }
                            ("$.derived(() => (".to_string(), "))", String::new())
                        }
                        DeclKind::Prop { rest: false, .. } => {
                            syms.insert(id.symbol_id(), Sym::Value);
                            props.push(format!("'{name}'"));
                            (format!("$.prop($$props, '{name}', "), ")", format!(" = $.prop($$props, '{name}')"))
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
                            edits.push((init.span().end, 1, close.to_string()));
                        }
                        None => edits.push((d.span.end, 1, empty)),
                    }
                }
            }
            AstKind::BlockStatement(s) if effect_at.contains(&s.span.start) => {
                edits.push((s.span.start, 2, ";$.user_effect(() => ".to_string()));
                edits.push((s.span.end, 1, ");".to_string()));
            }
            AstKind::BindingIdentifier(id) => {
                if let Some(&m) = mark_at.get(&id.span.start) {
                    syms.insert(id.symbol_id(), if m == Mark::Thunk { Sym::Thunk } else { Sym::Value });
                }
            }
            _ => {}
        }
    }
    for end in rests {
        edits.push((end, 1, format!(" = $.rest($$props, [{}])", props.join(", "))));
    }
    for (&sym, &kind) in &syms {
        for &rid in scoping.get_resolved_reference_ids(sym) {
            let r = scoping.get_reference(rid);
            let AstKind::IdentifierReference(ident) = nodes.kind(r.node_id()) else { continue };
            if r.is_type() {
                continue;
            }
            if kind == Sym::Derived && r.is_write() {
                out.diagnostics.push(error(
                    "W0304",
                    format!("`{}` is derived and cannot be assigned", ident.name),
                    src_span(ident.span),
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
    if let Some(own) = scoping.symbol_ids().filter(|&s| scoping.symbol_name(s) == "$").nth(1) {
        out.diagnostics.push(error(
            "W0307",
            "`$` is reserved for the Winds runtime",
            src_span(scoping.symbol_span(own)),
            "Pick another name.",
        ));
    }

    let mut names: Vec<&str> = scoping.root_unresolved_references().keys().map(|k| k.as_str()).collect();
    names.sort_unstable();
    let mut js = String::new();
    for name in names {
        if let Some(path) = opts.auto_imports.get(name) {
            js += &format!("import {name} from {path:?};\n");
        } else if BUILTINS.contains(&name) {
            js += &format!("import {{ {name} }} from 'windsjs';\n");
        } else if let Some((tag, at)) = generator.components.iter().find(|(n, _)| n.split('.').next() == Some(name)) {
            out.diagnostics.push(error(
                "W0316",
                format!("Unknown component `{tag}`"),
                *at,
                "Put it in src/components/ or import it.",
            ));
        }
    }
    if !out.diagnostics.is_empty() {
        return out;
    }

    edits.sort_by_key(|e| (e.0, e.1));
    let mut last = 0;
    for (pos, _, s) in &edits {
        js += &text[last..*pos as usize];
        js += s;
        last = *pos as usize;
    }
    js += &text[last..];

    // Parse #3: strip the types and print.
    let alloc3 = Allocator::default();
    let mut p3 = Parser::new(&alloc3, &js, ts()).parse();
    if !p3.diagnostics.is_empty() {
        out.diagnostics.extend(p3.diagnostics.iter().map(|d| Diagnostic {
            code: "W0002",
            message: format!("Internal compiler error: {}", d.message),
            span: Span::default(),
            help: Some("Please report this with the file that caused it.".into()),
        }));
        return out;
    }
    let scoping = SemanticBuilder::new().build(&p3.program).semantic.into_scoping();
    let ret = Transformer::new(&alloc3, Path::new(opts.filename), &TransformOptions::default())
        .build_with_scoping(scoping, &mut p3.program);
    if !ret.diagnostics.is_empty() {
        out.diagnostics.extend(ret.diagnostics.iter().map(|d| from_oxc(d, |_| 0)));
        return out;
    }
    out.js = Codegen::new().build(&p3.program).code;
    out.css = doc.style.as_ref().zip(class).map(|(s, c)| css::scope(s.content.of(src), &c));
    out
}
