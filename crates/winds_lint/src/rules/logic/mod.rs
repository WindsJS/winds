//! Habits in the logic: React hooks, Vue's reactivity functions and Svelte's runes. Each habit
//! is one report whose fix rewrites the declaration and every use of its names, in the logic
//! and in the markup's expressions.
//!
//! Fixes edit around the code they keep, never across it, so a fix's edits never overlap.

mod react;
mod svelte;
mod vue;

use oxc::allocator::Allocator;
use oxc::ast::ast::*;
use oxc::parser::{ParseOptions, Parser};
use oxc::span::{GetSpan, SourceType};
use winds_syntax::js::{Lexer, Tok};
use winds_syntax::{Document, Edit};

use super::{Lint, expressions};

pub fn run(l: &mut Lint, doc: &Document) {
    if doc.logic.code.trim().is_empty() {
        return;
    }
    let alloc = Allocator::default();
    let opts = ParseOptions { allow_return_outside_function: true, ..ParseOptions::default() };
    let ret = Parser::new(&alloc, &doc.logic.code, SourceType::ts()).with_options(opts).parse();
    if ret.fatal_error {
        return;
    }
    let mut spans = vec![doc.logic.span];
    expressions(&doc.nodes, &mut spans);
    let code =
        Code { src: l.src, regions: spans.iter().map(|s| tokens(l.src, s.start as usize, s.end as usize)).collect() };
    let body = &ret.program.body;
    react::run(l, &code, body);
    vue::run(l, &code, body);
    svelte::run(l, &code, body);
}

type Token = (Tok, usize, usize);

/// The tokens of the logic and of each markup expression, comments left out.
pub struct Code<'s> {
    pub src: &'s str,
    regions: Vec<Vec<Token>>,
}

impl Code<'_> {
    /// Each standalone use of `name`: not a property, not an object key.
    fn uses(&self, name: &str) -> impl Iterator<Item = (&[Token], usize)> {
        self.regions.iter().flat_map(move |toks| {
            (0..toks.len()).filter_map(move |i| {
                let (tok, s, e) = toks[i];
                let property = prev(toks, i).is_some_and(|p| p.0 == Tok::Punct(b'.'));
                (tok == Tok::Ident && &self.src[s..e] == name && !property).then_some((toks.as_slice(), i))
            })
        })
    }

    /// Deletes `.prop` after each use of `name`: `count.value` becomes `count`.
    pub fn unwrap(&self, name: &str, prop: &str, out: &mut Vec<Edit>) {
        for (toks, i) in self.uses(name) {
            if let [(Tok::Punct(b'.'), dot, _), (Tok::Ident, s, e), ..] = toks[i + 1..]
                && &self.src[s..e] == prop
            {
                out.push(edit(dot, e, ""));
            }
        }
    }

    /// Deletes `name.` before each property read: `props.title` becomes `title`.
    pub fn unprefix(&self, name: &str, out: &mut Vec<Edit>) {
        for (toks, i) in self.uses(name) {
            if let [(Tok::Punct(b'.'), _, _), (Tok::Ident, s, _), ..] = toks[i + 1..] {
                out.push(edit(toks[i].1, s, ""));
            }
        }
    }

    /// Turns each call of a React setter into an assignment: `setCount(count + 1)` becomes
    /// `count = count + 1`, `setCount((c) => c + 1)` becomes `count = count + 1`.
    pub fn setter(&self, setter: &str, state: &str, out: &mut Vec<Edit>) {
        for (toks, i) in self.uses(setter) {
            let (_, s, e) = toks[i];
            let Some(close) = toks.get(i + 1).filter(|t| t.0 == Tok::Punct(b'(')).and_then(|_| closing(toks, i + 1))
            else {
                out.push(edit(s, e, format!("(value) => ({state} = value)")));
                continue;
            };
            let (open, end) = (toks[i + 1].2, toks[close].1);
            let wrap = needs_parens(self.src, toks, i);
            let (lp, rp) = if wrap { ("(", ")") } else { ("", "") };
            let args = &toks[i + 2..close];
            match updater(self.src, args) {
                Some((param, body)) => {
                    out.push(edit(s, body, format!("{lp}{state} = ")));
                    for j in i + 2..close {
                        let (tok, ts, te) = toks[j];
                        let prop = prev(toks, j).is_some_and(|p| p.0 == Tok::Punct(b'.'));
                        if ts >= body && tok == Tok::Ident && &self.src[ts..te] == param && !prop {
                            out.push(edit(ts, te, state));
                        }
                    }
                    out.push(edit(end, toks[close].2, rp));
                }
                None if function(self.src, args) => {
                    out.push(edit(s, open, format!("{lp}{state} = (")));
                    out.push(edit(end, toks[close].2, format!(")({state}){rp}")));
                }
                None => {
                    out.push(edit(s, open, format!("{lp}{state} = ")));
                    out.push(edit(end, toks[close].2, rp));
                }
            }
        }
    }
}

fn tokens(src: &str, start: usize, end: usize) -> Vec<Token> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    for t in Lexer::new(b, start).take_while(|t| t.1 < end).filter(|t| t.0 != Tok::Comment && t.2 <= end) {
        out.push(t);
        if t.0 != Tok::Template {
            continue;
        }
        // The `${…}` of a template literal holds code too.
        let mut i = t.1 + 1;
        while i < t.2 {
            match b[i] {
                b'\\' => i += 2,
                b'$' if b.get(i + 1) == Some(&b'{') => {
                    let close = Lexer::new(b, i + 2).skip_balanced(b'}').unwrap_or(t.2);
                    out.extend(tokens(src, i + 2, close));
                    i = close + 1;
                }
                _ => i += 1,
            }
        }
    }
    out
}

/// The token before `i`, past line breaks.
fn prev(toks: &[Token], i: usize) -> Option<Token> {
    toks[..i].iter().rev().find(|t| t.0 != Tok::Newline).copied()
}

/// The index of the `)` that closes the `(` at `open`.
fn closing(toks: &[Token], open: usize) -> Option<usize> {
    let mut depth = 0;
    for (i, t) in toks.iter().enumerate().skip(open) {
        match t.0 {
            Tok::Punct(b'(' | b'[' | b'{') => depth += 1,
            Tok::Punct(b')' | b']' | b'}') => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// An assignment needs parentheses unless it starts a statement or is an argument, a value or an arrow's body.
fn needs_parens(src: &str, toks: &[Token], i: usize) -> bool {
    if i == 0 || toks[i - 1].0 == Tok::Newline {
        return false;
    }
    match prev(toks, i) {
        None => false,
        // `=>`: the call is an arrow's body.
        Some((Tok::Punct(b'>'), s, _)) => !src[..s].ends_with('='),
        // `=` assigns, but `==`, `!=`, `<=` and `>=` compare.
        Some((Tok::Punct(b'='), s, _)) => matches!(src[..s].chars().last(), Some('=' | '!' | '<' | '>')),
        Some((Tok::Punct(c), _, _)) => !b";{}(,[?:".contains(&c),
        Some((Tok::Ident, s, e)) => !matches!(&src[s..e], "return" | "else" | "do"),
        Some(_) => true,
    }
}

/// `(c) => c + 1` or `c => c + 1`: the parameter name and where the body starts.
fn updater<'s>(src: &'s str, args: &[Token]) -> Option<(&'s str, usize)> {
    let texts: Vec<&str> = args.iter().take(5).map(|t| &src[t.1..t.2]).collect();
    let (param, arrow) = match texts.as_slice() {
        [p, "=", ">", ..] => (*p, 1),
        ["(", p, ")", "=", ">", ..] => (*p, 3),
        _ => return None,
    };
    let body = args.get(arrow + 2)?;
    let ident = args[if arrow == 1 { 0 } else { 1 }].0 == Tok::Ident;
    // A block body has statements, not a value.
    (ident && body.0 != Tok::Punct(b'{')).then_some((param, body.1))
}

/// The argument is a function: an arrow or a `function` expression.
fn function(src: &str, args: &[Token]) -> bool {
    let arrow = args.windows(2).any(|w| &src[w[0].1..w[0].2] == "=" && &src[w[1].1..w[1].2] == ">" && w[0].2 == w[1].1);
    arrow || args.first().is_some_and(|t| &src[t.1..t.2] == "function")
}

fn edit(start: usize, end: usize, text: impl Into<String>) -> Edit {
    Edit::new(winds_syntax::Span::new(start, end), text)
}

/// The name a call's callee goes by: `useState` for `useState(…)` and `React.useState(…)`,
/// `$state.raw` for `$state.raw(…)`.
fn callee(call: &CallExpression) -> Option<String> {
    match call.callee.without_parentheses() {
        Expression::Identifier(id) => Some(id.name.to_string()),
        Expression::StaticMemberExpression(m) => match &m.object {
            Expression::Identifier(o) if o.name == "React" => Some(m.property.name.to_string()),
            Expression::Identifier(o) => Some(format!("{}.{}", o.name, m.property.name)),
            _ => None,
        },
        _ => None,
    }
}

/// Replaces a declaration up to its call's first argument with `head`, and drops the call's end.
/// With `lazy`, a function argument computes the initial value, so it is called.
pub(super) fn value(d: &VariableDeclaration, call: &CallExpression, head: &str, lazy: bool, fix: &mut Vec<Edit>) {
    let (start, end) = (d.span.start as usize, call.span.end as usize);
    match call.arguments.first().and_then(Argument::as_expression) {
        Some(Expression::ArrowFunctionExpression(f)) if lazy => {
            fix.push(edit(start, f.span.start as usize, format!("{head}(")));
            fix.push(edit(f.span.end as usize, end, ")()"));
        }
        Some(arg) => {
            fix.push(edit(start, arg.span().start as usize, head));
            fix.push(edit(arg.span().end as usize, end, ""));
        }
        None => fix.push(edit(start, end, format!("{head}undefined"))),
    }
}

/// A `const`/`let` statement with one declarator whose value is a call.
fn declared_call<'b, 'a>(
    stmt: &'b Statement<'a>,
) -> Option<(&'b VariableDeclaration<'a>, &'b VariableDeclarator<'a>, &'b CallExpression<'a>)> {
    let Statement::VariableDeclaration(d) = stmt else { return None };
    let [decl] = d.declarations.as_slice() else { return None };
    let Some(Expression::CallExpression(call)) = &decl.init else { return None };
    Some((d, decl, call))
}

/// The call of an expression statement.
fn called<'b, 'a>(stmt: &'b Statement<'a>) -> Option<&'b CallExpression<'a>> {
    let Statement::ExpressionStatement(s) = stmt else { return None };
    let Expression::CallExpression(call) = &s.expression else { return None };
    Some(call)
}

/// `: T` from a call's `<T>`, or from the declarator's own annotation.
fn type_of(src: &str, decl: &VariableDeclarator, call: &CallExpression) -> String {
    let from_call = call.type_arguments.as_ref().and_then(|t| t.params.first()).map(|t| t.span());
    let from_decl = decl.type_annotation.as_ref().map(|t| t.type_annotation.span());
    from_call.or(from_decl).map(|s| format!(": {}", &src[s.start as usize..s.end as usize])).unwrap_or_default()
}

/// The span of a statement plus its line break, to delete it.
fn line(src: &str, span: oxc::span::Span) -> Edit {
    let end = span.end as usize;
    let end = if src[end..].starts_with("\r\n") { end + 2 } else { end + src[end..].starts_with('\n') as usize };
    edit(span.start as usize, end, "")
}

/// Deletes an import from `module` that nothing uses any more, as after the fixes above.
fn unused_imports(l: &mut Lint, code: &Code, body: &[Statement], module: &str, rule: &'static str) {
    for stmt in body {
        let Statement::ImportDeclaration(i) = stmt else { continue };
        let Some(names) = i.specifiers.as_ref().filter(|s| !s.is_empty() && i.source.value == module) else { continue };
        // The import itself is one use of each name.
        if names.iter().all(|s| code.uses(&s.local().name).count() <= 1) {
            let fix = vec![line(l.src, i.span)];
            let span = winds_syntax::Span::new(i.span.start as usize, i.span.end as usize);
            l.report(rule, span, format!("Nothing uses this import from '{module}'"), "Remove it.", fix);
        }
    }
}

/// `{ title: string; count?: number }` from `defineProps<…>()` or `$props()`, as `prop` lines.
/// Each entry is the name, whether it is optional, and its type and default as source text.
fn prop_lines(props: &[(String, bool, Option<String>, Option<String>)]) -> String {
    let lines: Vec<String> = props
        .iter()
        .map(|(name, optional, ty, default)| {
            let mark = if *optional && default.is_none() { "?" } else { "" };
            let ty = ty.as_ref().map(|t| format!(": {t}")).unwrap_or_default();
            let default = default.as_ref().map(|d| format!(" = {d}")).unwrap_or_default();
            format!("prop {name}{mark}{ty}{default}")
        })
        .collect();
    lines.join("\n")
}

/// The members of a type literal, or of an interface or type alias declared in this file.
fn members<'b, 'a>(body: &'b [Statement<'a>], ty: &'b TSType<'a>) -> Option<&'b [TSSignature<'a>]> {
    match ty {
        TSType::TSTypeLiteral(t) => Some(&t.members),
        TSType::TSTypeReference(r) => {
            let TSTypeName::IdentifierReference(name) = &r.type_name else { return None };
            body.iter().find_map(|s| match s {
                Statement::TSInterfaceDeclaration(i) if i.id.name == name.name => Some(i.body.body.as_slice()),
                Statement::TSTypeAliasDeclaration(t) if t.id.name == name.name => match &t.type_annotation {
                    TSType::TSTypeLiteral(t) => Some(t.members.as_slice()),
                    _ => None,
                },
                _ => None,
            })
        }
        _ => None,
    }
}

/// A member's name, whether it is optional, and its type as source text.
fn member<'s>(src: &'s str, m: &TSSignature) -> Option<(String, bool, Option<&'s str>)> {
    let TSSignature::TSPropertySignature(p) = m else { return None };
    let name = p.key.static_name()?.as_str()?.to_string();
    let ty = p.type_annotation.as_ref().map(|t| {
        let s = t.type_annotation.span();
        &src[s.start as usize..s.end as usize]
    });
    Some((name, p.optional, ty))
}

fn text(src: &str, span: oxc::span::Span) -> &str {
    &src[span.start as usize..span.end as usize]
}

/// An arrow or function expression's body: `(expression, true)` for `() => x`, the block for `() => { … }`.
fn body_of(e: &Expression) -> Option<(oxc::span::Span, bool)> {
    match e.without_parentheses() {
        Expression::ArrowFunctionExpression(f) => match f.get_expression() {
            Some(x) => Some((x.span(), true)),
            None => Some((f.body.span(), false)),
        },
        Expression::FunctionExpression(f) => f.body.as_ref().map(|b| (b.span, false)),
        _ => None,
    }
}

/// `effect { … }` in place of a call that runs a function as an effect, like `useEffect(fn)`.
/// With `once`, it runs once like React's `useEffect(fn, [])`: its reads are untracked.
fn effect(stmt: oxc::span::Span, call: &CallExpression, f: &Expression, once: bool, fix: &mut Vec<Edit>) -> bool {
    // An async function returns a promise, which an effect would call as its cleanup.
    let plain = match f.without_parentheses() {
        Expression::ArrowFunctionExpression(a) => a.params.items.is_empty() && !a.r#async,
        Expression::FunctionExpression(x) => x.params.items.is_empty() && !x.r#async && !x.generator,
        _ => false,
    };
    let Some((body, expression)) = body_of(f).filter(|_| plain) else { return false };
    let (start, end, b0, b1) = (stmt.start as usize, call.span.end as usize, body.start as usize, body.end as usize);
    let (head, tail) = match (expression, once) {
        (true, false) => ("effect { ", " }"),
        (true, true) => ("effect { return untrack(() => ", ") }"),
        (false, false) => ("effect {", "}"),
        (false, true) => ("effect { return untrack(() => {", "}) }"),
    };
    // A block body keeps its own braces' contents: the edits replace `useEffect(() => {` and `}, [])`.
    let (b0, b1) = if expression { (b0, b1) } else { (b0 + 1, b1 - 1) };
    fix.push(edit(start, b0, head));
    fix.push(edit(b1, end, tail));
    true
}
