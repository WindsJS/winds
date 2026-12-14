//! `{{ x }}`, the interpolation of Vue and Angular. In Winds it is an object literal holding `x`.

use winds_syntax::*;

use super::Lint;

pub fn run(l: &mut Lint, parts: &[Part]) {
    for part in parts {
        let Part::Expr(span) = *part else { continue };
        let code = span.of(l.src);
        let Some(inner) = code.strip_prefix('{').and_then(|c| c.strip_suffix('}')) else { continue };
        // `{{ a: 1 }}` is an object on purpose only where a value is wanted, never in text.
        if inner.trim().is_empty() {
            continue;
        }
        let (s, e) = (span.start as usize, span.end as usize);
        let fix = vec![Edit::new(Span::new(s, s + 1), ""), Edit::new(Span::new(e - 1, e), "")];
        let help = "Expressions take one pair of braces: `{count}`.";
        l.report("W0410", span, "Write `{x}`, not `{{ x }}`", help, fix);
    }
}
