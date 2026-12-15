//! The TypeScript file `winds check` hands to `tsc` for one `.winds` file: the logic as
//! module code, then one function that holds each markup expression in a form whose
//! types match what the runtime does with it. The `$$` helpers it calls are declared in
//! `packages/windsjs/src/markup.d.ts`. `segs` maps offsets back to the source, so each
//! error points at what the user wrote.

use std::collections::HashMap;

use oxc::allocator::Allocator;
use oxc::ast::ast::{Declaration, Statement};
use oxc::parser::{ParseOptions, Parser};
use oxc::semantic::SemanticBuilder;
use oxc::span::GetSpan;
use winds_syntax::js::{self, Tok};
use winds_syntax::whitespace::visible;
use winds_syntax::{AttrKind, AttrValue, DeclKind, Element, Node, Part, Span};

use crate::template::{Code, Kind, classify, event_name, is_component, is_event, is_ident, js_str, split_call};
use crate::{logic, reactive, store};

pub struct Types {
    pub code: String,
    /// `(offset in code, offset in source, len)` of each piece copied from the source.
    pub segs: Vec<(usize, usize, usize)>,
}

/// `None` when the file does not parse; `winds check` reports why.
/// `auto_imports` maps names to paths TypeScript resolves, such as `~/components/Card.winds`.
pub fn types(src: &str, filename: &str, auto_imports: &HashMap<String, String>) -> Option<Types> {
    let doc = winds_syntax::parse(src);
    if !doc.diagnostics.is_empty() {
        return None;
    }
    let analysis = logic::analyze(&doc.logic, &mut Vec::new())?;
    let store = store::is_store(filename);

    // The keywords are blanks in `logic.code`; `effect` becomes an arrow, so its cleanup `return` is valid.
    let mut code = doc.logic.code.clone().into_bytes();
    for d in doc.logic.decls.iter().filter(|d| d.kind == DeclKind::Effect && d.span.end - d.span.start == 6) {
        code[d.span.start as usize..d.span.end as usize].copy_from_slice(b";()=> ");
    }
    let code = String::from_utf8(code).expect("only ASCII is replaced");
    let (vars, mut inserts) = declarations(&doc.logic.code, &doc.logic.decls);

    let mut head = Code::default();
    if store {
        head.s("declare const $$default: { ");
        for (name, state) in &analysis.members {
            head.s(if *state { "" } else { "readonly " }).s(name).s(": typeof ").s(name).s("; ");
        }
        head.s("};\n");
    } else {
        // Before the logic, so `typeof` reads each declared type rather than its narrowed value.
        head.s("type $$S = { ");
        for v in &vars {
            head.src(src, v.name).s(": typeof ").src(src, v.name).s("; ");
        }
        head.s("};\ntype $$Props = { ");
        let mut children = false;
        for v in &vars {
            let DeclKind::Prop { optional, rest } = v.kind else { continue };
            if rest {
                head.s("[key: string]: unknown; ");
                continue;
            }
            children |= v.name.of(src) == "children";
            let colon = if optional || v.init { "?: typeof " } else { ": typeof " };
            head.src(src, v.name).s(colon).src(src, v.name).s("; ");
        }
        head.s(if children { "" } else { "children?: $$Snippet; " });
        head.s("};\ndeclare const $$default: (props: $$Props) => Node;\n");
    }
    head.s("export default $$default;\n");

    inserts.sort_by_key(|i| i.0);
    let mut at = 0;
    for (pos, text) in inserts {
        head.src(&code, Span::new(at, pos)).s(text);
        at = pos;
    }
    head.src(&code, Span::new(at, code.len())).s("\n;\n");

    if !store {
        // Parameters rather than the module's `let`s, so `@if (user)` still narrows `user` in a handler.
        let names: Vec<&str> = vars.iter().map(|v| v.name.of(src)).collect();
        head.s(&format!("function $$markup({{ {} }}: $$S) {{\n", names.join(", ")));
        let mut markup = Markup { src, foreign: &analysis.foreign, out: Code::default() };
        markup.nodes(&doc.nodes, true);
        head.append(markup.out).s("}\n");
    }

    let alloc = Allocator::default();
    let parsed = Parser::new(&alloc, &head.text, crate::ts()).parse();
    let semantic = SemanticBuilder::new().build(&parsed.program).semantic;
    let mut out = Code::default();
    out.s(&reactive::imports(semantic.scoping(), &[], auto_imports, &mut Vec::new())).append(head);
    Some(Types { code: out.text, segs: out.segs })
}

/// A top-level `state` or `prop` name.
struct Var {
    name: Span,
    kind: DeclKind,
    init: bool,
}

/// The `state` and `prop` names, and the text to insert into the logic so TypeScript reads
/// props as values that arrive from outside, and `load` as the router calls it.
fn declarations(code: &str, decls: &[winds_syntax::Decl]) -> (Vec<Var>, Vec<(usize, &'static str)>) {
    let top: HashMap<u32, DeclKind> = decls.iter().filter(|d| d.top_level).map(|d| (d.span.start, d.kind)).collect();
    let alloc = Allocator::default();
    let options = ParseOptions { allow_return_outside_function: true, ..ParseOptions::default() };
    let parsed = Parser::new(&alloc, code, crate::ts()).with_options(options).parse();
    let (mut vars, mut inserts) = (Vec::new(), Vec::new());
    for stmt in &parsed.program.body {
        let (decl, exported) = match stmt {
            Statement::ExportDeclaration(e) => (Some(&e.declaration), true),
            _ => (stmt.as_declaration(), false),
        };
        match decl {
            Some(Declaration::VariableDeclaration(v)) => {
                let Some(&kind) = top.get(&v.span.start) else { continue };
                if kind == DeclKind::Derived {
                    continue;
                }
                for d in &v.declarations {
                    for id in d.id.get_binding_identifiers() {
                        let name = Span::new(id.span.start as usize, id.span.end as usize);
                        vars.push(Var { name, kind, init: d.init.is_some() });
                    }
                    let DeclKind::Prop { optional, rest } = kind else { continue };
                    if d.init.is_some() {
                        continue;
                    }
                    inserts.push((v.span.start as usize, "declare "));
                    if rest {
                        inserts.push((d.id.span().end as usize, ": Record<string, unknown>"));
                    } else if let Some(t) = d.type_annotation.as_ref().filter(|_| optional) {
                        let t = t.type_annotation.span();
                        inserts.push((t.start as usize, "("));
                        inserts.push((t.end as usize, ") | undefined"));
                    }
                }
            }
            Some(Declaration::FunctionDeclaration(f))
                if exported && f.id.as_ref().is_some_and(|id| id.name == "load") =>
            {
                if let Some(p) = f.params.items.first().filter(|p| p.type_annotation.is_none()) {
                    inserts.push((p.pattern.span().end as usize, ": $$Load"));
                }
            }
            _ => {}
        }
    }
    (vars, inserts)
}

/// Markup as statements: each expression where the runtime evaluates it, with the types the
/// runtime gives its values, such as the event a handler receives or what `bind` writes.
struct Markup<'a> {
    src: &'a str,
    /// Names imported from another framework's files.
    foreign: &'a HashMap<String, &'static str>,
    out: Code,
}

impl Markup<'_> {
    /// `hoist`: the nodes are a block, whose snippets come first because the compiler hoists them.
    /// A component's children are not: its snippets are its props.
    fn nodes(&mut self, nodes: &[Node], hoist: bool) {
        for s in nodes.iter().filter_map(|n| if let Node::Snippet(s) = n { Some(s) } else { None }) {
            if !hoist {
                break;
            }
            self.out.s("const ").src(self.src, s.name).s(" = $$local((").src(self.src, s.params).s(") => {\n");
            self.nodes(&s.body, true);
            self.out.s("});\n");
        }
        for n in nodes {
            self.node(n);
        }
    }

    fn block(&mut self, nodes: &[Node]) {
        self.out.s("{\n");
        self.nodes(nodes, true);
        self.out.s("}\n");
    }

    fn expr(&mut self, sp: Span) {
        self.out.s("(").src(self.src, sp).s(");\n");
    }

    fn node(&mut self, n: &Node) {
        match n {
            Node::Element(e) if is_component(&e.name) => self.component(e),
            Node::Element(e) => self.element(e),
            Node::Text(t) => self.parts(&t.parts),
            Node::If(b) => {
                for (i, br) in b.branches.iter().enumerate() {
                    match br.test {
                        Some(t) => self.out.s(if i == 0 { "if (" } else { " else if (" }).src(self.src, t).s(") {\n"),
                        None => self.out.s(" else {\n"),
                    };
                    self.nodes(&br.body, true);
                    self.out.s("}");
                }
                self.out.s("\n");
            }
            Node::For(f) => {
                self.out.s("for (const ").src(self.src, f.item).s(" of $$list(").src(self.src, f.list).s(")) {\n");
                if let Some(i) = f.index {
                    self.out.s("const ").src(self.src, i).s(" = 0 as number;\n");
                }
                if let Some(k) = f.key {
                    self.expr(k);
                }
                self.nodes(&f.body, true);
                self.out.s("}\n");
                if let Some(empty) = &f.empty {
                    self.block(empty);
                }
            }
            Node::Switch(s) => {
                self.out.s("switch (").src(self.src, s.subject).s(") {\n");
                for c in &s.cases {
                    if c.tests.is_empty() {
                        self.out.s("default:\n");
                    }
                    for t in &c.tests {
                        self.out.s("case (").src(self.src, *t).s("):\n");
                    }
                    self.block(&c.body);
                    self.out.s("break;\n");
                }
                self.out.s("}\n");
            }
            Node::Await(a) => {
                self.block(&a.pending);
                self.out.s("$$await((").src(self.src, a.promise).s(")");
                for part in [&a.then, &a.catch] {
                    let Some((param, body)) = part else {
                        self.out.s(", undefined");
                        continue;
                    };
                    self.out.s(", (");
                    if let Some(p) = param {
                        self.out.src(self.src, *p);
                    }
                    self.out.s(") => {\n");
                    self.nodes(body, true);
                    self.out.s("}");
                }
                self.out.s(");\n");
            }
            // The runtime passes each argument as a function that reads it.
            Node::Render(r) => {
                let Some((callee, args)) = split_call(self.src.as_bytes(), r.expr.start as usize, r.expr.end as usize)
                else {
                    return;
                };
                self.out.s("(").src(self.src, callee).s(")?.(");
                for (i, a) in args.iter().enumerate() {
                    self.out.s(if i == 0 { "() => (" } else { ", () => (" }).src(self.src, *a).s(")");
                }
                self.out.s(");\n");
            }
            Node::Comment(_) | Node::Snippet(_) => {}
        }
    }

    fn parts(&mut self, parts: &[Part]) {
        for p in parts {
            if let Part::Expr(sp) = p {
                self.expr(*sp);
            }
        }
    }

    fn element(&mut self, e: &Element) {
        let (ty, el) = match e.name.as_str() {
            "window" => ("Window".to_string(), "window".to_string()),
            "document" => ("Document".to_string(), "document".to_string()),
            name => (format!("$$El<{}>", js_str(name)), format!("$$el<{}>()", js_str(name))),
        };
        let mut input = Some("text");
        for a in &e.attrs {
            if let AttrKind::Named { name, value, .. } = &a.kind
                && name == "type"
            {
                input = if let AttrValue::Text(t) = value { Some(t.of(self.src)) } else { None };
            }
        }
        for a in &e.attrs {
            let (name, sp) = match &a.kind {
                AttrKind::Shorthand(sp) | AttrKind::Spread(sp) => {
                    self.expr(*sp);
                    continue;
                }
                AttrKind::Named { value: AttrValue::Parts(parts), .. } => {
                    self.parts(parts);
                    continue;
                }
                AttrKind::Named { name, value: AttrValue::Expr(sp), .. } => (name.as_str(), *sp),
                AttrKind::Named { .. } => continue,
            };
            let kind = classify(sp.of(self.src));
            if is_event(name) {
                // shortcut: modifiers are not checked, such as `.enter` on an event without a key.
                self.out.s(&format!("$$on<{}, {ty}>(", js_str(&event_name(name))));
                match kind {
                    Kind::Function | Kind::Ident | Kind::Member => self.out.src(self.src, sp),
                    _ => self.out.s("(event) => { ").src(self.src, sp).s("; }"),
                };
                self.out.s(");\n");
            } else if name == "ref" && kind == Kind::Function {
                self.out.s("(").src(self.src, sp).s(")(").s(&el).s(");\n");
            } else if !matches!(kind, Kind::Ident | Kind::Member) {
                self.expr(sp);
            } else if name == "ref" {
                self.out.src(self.src, sp).s(" = ").s(&el).s(";\n");
            } else if let Some(prop) = name.strip_prefix("bind:") {
                let read = if is_ident(prop) { format!(".{prop}") } else { format!("[{}]", js_str(prop)) };
                self.out.src(self.src, sp).s(" = ").s(&el).s(&read).s(";\n");
            } else if name == "bind" {
                // What the runtime writes: a string, a number, a boolean or a list of checked values.
                // shortcut: a number input writes `null` when empty, not checked so `state n = 0` binds.
                let write = match (e.name.as_str(), input) {
                    ("textarea", _) => "$$text(",
                    ("input", Some("checkbox")) => "$$checked(",
                    ("input", Some("number" | "range")) => "$$number(",
                    ("input", Some("radio" | "file") | None) => "(",
                    ("input", _) => "$$text(",
                    _ => "(",
                };
                self.out.src(self.src, sp).s(" = ").s(write).src(self.src, sp).s(");\n");
            } else {
                self.expr(sp);
            }
        }
        if e.children.iter().any(|n| matches!(n, Node::Snippet(_))) {
            self.block(&e.children);
        } else {
            self.nodes(&e.children, true);
        }
    }

    /// The props object as the component receives it, checked against its props.
    fn component(&mut self, e: &Element) {
        // A React function component types its props; the others' types do not fit `(props) => …`.
        match self.foreign.get(&e.name) {
            Some(&f) if f != "react" => self.out.s("$$component($$foreign(").src(self.src, e.name_span).s("), {\n"),
            _ => self.out.s("$$component(").src(self.src, e.name_span).s(", {\n"),
        };
        for a in &e.attrs {
            let (name, name_span, value) = match &a.kind {
                AttrKind::Spread(sp) => {
                    self.out.s("...(").src(self.src, *sp).s("),\n");
                    continue;
                }
                AttrKind::Shorthand(sp) => {
                    self.out.src(self.src, *sp).s(",\n");
                    continue;
                }
                AttrKind::Named { name, name_span, value } => (name.as_str(), *name_span, value),
            };
            // `bind` and `ref` on a component are compile errors.
            let (key, name) = match name.strip_prefix("bind:") {
                Some(p) => (Span::new(name_span.start as usize + 5, name_span.end as usize), p),
                None if name == "bind" || name == "ref" => continue,
                None => (name_span, name),
            };
            match is_ident(name) {
                true => self.out.src(self.src, key),
                false => self.out.s("'").src(self.src, key).s("'"),
            };
            self.out.s(": ");
            match value {
                AttrValue::Expr(sp) if is_event(name) && classify(sp.of(self.src)) == Kind::Action => {
                    let b = self.src.as_bytes();
                    let event = js::Lexer::new(&b[..sp.end as usize], sp.start as usize)
                        .any(|(t, s, e)| t == Tok::Ident && &b[s..e] == b"event");
                    self.out.s(if event { "(event) => { " } else { "() => { " }).src(self.src, *sp).s("; }");
                }
                AttrValue::Expr(sp) => {
                    self.out.s("(").src(self.src, *sp).s(")");
                }
                AttrValue::Parts(parts) => {
                    self.out.s("$$str(");
                    for p in parts {
                        if let Part::Expr(sp) = p {
                            self.out.s("(").src(self.src, *sp).s("), ");
                        }
                    }
                    self.out.s(")");
                }
                AttrValue::Text(t) => {
                    self.out.s(&js_str(t.of(self.src)));
                }
                AttrValue::None => {
                    self.out.s("true");
                }
            }
            self.out.s(",\n");
        }
        // Each snippet gets the parameter types of the prop it fills.
        let prop = |name: &str| format!(": $$snippet<$$Prop<typeof {}, {}>>((", e.name, js_str(name));
        for n in &e.children {
            if let Node::Snippet(s) = n {
                self.out.src(self.src, s.name).s(&prop(s.name.of(self.src))).src(self.src, s.params).s(") => {\n");
                self.nodes(&s.body, true);
                self.out.s("}),\n");
            }
        }
        if e.children.iter().any(|n| !matches!(n, Node::Snippet(_)) && visible(n, self.src)) {
            self.out.s("children").s(&prop("children")).s(") => {\n");
            self.nodes(&e.children, false);
            self.out.s("}),\n");
        }
        self.out.s("});\n");
    }
}
