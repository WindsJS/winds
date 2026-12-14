//! Code inside a component: TypeScript through dprint, CSS through malva.

use std::collections::HashMap;
use std::path::Path;

use dprint_plugin_typescript::configuration::{
    Configuration, ConfigurationBuilder, OperatorPosition, QuoteStyle, Semicolons, SortOrder, UseBraces, UseParentheses,
};
use dprint_plugin_typescript::{FormatMemory, FormatTextOptions, format_text};
use oxc::allocator::Allocator;
use oxc::ast::ast::{Expression, Statement};
use oxc::parser::{ParseOptions, Parser};
use oxc::span::SourceType;

/// dprint with the Winds style, one configuration per line width.
#[derive(Default)]
pub struct Ts {
    memory: FormatMemory,
    configs: HashMap<u32, Configuration>,
}

impl Ts {
    pub fn module(&mut self, code: &str, width: u32) -> Result<String, String> {
        let config = self.configs.entry(width).or_insert_with(|| {
            ConfigurationBuilder::new()
                .line_width(width)
                .indent_width(2)
                .quote_style(QuoteStyle::AlwaysSingle)
                .semicolons(Semicolons::Asi)
                .binary_expression_operator_position(OperatorPosition::SameLine)
                .conditional_expression_operator_position(OperatorPosition::NextLine)
                .arrow_function_use_parentheses(UseParentheses::Force)
                // Moving a statement could move a block the keyword pass looks for.
                .use_braces(UseBraces::Maintain)
                // Reordered imports would run their side effects in another order.
                .module_sort_import_declarations(SortOrder::Maintain)
                .module_sort_export_declarations(SortOrder::Maintain)
                .build()
        });
        let options = FormatTextOptions {
            path: Path::new("component.ts"),
            extension: None,
            text: code,
            config,
            external_formatter: None,
            memory: &self.memory,
        };
        format_text(options).map(|out| out.unwrap_or_else(|| code.to_string())).map_err(|e| e.to_string())
    }

    /// One expression, or `None` to keep it as written.
    pub fn expr(&mut self, src: &str, width: u32) -> Option<String> {
        // The newline keeps a trailing `// comment` from swallowing the `)`.
        let out = self.module(&format!("({src}\n)"), width).ok()?;
        let out = out.trim_end();
        let out = out.strip_prefix(';').unwrap_or(out);
        let alloc = Allocator::default();
        let ret = Parser::new(&alloc, out, SourceType::ts()).parse();
        if !ret.diagnostics.is_empty() {
            return None;
        }
        let code = match (ret.program.directives.as_slice(), ret.program.body.as_slice()) {
            // A lone string literal parses as a directive.
            ([_], []) => out,
            ([], [Statement::ExpressionStatement(stmt)]) => match &stmt.expression {
                // dprint keeps the parentheses only where a statement needs them.
                Expression::ParenthesizedExpression(p) if p.span.start == 0 && p.span.end as usize == out.len() => {
                    &out[1..out.len() - 1]
                }
                _ => out,
            },
            _ => return None,
        };
        // dprint puts an expression that ends in a `// comment` on its own lines.
        match code.strip_prefix('\n') {
            Some(inner) if !inner.contains('`') => {
                Some(inner.lines().map(|l| l.strip_prefix("  ").unwrap_or(l)).collect::<Vec<_>>().join("\n"))
            }
            Some(_) => None,
            None => Some(code.to_string()),
        }
    }

    /// A parameter list, as in `@snippet row(item: Item)`, or `None` to keep it as written.
    pub fn params(&mut self, src: &str, width: u32) -> Option<String> {
        let out = self.module(&format!("function f({src}) {{}}"), width).ok()?;
        let inner = out.trim_end().strip_prefix("function f(")?.strip_suffix(") {}")?;
        (!inner.contains('\n')).then(|| inner.to_string())
    }
}

/// Code kept as written, for what dprint cannot format, such as a handler's statement list.
pub fn verbatim(src: &str) -> String {
    close(src.trim())
}

/// A `// comment` at the end would swallow the `}` after the code, so it gets a newline.
pub fn close(code: &str) -> String {
    let mut out = code.to_string();
    if ends_in_line_comment(code) {
        out.push('\n');
    }
    out
}

pub fn ends_in_line_comment(code: &str) -> bool {
    if !code.contains("//") {
        return false;
    }
    // As an expression, then as statements.
    for (wrapped, offset) in [(format!("({code}\n)"), 1), (format!("{code}\n"), 0)] {
        let alloc = Allocator::default();
        let options = ParseOptions { allow_return_outside_function: true, ..ParseOptions::default() };
        let ret = Parser::new(&alloc, &wrapped, SourceType::ts()).with_options(options).parse();
        if ret.diagnostics.is_empty() {
            return ret
                .program
                .comments
                .last()
                .is_some_and(|c| c.is_line() && c.span.end as usize == offset + code.len());
        }
    }
    code.lines().last().is_some_and(|l| l.contains("//"))
}

/// A style block's CSS, or `None` when malva cannot parse it.
pub fn css(code: &str, width: usize) -> Option<String> {
    let mut options = malva::config::FormatOptions::default();
    options.layout.print_width = width;
    malva::format_text(code, malva::Syntax::Css, &options).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expressions_lose_only_the_wrapper() {
        let mut ts = Ts::default();
        let mut e = |s: &str| ts.expr(s, 80);
        assert_eq!(e("count++").as_deref(), Some("count++"));
        assert_eq!(e("a+b").as_deref(), Some("a + b"));
        assert_eq!(e("{color:\"red\"}").as_deref(), Some("{ color: 'red' }"));
        assert_eq!(e("(()=>1)()").as_deref(), Some("(() => 1)()"));
        assert_eq!(e("\"x\"").as_deref(), Some("'x'"));
        assert_eq!(e("() => { a(); b() }").as_deref(), Some("() => {\n  a()\n  b()\n}"));
        assert_eq!(e("a // why\n").as_deref(), Some("a // why"));
        assert_eq!(e("'http://x'").as_deref(), Some("'http://x'"));
        assert_eq!(e("a(); b()"), None);
        assert_eq!(e(""), None);
    }

    #[test]
    fn params_and_css() {
        let mut ts = Ts::default();
        assert_eq!(ts.params("{id,name}", 80).as_deref(), Some("{ id, name }"));
        assert_eq!(ts.params("item:Item, i", 80).as_deref(), Some("item: Item, i"));
        assert_eq!(css(".a{color:red}", 80).as_deref(), Some(".a {\n  color: red;\n}\n"));
        assert_eq!(verbatim(" a(); b() // c "), "a(); b() // c\n");
    }
}
