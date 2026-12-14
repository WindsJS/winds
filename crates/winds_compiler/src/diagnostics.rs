//! Diagnostics: the compiler's own, and oxc's mapped back to the source.

use oxc::diagnostics::OxcDiagnostic;
use winds_syntax::{Diagnostic, Span};

pub fn error(code: &'static str, message: impl Into<String>, span: Span, help: &str) -> Diagnostic {
    Diagnostic { code, message: message.into(), span, help: Some(help.into()) }
}

/// An oxc diagnostic, with its offsets mapped back to the source by `map`.
pub fn from_oxc(d: &OxcDiagnostic, map: impl Fn(usize) -> usize) -> Diagnostic {
    let span = d.labels.first().map_or(Span::default(), |l| {
        let (offset, len) = (l.offset() as usize, l.len() as usize);
        let start = map(offset);
        Span::new(start, map(offset + len).max(start))
    });
    Diagnostic { code: "W0001", message: d.message.to_string(), span, help: d.help.as_ref().map(|h| h.to_string()) }
}
