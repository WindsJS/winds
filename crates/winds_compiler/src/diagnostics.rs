//! Diagnostics: the compiler's own, and oxc's mapped back to the source.

use oxc::diagnostics::OxcDiagnostic;
use winds_syntax::{Diagnostic, Span};

pub fn error(code: &'static str, message: impl Into<String>, span: Span, help: &str) -> Diagnostic {
    Diagnostic { code, message: message.into(), span, help: Some(help.into()), fix: Vec::new() }
}

const ERRORS: &str = include_str!("../../../spec/ERRORS.md");

/// The section of `spec/ERRORS.md` that documents `code`, for `winds explain`.
pub fn explain(code: &str) -> Option<&'static str> {
    let start = ERRORS.find(&format!("\n## {code}:"))? + 1;
    let end = ERRORS[start..].find("\n## ").map_or(ERRORS.len(), |e| start + e);
    Some(ERRORS[start..end].trim_end())
}

/// An oxc diagnostic, with its offsets mapped back to the source by `map`.
pub fn from_oxc(d: &OxcDiagnostic, map: impl Fn(usize) -> usize) -> Diagnostic {
    let span = d.labels.first().map_or(Span::default(), |l| {
        let (offset, len) = (l.offset() as usize, l.len() as usize);
        let start = map(offset);
        Span::new(start, map(offset + len).max(start))
    });
    Diagnostic {
        code: "W0001",
        message: d.message.to_string(),
        span,
        help: d.help.as_ref().map(|h| h.to_string()),
        fix: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::explain;

    fn rust_files(dir: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap().map(Result::unwrap) {
            let path = entry.path();
            if path.is_dir() {
                rust_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(std::fs::read_to_string(path).unwrap());
            }
        }
    }

    #[test]
    fn every_code_is_explained() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut sources = Vec::new();
        for krate in std::fs::read_dir(crates).unwrap().map(Result::unwrap) {
            let src = krate.path().join("src");
            if src.is_dir() {
                rust_files(&src, &mut sources);
            }
        }
        let mut missing = Vec::new();
        for src in &sources {
            // Tests may hold made-up codes; only the code before them emits diagnostics.
            let src = src.split("#[cfg(test)]").next().unwrap();
            let b = src.as_bytes();
            for (i, _) in src.match_indices("\"W") {
                let digits = b.get(i + 2..i + 6).is_some_and(|d| d.iter().all(u8::is_ascii_digit));
                if digits && b.get(i + 6) == Some(&b'"') && explain(&src[i + 1..i + 6]).is_none() {
                    missing.push(src[i + 1..i + 6].to_string());
                }
            }
        }
        assert!(missing.is_empty(), "codes without a section in spec/ERRORS.md: {missing:?}");
        assert!(explain("W0304").unwrap().starts_with("## W0304: Assigning a derived value"));
        assert_eq!(explain("W9999"), None);
    }
}
