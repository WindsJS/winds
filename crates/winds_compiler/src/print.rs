//! Parse #3: strips the types from the rewritten module and prints JavaScript.

use std::path::{Path, PathBuf};

use oxc::allocator::Allocator;
use oxc::codegen::{Codegen, CodegenOptions};
use oxc::parser::Parser;
use oxc::semantic::SemanticBuilder;
use oxc::transformer::{TransformOptions, Transformer};
use oxc_sourcemap::SourceMap;
use winds_syntax::{Diagnostic, Span};

use crate::diagnostics::from_oxc;

/// The JS and its map to `code`, or `None` after an error. The module parsed before
/// the rewrite, so a parse error here is a compiler bug.
pub fn js(code: &str, filename: &str, diags: &mut Vec<Diagnostic>) -> Option<(String, Option<SourceMap<'static>>)> {
    let alloc = Allocator::default();
    let mut parsed = Parser::new(&alloc, code, crate::ts()).parse();
    if !parsed.diagnostics.is_empty() {
        diags.extend(parsed.diagnostics.iter().map(|d| Diagnostic {
            code: "W0002",
            message: format!("Internal compiler error: {}", d.message),
            span: Span::default(),
            help: Some("Please report this with the file that caused it.".into()),
            fix: Vec::new(),
        }));
        return None;
    }
    let scoping = SemanticBuilder::new().build(&parsed.program).semantic.into_scoping();
    let ret = Transformer::new(&alloc, Path::new(filename), &TransformOptions::default())
        .build_with_scoping(scoping, &mut parsed.program);
    if !ret.diagnostics.is_empty() {
        diags.extend(ret.diagnostics.iter().map(|d| from_oxc(d, |_| 0)));
        return None;
    }
    let options = CodegenOptions { source_map_path: Some(PathBuf::from(filename)), ..CodegenOptions::default() };
    let printed = Codegen::new().with_options(options).build(&parsed.program);
    Some((printed.code, printed.map.map(SourceMap::into_owned)))
}
