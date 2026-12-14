//! What a user expression is, read without changing it.

use oxc::allocator::Allocator;
use oxc::ast::ast::{ChainElement, Expression};
use oxc::parser::Parser;
use oxc::span::SourceType;
use winds_syntax::Span;
use winds_syntax::js::{self, Tok};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Ident,
    Member,
    Function,
    Literal,
    /// Call, assignment, update: reads as a statement in a handler.
    Action,
    Other,
}

pub(crate) fn classify(text: &str) -> Kind {
    let alloc = Allocator::default();
    let Ok(e) = Parser::new(&alloc, text, SourceType::ts()).parse_expression() else {
        return Kind::Other;
    };
    match e.get_inner_expression() {
        Expression::Identifier(_) => Kind::Ident,
        Expression::StaticMemberExpression(_)
        | Expression::ComputedMemberExpression(_)
        | Expression::PrivateFieldExpression(_) => Kind::Member,
        Expression::ChainExpression(c) => match c.expression {
            ChainElement::CallExpression(_) => Kind::Action,
            _ => Kind::Member,
        },
        Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_) => Kind::Function,
        Expression::StringLiteral(_)
        | Expression::NumericLiteral(_)
        | Expression::BooleanLiteral(_)
        | Expression::NullLiteral(_)
        | Expression::BigIntLiteral(_) => Kind::Literal,
        Expression::TemplateLiteral(t) if t.expressions.is_empty() => Kind::Literal,
        Expression::CallExpression(_)
        | Expression::NewExpression(_)
        | Expression::AssignmentExpression(_)
        | Expression::UpdateExpression(_)
        | Expression::SequenceExpression(_)
        | Expression::AwaitExpression(_) => Kind::Action,
        _ => Kind::Other,
    }
}

pub(crate) fn is_ident(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && js::is_ident_start(b[0]) && b.iter().all(|&c| js::is_ident_char(c))
}

/// `callee(args)` → callee span (without `?.`) and argument spans.
pub(crate) fn split_call(b: &[u8], s: usize, e: usize) -> Option<(Span, Vec<Span>)> {
    if e == 0 || b[e - 1] != b')' {
        return None;
    }
    let lx = js::Lexer::new(&b[..e], s);
    let mut depth = 0i32;
    for (tok, ts, _) in lx {
        match tok {
            Tok::Punct(b'(') => {
                if depth == 0 && js::matching(&b[..e], ts) == Some(e - 1) {
                    let (cs, mut ce) = js::trim(b, s, ts);
                    if b[cs..ce].ends_with(b"?.") {
                        ce -= 2;
                    }
                    let (cs, ce) = js::trim(b, cs, ce);
                    let args = js::split_top(b, ts + 1, e - 1, b',')
                        .into_iter()
                        .map(|(a, z)| js::trim(b, a, z))
                        .filter(|(a, z)| a < z)
                        .map(|(a, z)| Span::new(a, z))
                        .collect();
                    return Some((Span::new(cs, ce), args));
                }
                depth += 1;
            }
            Tok::Punct(b'[' | b'{') => depth += 1,
            Tok::Punct(b')' | b']' | b'}') => depth -= 1,
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls() {
        let s = "row?.(a, f(b, c))";
        let (callee, args) = split_call(s.as_bytes(), 0, s.len()).unwrap();
        assert_eq!(callee.of(s), "row");
        assert_eq!(args.iter().map(|a| a.of(s)).collect::<Vec<_>>(), ["a", "f(b, c)"]);
        assert!(split_call(b"row", 0, 3).is_none());
    }

    #[test]
    fn expression_kinds() {
        assert_eq!(classify("save"), Kind::Ident);
        assert_eq!(classify("cart.add"), Kind::Member);
        assert_eq!(classify("() => n++"), Kind::Function);
        assert_eq!(classify("n++"), Kind::Action);
        assert_eq!(classify("onsave?.(todo)"), Kind::Action);
        assert_eq!(classify("'x'"), Kind::Literal);
        assert_eq!(classify("a + b"), Kind::Other);
    }
}
