//! Snapshot of the JS, CSS and diagnostics compiled from every fixture in tests/fixtures.

use std::collections::HashMap;

#[test]
fn fixtures() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut paths: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    paths.sort();
    let auto: HashMap<String, String> =
        ["TodoItem", "Card"].iter().map(|n| (n.to_string(), format!("/src/components/{n}.winds"))).collect();
    for path in paths {
        let src = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        let filename = format!("src/components/{name}.winds");
        let out = winds_compiler::compile(
            &src,
            &winds_compiler::Options { filename: &filename, auto_imports: &auto, hmr: false },
        );
        let mut snap = out.js;
        if let Some(css) = out.css {
            snap += &format!("/* css */\n{css}\n");
        }
        for d in out.diagnostics {
            snap += &format!("{} {} `{}`\n", d.code, d.message, d.span.of(&src));
        }
        insta::assert_snapshot!(name, snap);
    }
}

/// The dev build of a component: `state` passes its name, and the file accepts hot updates.
#[test]
fn hmr() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/counter.winds");
    let src = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    let opts =
        winds_compiler::Options { filename: "src/components/counter.winds", auto_imports: &HashMap::new(), hmr: true };
    let out = winds_compiler::compile(&src, &opts);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    insta::assert_snapshot!("counter_hmr", out.js);
}
