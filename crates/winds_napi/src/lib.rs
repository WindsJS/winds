//! Node-API bindings used by the Vite plugin and the CLI.
use std::collections::HashMap;

use napi_derive::napi;

#[napi(object)]
pub struct Diagnostic {
    /// Stable code, e.g. `W0304`.
    pub code: String,
    pub message: String,
    pub help: Option<String>,
    /// 1-based line of the start.
    pub line: u32,
    /// 0-based column of the start, in UTF-16 units like JS strings and LSP.
    pub column: u32,
    /// Byte offsets into the source.
    pub start: u32,
    pub end: u32,
    /// `winds check --fix` can rewrite it.
    pub fixable: bool,
    /// The edits that fix it, applied together; empty when no fix is safe.
    pub fix: Vec<Edit>,
}

/// Text that replaces the bytes from `start` to `end` of the source.
#[napi(object)]
pub struct Edit {
    pub start: u32,
    pub end: u32,
    pub text: String,
}

#[napi(object)]
pub struct Output {
    pub js: String,
    /// Source map v3 JSON from `js` to the source.
    pub map: Option<String>,
    pub css: Option<String>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Compiles one `.winds` file. `filename` should be root-relative with `/` so CSS hashes are stable.
/// `autoImports` maps component names to import paths. `hmr` adds hot updates for the dev server.
/// `ssr` compiles for the server: the component returns its HTML.
#[napi(catch_unwind)]
pub fn compile(
    source: String,
    filename: String,
    auto_imports: Option<HashMap<String, String>>,
    hmr: Option<bool>,
    ssr: Option<bool>,
) -> Output {
    let auto_imports = auto_imports.unwrap_or_default();
    let opts = winds_compiler::Options {
        filename: &filename,
        auto_imports: &auto_imports,
        hmr: hmr.unwrap_or(false),
        ssr: ssr.unwrap_or(false),
    };
    let out = winds_compiler::compile(&source, &opts);
    let diagnostics = out.diagnostics.into_iter().map(|d| diagnostic(&source, d)).collect();
    Output { js: out.js, map: out.map, css: out.css, diagnostics }
}

#[napi(object)]
pub struct Formatted {
    /// The formatted source, absent when the file has errors.
    pub code: Option<String>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Formats one `.winds` file. A file with errors gets diagnostics instead, and stays as it is.
#[napi(catch_unwind)]
pub fn format(source: String) -> Formatted {
    match winds_fmt::format(&source) {
        Ok(code) => Formatted { code: Some(code), diagnostics: Vec::new() },
        Err(diags) => {
            Formatted { code: None, diagnostics: diags.into_iter().map(|d| diagnostic(&source, d)).collect() }
        }
    }
}

/// Everything wrong with one file: syntax, compiler checks, lint rules and formatting.
#[napi(catch_unwind)]
pub fn check(source: String, filename: String, auto_imports: Option<HashMap<String, String>>) -> Vec<Diagnostic> {
    let auto_imports = auto_imports.unwrap_or_default();
    let opts = winds_lint::Options { filename: &filename, auto_imports: &auto_imports, hmr: false, ssr: false };
    winds_lint::check(&source, &opts).into_iter().map(|d| diagnostic(&source, d)).collect()
}

#[napi(object)]
pub struct Fixed {
    /// The file with every safe fix applied, formatted when it parses.
    pub code: String,
    /// The problems left in `code`.
    pub diagnostics: Vec<Diagnostic>,
}

/// Applies every safe fix to one file, then formats it.
#[napi(catch_unwind)]
pub fn fix(source: String, filename: String, auto_imports: Option<HashMap<String, String>>) -> Fixed {
    let auto_imports = auto_imports.unwrap_or_default();
    let opts = winds_lint::Options { filename: &filename, auto_imports: &auto_imports, hmr: false, ssr: false };
    let (code, left) = winds_lint::fix(&source, &opts);
    let diagnostics = left.into_iter().map(|d| diagnostic(&code, d)).collect();
    Fixed { code, diagnostics }
}

fn diagnostic(source: &str, d: winds_syntax::Diagnostic) -> Diagnostic {
    let mut at = (d.span.start as usize).min(source.len());
    while !source.is_char_boundary(at) {
        at -= 1;
    }
    let before = &source[..at];
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    Diagnostic {
        code: d.code.to_string(),
        message: d.message,
        help: d.help,
        line: before.matches('\n').count() as u32 + 1,
        column: before[line_start..].encode_utf16().count() as u32,
        start: d.span.start,
        end: d.span.end,
        fixable: !d.fix.is_empty(),
        fix: d.fix.into_iter().map(|e| Edit { start: e.span.start, end: e.span.end, text: e.text }).collect(),
    }
}

#[napi(object)]
pub struct Types {
    /// TypeScript that `tsc` checks in place of the file.
    pub code: String,
    /// `[offset in code, offset in source, length]` in bytes, three numbers per piece copied from the source.
    pub segs: Vec<u32>,
}

/// One `.winds` file as TypeScript for `winds check` to type-check, or nothing when it does not parse.
/// `autoImports` maps names to paths TypeScript resolves, such as `~/components/Card.winds`.
#[napi(catch_unwind)]
pub fn types(source: String, filename: String, auto_imports: Option<HashMap<String, String>>) -> Option<Types> {
    let out = winds_compiler::types(&source, &filename, &auto_imports.unwrap_or_default())?;
    let segs = out.segs.into_iter().flat_map(|(a, b, c)| [a as u32, b as u32, c as u32]).collect();
    Some(Types { code: out.code, segs })
}

/// The language reference written for AI agents, `spec/llms.txt`.
#[napi]
pub fn docs() -> String {
    include_str!("../../../spec/llms.txt").to_string()
}

/// The documentation of a diagnostic code from `spec/ERRORS.md`, for `winds explain`.
#[napi]
pub fn explain(code: String) -> Option<String> {
    winds_compiler::explain(&code).map(str::to_string)
}
