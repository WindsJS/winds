//! Compiler throughput: each component fixture compiled for the browser, then for the server.
//! Run: cargo bench -p winds_compiler

use std::collections::HashMap;
use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use winds_compiler::{Options, compile};

fn throughput(c: &mut Criterion) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut files: Vec<(String, String)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        // errors.winds stops at its diagnostics, so it would measure less than a whole compile.
        .filter(|p| p.extension().is_some_and(|x| x == "winds") && !p.ends_with("errors.winds"))
        .map(|p| {
            (
                format!("src/components/{}", p.file_name().unwrap().to_string_lossy()),
                std::fs::read_to_string(&p).unwrap(),
            )
        })
        .collect();
    files.sort();
    let auto: HashMap<String, String> =
        ["TodoItem", "Card"].iter().map(|n| (n.to_string(), format!("/src/components/{n}.winds"))).collect();
    let mut group = c.benchmark_group("compile");
    group.throughput(Throughput::Elements(files.len() as u64));
    for (target, ssr) in [("dom", false), ("ssr", true)] {
        group.bench_function(target, |b| {
            b.iter(|| {
                for (filename, src) in &files {
                    black_box(compile(src, &Options { filename, auto_imports: &auto, hmr: false, ssr }));
                }
            })
        });
    }
    group.finish();
}

criterion_group!(benches, throughput);
criterion_main!(benches);
