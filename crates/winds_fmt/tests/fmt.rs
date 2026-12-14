//! Snapshots of the formatted fixtures, and two promises checked on every `.winds` file in the
//! repo: formatting twice changes nothing, and the formatted file compiles to the same code.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().unwrap() != "node_modules" {
                files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "winds") {
            out.push(path);
        }
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

#[test]
fn fixtures() {
    let mut paths = Vec::new();
    files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"), &mut paths);
    paths.sort();
    for path in paths {
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        let out = match winds_fmt::format(&read(&path)) {
            Ok(code) => code,
            Err(diags) => diags.iter().map(|d| format!("{} {}\n", d.code, d.message)).collect(),
        };
        insta::assert_snapshot!(name, out);
    }
}

#[test]
fn formatting_keeps_the_compiled_code() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut paths = Vec::new();
    for dir in [
        "crates/winds_fmt/tests/fixtures",
        "crates/winds_compiler/tests/fixtures",
        "crates/winds_syntax/tests/fixtures",
        "examples",
    ] {
        files(&root.join(dir), &mut paths);
    }
    assert!(paths.len() > 5);
    let auto: HashMap<String, String> =
        ["TodoItem", "Card"].iter().map(|n| (n.to_string(), format!("/src/components/{n}.winds"))).collect();
    let options =
        winds_compiler::Options { filename: "src/components/App.winds", auto_imports: &auto, hmr: false, ssr: false };
    let css = |c: Option<String>| c.and_then(|c| malva::format_text(&c, malva::Syntax::Css, &Default::default()).ok());
    for path in paths {
        let src = read(&path);
        let Ok(once) = winds_fmt::format(&src) else {
            // Only files with syntax errors may fail, and the compiler must reject them too.
            assert!(!winds_compiler::compile(&src, &options).diagnostics.is_empty(), "{}", path.display());
            continue;
        };
        let twice = winds_fmt::format(&once).unwrap_or_else(|d| panic!("{}: {d:?}", path.display()));
        assert_eq!(once, twice, "not idempotent: {}", path.display());
        let (a, b) = (winds_compiler::compile(&src, &options), winds_compiler::compile(&once, &options));
        assert_eq!(a.js, b.js, "compiles differently: {}", path.display());
        assert_eq!(css(a.css), css(b.css), "styles differently: {}", path.display());
    }
}
