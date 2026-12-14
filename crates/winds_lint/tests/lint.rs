//! Snapshot of what `check` reports for each fixture, the file `fix` makes of it, and the problems left.

use std::collections::HashMap;

#[test]
fn fixtures() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut paths: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    paths.sort();
    let auto = HashMap::new();
    for path in paths {
        let src = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        let filename = format!("src/components/{name}.winds");
        let opts = winds_lint::Options { filename: &filename, auto_imports: &auto, hmr: false, ssr: false };
        let mut snap = String::new();
        for d in winds_lint::check(&src, &opts) {
            snap += &line(&d, &src);
        }
        let (fixed, left) = winds_lint::fix(&src, &opts);
        snap += "--- fixed\n";
        snap += &fixed;
        snap += "--- left\n";
        for d in &left {
            snap += &line(d, &fixed);
        }
        assert_eq!(winds_lint::fix(&fixed, &opts).0, fixed, "{name}: a second fix changed the file");
        insta::assert_snapshot!(name, snap);
    }
}

fn line(d: &winds_lint::Diagnostic, src: &str) -> String {
    let at = d.span.of(src).lines().next().unwrap_or("");
    let fix = if d.fix.is_empty() { "" } else { " [fix]" };
    format!("{} {}{fix} `{at}`\n", d.code, d.message)
}
