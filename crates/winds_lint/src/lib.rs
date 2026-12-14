//! Lint rules for `.winds` files, and the `check` and `fix` behind `winds check [--fix]`.
//!
//! Most rules catch habits from React, Vue, Svelte and Angular, and their fixes rewrite them
//! into Winds; the rest check accessibility. `check` joins the rules with the compiler's
//! diagnostics and the formatter, so one command reports everything wrong with a file.

mod fix;
mod rules;

use winds_syntax::Span;

pub use winds_syntax::{Diagnostic, Edit};

pub use winds_compiler::Options;

/// The lint rules' findings alone.
pub fn lint(src: &str) -> Vec<Diagnostic> {
    rules::run(src, &winds_syntax::parse(src))
}

/// Everything wrong with one file, in source order: syntax errors, compiler checks, lint rules,
/// and W0401 when the file is not formatted.
pub fn check(src: &str, opts: &Options) -> Vec<Diagnostic> {
    let mut out = winds_compiler::compile(src, opts).diagnostics;
    match winds_fmt::format(src) {
        Ok(code) if code != src => out.push(unformatted(src, code)),
        Ok(_) => {}
        Err(diags) => out.extend(diags),
    }
    let lints = lint(src);
    // A habit breaks the parse or the compile inside its own span or the text its fix replaces:
    // report the habit alone.
    let replaced = |d: &Diagnostic| {
        let within = |s: Span| !s.is_empty() && s.start <= d.span.start && d.span.end <= s.end;
        d.code != "W0401" && lints.iter().any(|l| within(l.span) || l.fix.iter().any(|e| within(e.span)))
    };
    out.retain(|d| !replaced(d));
    out.extend(lints);
    out.sort_by(|a, b| (a.span.start, a.span.end, a.code).cmp(&(b.span.start, b.span.end, b.code)));
    out.dedup_by(|a, b| a.code == b.code && a.span == b.span);
    out
}

/// Applies every safe fix, then formats the file. Returns the new source and the problems left in it.
pub fn fix(src: &str, opts: &Options) -> (String, Vec<Diagnostic>) {
    let mut code = src.to_string();
    // A fix can uncover another, like JSX that holds `className`, so fixes run in rounds.
    for _ in 0..10 {
        let doc = winds_syntax::parse(&code);
        let mut found = rules::run(&code, &doc);
        found.extend(doc.diagnostics.into_iter().filter(|d| !d.fix.is_empty()));
        match fix::apply(&code, &found) {
            Some(next) => code = next,
            None => break,
        }
    }
    if let Ok(formatted) = winds_fmt::format(&code) {
        code = formatted;
    }
    let left = check(&code, opts);
    (code, left)
}

/// W0401, on the first line that formatting changes. Its fix is the formatted file.
fn unformatted(src: &str, formatted: String) -> Diagnostic {
    let first = src.bytes().zip(formatted.bytes()).take_while(|(a, b)| a == b).count();
    let start = src[..first].rfind('\n').map_or(0, |i| i + 1);
    let end = src[start..].find('\n').map_or(src.len(), |i| start + i);
    Diagnostic {
        code: "W0401",
        message: "This file is not formatted".into(),
        span: Span::new(start, end),
        help: Some("Run `winds fmt`, or `winds check --fix`.".into()),
        fix: vec![Edit::new(Span::new(0, src.len()), formatted)],
    }
}
