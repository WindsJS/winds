//! The `<template>` wrapper of a Vue single-file component. Its `<script>` wrapper is a parse
//! error with its own fix (W0217).

use winds_syntax::*;

use super::{Lint, tags};

pub fn run(l: &mut Lint, doc: &Document) {
    for n in &doc.nodes {
        let Node::Element(e) = n else { continue };
        let plain = e.attrs.iter().all(|a| super::name(a) == Some("lang"));
        if e.name != "template" || !plain {
            continue;
        }
        let fix =
            tags(l.src, e).map(|(open, close)| vec![Edit::new(open, ""), Edit::new(close, "")]).unwrap_or_default();
        let help = "A .winds file holds its markup at the top level, after the logic.";
        l.report("W0418", e.name_span, "Winds has no <template> wrapper", help, fix);
    }
}
