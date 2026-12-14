//! Snapshot of the JS, CSS and diagnostics compiled from every fixture in tests/fixtures, where
//! the files in tests/fixtures/stores compile as stores, then of each component's server build,
//! then of the TypeScript `winds check` type-checks.

use std::collections::HashMap;

#[test]
fn fixtures() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let list = |d: &std::path::Path| std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_file());
    let mut paths: Vec<_> = list(&dir).chain(list(&dir.join("stores"))).collect();
    paths.sort();
    let auto: HashMap<String, String> =
        ["TodoItem", "Card"].iter().map(|n| (n.to_string(), format!("/src/components/{n}.winds"))).collect();
    for path in paths {
        let src = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        let folder = if path.parent().unwrap().ends_with("stores") { "stores" } else { "components" };
        let filename = format!("src/{folder}/{name}.winds");
        let opts = winds_compiler::Options { filename: &filename, auto_imports: &auto, hmr: false, ssr: false };
        let out = winds_compiler::compile(&src, &opts);
        let server = winds_compiler::compile(&src, &winds_compiler::Options { ssr: true, ..opts });
        let errors = |o: &winds_compiler::Output| o.diagnostics.iter().map(|d| (d.code, d.span)).collect::<Vec<_>>();
        assert_eq!(errors(&server), errors(&out), "{name}: the server build reports other errors");
        let mut snap = out.js;
        if let Some(css) = out.css {
            snap += &format!("/* css */\n{css}\n");
        }
        for d in out.diagnostics {
            snap += &format!("{} {} `{}`\n", d.code, d.message, d.span.of(&src));
        }
        if folder == "components" && !server.js.is_empty() {
            snap += &format!("/* ssr */\n{}", server.js);
        }
        if let Some(types) = winds_compiler::types(&src, &filename, &auto) {
            // The logic is copied with its keywords desugared; markup is copied as it is.
            let markup = winds_syntax::parse(&src).logic.span.end as usize;
            for &(a, b, len) in types.segs.iter().filter(|s| s.1 >= markup) {
                assert_eq!(types.code[a..a + len], src[b..b + len], "{name}: a piece of the types is not its source");
            }
            snap += &format!("/* types */\n{}", types.code);
        }
        insta::assert_snapshot!(name, snap);
    }
}

/// The dev build of a component: `state` passes its name, and the file accepts hot updates.
#[test]
fn hmr() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/counter.winds");
    let src = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    let opts = winds_compiler::Options {
        filename: "src/components/counter.winds",
        auto_imports: &HashMap::new(),
        hmr: true,
        ssr: false,
    };
    let out = winds_compiler::compile(&src, &opts);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    insta::assert_snapshot!("counter_hmr", out.js);
}

/// The dev build of a store names its file and its states, so a new version keeps their values.
#[test]
fn store_hmr() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stores/cart.winds");
    let src = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    let opts = winds_compiler::Options {
        filename: "src/stores/cart.winds",
        auto_imports: &HashMap::new(),
        hmr: true,
        ssr: false,
    };
    let out = winds_compiler::compile(&src, &opts);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert!(out.js.contains(r#"let items = $.state([], "items");"#), "{}", out.js);
    assert!(out.js.contains(r#"}, "src/stores/cart.winds");"#), "{}", out.js);
    assert!(!out.js.contains("import.meta.hot"), "{}", out.js);
}
