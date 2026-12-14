//! The logic section. dprint formats its plain TypeScript form, where every keyword is
//! `let` or a bare block; then each keyword goes back to the declaration or block it
//! started, found by its place in source order, which formatting keeps.

use oxc::allocator::Allocator;
use oxc::ast::ast::{BlockStatement, VariableDeclaration};
use oxc::ast_visit::{Visit, walk};
use oxc::parser::{ParseOptions, Parser};
use oxc::span::{GetSpan, SourceType};
use winds_syntax::{DeclKind, Diagnostic, Logic, Span};

use crate::embed::Ts;
use crate::internal;

/// Starts of the declarations and blocks, in source order.
#[derive(Default)]
struct Marks {
    /// Declaration start and its first binding's span.
    decls: Vec<(u32, oxc::span::Span)>,
    blocks: Vec<u32>,
}

impl<'a> Visit<'a> for Marks {
    fn visit_variable_declaration(&mut self, it: &VariableDeclaration<'a>) {
        let id = it.declarations.first().map_or(it.span, |d| d.id.span());
        self.decls.push((it.span.start, id));
        walk::walk_variable_declaration(self, it);
    }

    fn visit_block_statement(&mut self, it: &BlockStatement<'a>) {
        self.blocks.push(it.span.start);
        walk::walk_block_statement(self, it);
    }
}

fn marks(code: &str) -> Result<Marks, Vec<Diagnostic>> {
    let alloc = Allocator::default();
    let options = ParseOptions { allow_return_outside_function: true, ..ParseOptions::default() };
    let ret = Parser::new(&alloc, code, SourceType::ts().with_module(true)).with_options(options).parse();
    if !ret.diagnostics.is_empty() {
        return Err(ret.diagnostics.iter().map(syntax_error).collect());
    }
    let mut m = Marks::default();
    m.visit_program(&ret.program);
    Ok(m)
}

pub fn format(logic: &Logic, src: &str, ts: &mut Ts) -> Result<String, Vec<Diagnostic>> {
    let code = &logic.code;
    let before = marks(code)?;
    // Which declaration or block each keyword starts, by index.
    let mut keys = Vec::new();
    for d in &logic.decls {
        let found = if d.kind == DeclKind::Effect {
            let brace = code[d.span.end as usize..].find('{').map(|i| d.span.end + i as u32);
            before.blocks.iter().position(|&b| Some(b) == brace)
        } else {
            before.decls.iter().position(|&(s, _)| s == d.span.start)
        };
        keys.push((d.kind, found.ok_or_else(|| vec![internal("a keyword the formatter could not place")])?));
    }

    // shortcut: code dprint cannot read stays as written, until dprint reads all that oxc does.
    let Ok(out) = ts.module(code, 100) else { return Ok(logic.span.of(src).trim_end().to_string()) };
    let after = marks(&out).map_err(|_| vec![internal("dprint produced invalid TypeScript")])?;
    if after.decls.len() != before.decls.len() || after.blocks.len() != before.blocks.len() {
        return Err(vec![internal("dprint changed the declarations")]);
    }
    // (offset, bytes to drop, text to insert), applied from the end.
    let mut edits: Vec<(u32, u32, &str)> = Vec::new();
    for (kind, i) in keys {
        let (start, id) = after.decls.get(i).copied().unwrap_or_default();
        match kind {
            DeclKind::Effect => edits.push((after.blocks[i], 0, "effect ")),
            DeclKind::State => edits.push((start, 3, "state")),
            DeclKind::Derived => edits.push((start, 3, "derived")),
            DeclKind::Prop { optional, rest } => {
                edits.push((start, 3, "prop"));
                if rest {
                    edits.push((id.start, 0, "..."));
                }
                if optional {
                    edits.push((id.end, 0, "?"));
                }
            }
        }
    }
    edits.sort_by_key(|&(at, ..)| std::cmp::Reverse(at));
    let mut out = out;
    for (at, len, text) in edits {
        out.replace_range(at as usize..(at + len) as usize, text);
    }
    Ok(out.trim_end().to_string())
}

fn syntax_error(e: &oxc::diagnostics::OxcDiagnostic) -> Diagnostic {
    let span = e.labels.first().map_or(Span::default(), |l| Span { start: l.offset(), end: l.offset() + l.len() });
    Diagnostic {
        code: "W0001",
        message: e.message.to_string(),
        span,
        help: e.help.as_ref().map(|h| h.to_string()),
        fix: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(src: &str) -> String {
        format(&winds_syntax::parse(src).logic, src, &mut Ts::default()).unwrap()
    }

    #[test]
    fn keywords_survive_formatting() {
        let src = "prop  title='x'\nprop onsave? : ()=>void\nprop ...rest\nstate n:number=0\nderived d=n*2\n\
                   function f(){ state s=1;effect {console.log(s)} }\neffect   {  return ()=>n }\n\n<p>{n}</p>";
        assert_eq!(
            run(src),
            "prop title = 'x'\nprop onsave?: () => void\nprop ...rest\nstate n: number = 0\nderived d = n * 2\n\
             function f() {\n  state s = 1\n  effect {\n    console.log(s)\n  }\n}\neffect {\n  return () => n\n}"
        );
    }

    #[test]
    fn syntax_errors_point_at_the_source() {
        let src = "state x = (\n\n<p/>";
        let err = format(&winds_syntax::parse(src).logic, src, &mut Ts::default()).unwrap_err();
        assert_eq!(err[0].code, "W0001");
    }
}
