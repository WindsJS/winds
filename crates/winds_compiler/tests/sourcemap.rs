//! The source map points each piece of user code in the JS back at the `.winds` file.

use std::collections::HashMap;

use oxc_sourcemap::SourceMap;

const SRC: &str = "import { greet } from './greet'
state count = 0
state name = greet()

<button onclick={count++}>{count}</button>
<p title=\"สวัสดี\">{name}</p>
";

/// The source line and UTF-16 column that the JS at the first `needle` comes from.
fn origin(js: &str, map: &SourceMap, needle: &str) -> Option<(u32, u32)> {
    let at = js.find(needle).unwrap_or_else(|| panic!("`{needle}` is not in\n{js}"));
    let line_start = js[..at].rfind('\n').map_or(0, |i| i + 1);
    let (line, col) = (js[..at].matches('\n').count() as u32, js[line_start..at].encode_utf16().count() as u32);
    let token = map.lookup_token(&map.generate_lookup_table(), line, col)?;
    token.get_source_id().map(|_| (token.get_src_line(), token.get_src_col()))
}

#[test]
fn maps_js_back_to_the_source() {
    let out = winds_compiler::compile(
        SRC,
        &winds_compiler::Options { filename: "src/App.winds", auto_imports: &HashMap::new(), hmr: false, ssr: false },
    );
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let map = SourceMap::from_json_string(out.map.as_deref().expect("a map")).unwrap();
    assert_eq!(map.get_sources().collect::<Vec<_>>(), [Some("src/App.winds")]);
    assert_eq!(map.get_source_contents().collect::<Vec<_>>(), [Some(SRC)]);

    // A hoisted import, a declaration in the logic, an event handler and a text expression.
    assert_eq!(origin(&out.js, &map, "import { greet }"), Some((0, 0)));
    assert_eq!(origin(&out.js, &map, "greet()"), Some((2, 13)));
    assert_eq!(origin(&out.js, &map, "count.v++"), Some((4, 17)));
    // Columns count UTF-16 units: the Thai title is 6 units and 18 bytes.
    assert_eq!(origin(&out.js, &map, "name.v"), Some((5, 19)));
}
