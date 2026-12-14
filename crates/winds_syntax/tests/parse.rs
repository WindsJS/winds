//! Snapshot of the parse tree for every fixture in tests/fixtures.

#[test]
fn fixtures() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut paths: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    paths.sort();
    for path in paths {
        let src = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let doc = winds_syntax::parse(&src);
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        insta::assert_snapshot!(name, winds_syntax::dump(&doc, &src));
    }
}
