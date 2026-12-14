//! JSX in markup expressions, a React habit: `{ok && <p/>}` becomes `@if`, a ternary becomes
//! `@if`/`@else`, `{xs.map((x) => <li key={x.id}/>)}` becomes `@for`, and a fragment `<>…</>`
//! becomes its children.

use oxc::allocator::Allocator;
use oxc::ast::ast::*;
use oxc::parser::Parser;
use oxc::span::{GetSpan, SourceType};
use winds_syntax::{Edit, Part, Text};

use super::{Lint, braced};

const HELP: &str = "Markup goes straight in the file; use `@if (…) { … }` and `@for (x of xs; key x.id) { … }` blocks.";

pub fn run(l: &mut Lint, t: &Text) {
    for part in &t.parts {
        match *part {
            Part::Expr(span) => {
                let alloc = Allocator::default();
                let code = span.of(l.src);
                let Ok(expr) = Parser::new(&alloc, code, SourceType::tsx()).parse_expression() else { continue };
                if let Some(markup) = markup(code, &expr) {
                    let fix = vec![Edit::new(braced(l.src, span), markup)];
                    l.report("W0408", span, "Winds markup is not JSX", HELP, fix);
                }
            }
            Part::Text(span) => {
                for (i, _) in span.of(l.src).match_indices("<>") {
                    let at = winds_syntax::Span::new(span.start as usize + i, span.start as usize + i + 2);
                    let fix = vec![Edit::new(at, "")];
                    l.report(
                        "W0408",
                        at,
                        "Winds has no fragments",
                        "Remove `<>` and `</>`: a file can hold many root nodes.",
                        fix,
                    );
                }
            }
        }
    }
}

/// The markup an expression renders, or `None` when it holds no JSX.
fn markup(code: &str, e: &Expression) -> Option<String> {
    match e.without_parentheses() {
        Expression::JSXElement(el) => Some(text(code, el.span).to_string()),
        Expression::JSXFragment(f) => {
            Some(code[f.opening_fragment.span.end as usize..f.closing_fragment.span.start as usize].to_string())
        }
        Expression::LogicalExpression(l) if l.operator == LogicalOperator::And => {
            Some(format!("@if ({}) {{{}}}", text(code, l.left.span()), markup(code, &l.right)?))
        }
        Expression::ConditionalExpression(c) => {
            markup(code, &c.consequent).or_else(|| markup(code, &c.alternate))?;
            Some(conditional(code, c))
        }
        Expression::CallExpression(call) => each(code, call),
        _ => None,
    }
}

/// `a ? <A/> : b ? <B/> : null` as `@if (a) {…} @else if (b) {…}`.
fn conditional(code: &str, c: &ConditionalExpression) -> String {
    let test = text(code, c.test.span());
    let (yes, no) = (branch(code, &c.consequent), &c.alternate);
    if yes.is_empty() {
        let simple = test.bytes().all(|b| b.is_ascii_alphanumeric() || b"_$.".contains(&b));
        let not = if simple { format!("!{test}") } else { format!("!({test})") };
        return format!("@if ({not}) {{{}}}", branch(code, no));
    }
    let head = format!("@if ({test}) {{{yes}}}");
    match no.without_parentheses() {
        Expression::ConditionalExpression(next) if markup(code, no).is_some() => {
            format!("{head} @else {}", &conditional(code, next)[1..])
        }
        _ if empty(no) => head,
        _ => format!("{head} @else {{{}}}", branch(code, no)),
    }
}

/// One side of a ternary: its markup, nothing for `null`, or the value as a `{…}` expression.
fn branch(code: &str, e: &Expression) -> String {
    if empty(e) {
        return String::new();
    }
    markup(code, e).unwrap_or_else(|| format!("{{{}}}", text(code, e.span())))
}

fn empty(e: &Expression) -> bool {
    match e.without_parentheses() {
        Expression::NullLiteral(_) => true,
        Expression::BooleanLiteral(b) => !b.value,
        Expression::StringLiteral(s) => s.value.is_empty(),
        Expression::Identifier(i) => i.name == "undefined",
        _ => false,
    }
}

/// `xs.map((x, i) => <li key={x.id}>…</li>)` as `@for (x of xs; key x.id; index i) {<li>…</li>}`.
fn each(code: &str, call: &CallExpression) -> Option<String> {
    let Expression::StaticMemberExpression(m) = call.callee.without_parentheses() else { return None };
    let [Argument::ArrowFunctionExpression(f)] = call.arguments.as_slice() else { return None };
    if m.property.name != "map" || f.params.items.is_empty() || f.params.items.len() > 2 || f.params.rest.is_some() {
        return None;
    }
    let body = match f.get_expression() {
        Some(e) => e,
        None => match f.body.as_function_body()?.statements.as_slice() {
            [Statement::ReturnStatement(r)] => r.argument.as_ref()?,
            _ => return None,
        },
    };
    let item = text(code, f.params.items[0].pattern.span());
    let mut head = format!("@for ({item} of {}", text(code, m.object.span()));
    let mut inner = markup(code, body)?;
    if let Expression::JSXElement(el) = body.without_parentheses()
        && let Some((key, attr)) = key(code, el)
    {
        head.push_str(&format!("; key {key}"));
        let at = (attr.start - el.span.start) as usize;
        let before = inner[..at].trim_end().len();
        inner.replace_range(before..(attr.end - el.span.start) as usize, "");
    }
    if let Some(index) = f.params.items.get(1) {
        let BindingPattern::BindingIdentifier(id) = &index.pattern else { return None };
        head.push_str(&format!("; index {}", id.name));
    }
    Some(format!("{head}) {{{inner}}}"))
}

/// The `key` attribute's expression and the attribute's span.
fn key(code: &str, el: &JSXElement) -> Option<(String, oxc::span::Span)> {
    el.opening_element.attributes.iter().find_map(|item| {
        let JSXAttributeItem::Attribute(a) = item else { return None };
        let JSXAttributeName::Identifier(name) = &a.name else { return None };
        if name.name != "key" {
            return None;
        }
        let key = match a.value.as_ref()? {
            JSXAttributeValue::StringLiteral(s) => text(code, s.span).to_string(),
            JSXAttributeValue::ExpressionContainer(c) => {
                let inner = text(code, c.span);
                inner[1..inner.len() - 1].trim().to_string()
            }
            _ => return None,
        };
        Some((key, a.span))
    })
}

fn text(code: &str, span: oxc::span::Span) -> &str {
    &code[span.start as usize..span.end as usize]
}
