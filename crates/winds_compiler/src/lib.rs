//! `.winds` → JavaScript for the DOM or for the server, plus scoped CSS. A file in `src/stores/` is a store.
//!
//! 1. `winds_syntax` splits the file and desugars keywords to same-length TS.
//! 2. `logic` (parse #1) reads the logic alone: imports, exports and reactive names.
//! 3. `template` turns markup into DOM code with user expressions copied verbatim.
//! 4. `module` joins both into one TS module that maps its offsets back to the source.
//! 5. `reactive` (parse #2) finds every reference to a reactive binding with oxc's
//!    semantic analysis, and makes it a `.v` read or write.
//! 6. `print` (parse #3) strips the types and prints JS.
//! 7. `sourcemap` carries the printer's map back through 5 and 4 to the source.
//!
//! `types` writes the same file as TypeScript for `tsc`, which `winds check` runs.

use std::collections::HashMap;

use oxc::span::SourceType;
use winds_syntax::Diagnostic;

pub mod css;
mod diagnostics;
mod logic;
mod module;
mod print;
mod reactive;
mod sourcemap;
mod store;
mod template;
mod types;

pub use diagnostics::explain;
use module::Module;
use template::{Code, Gen};
pub use types::{Types, types};

pub struct Options<'a> {
    /// Path of the file: names the component and seeds the CSS scope class.
    pub filename: &'a str,
    /// Name → import path, for components used without an import.
    pub auto_imports: &'a HashMap<String, String>,
    /// Dev server: a new version of the file re-renders its mounted instances and
    /// keeps their `state` by name.
    pub hmr: bool,
    /// Server rendering: the component returns its HTML as a string, with markers the client hydrates.
    pub ssr: bool,
}

#[derive(Debug, Default)]
pub struct Output {
    pub js: String,
    /// Source map v3 JSON from `js` to the `.winds` file.
    pub map: Option<String>,
    pub css: Option<String>,
    pub diagnostics: Vec<Diagnostic>,
}

/// All three parses read a TypeScript module.
fn ts() -> SourceType {
    SourceType::ts().with_module(true)
}

pub fn compile(src: &str, opts: &Options) -> Output {
    let doc = winds_syntax::parse(src);
    let mut out = Output { diagnostics: doc.diagnostics.clone(), ..Output::default() };
    if !out.diagnostics.is_empty() {
        return out;
    }
    let Some(analysis) = logic::analyze(&doc.logic, &mut out.diagnostics) else {
        return out;
    };
    let store = store::is_store(opts.filename);
    if store {
        store::check(&doc, src, &mut out.diagnostics);
        if !out.diagnostics.is_empty() {
            return out;
        }
    }

    let class = doc.style.as_ref().map(|_| css::class_name(opts.filename));
    let mut generator = Gen::new(src, &analysis.reactive, &analysis.foreign, class.clone(), opts.ssr);
    let body = if store { Code::default() } else { generator.component(&doc.nodes) };
    // Template errors skip their code, so the checks below still run.
    out.diagnostics.append(&mut generator.diags);

    let module = Module::new(&doc.logic, &analysis, &generator, &body, opts, store);
    let rewritten = reactive::rewrite(&module, &generator.components, opts.auto_imports, &mut out.diagnostics);
    let Some((rewritten, chunks)) = rewritten.filter(|_| out.diagnostics.is_empty()) else {
        return out;
    };
    let Some((js, printed)) = print::js(&rewritten, opts.filename, &mut out.diagnostics) else {
        return out;
    };
    out.map = printed.map(|m| sourcemap::compose(&m, &rewritten, &chunks, &module.segs, src, opts.filename));
    out.js = js;
    out.css = doc.style.as_ref().zip(class).map(|(s, c)| css::scope(s.content.of(src), &c));
    out
}
