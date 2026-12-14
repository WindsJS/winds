//! A store is a `.winds` file in `src/stores/` with logic only. It compiles to one
//! object whose getters and setters read and write the top-level names.

use winds_syntax::whitespace::is_blank;
use winds_syntax::{DeclKind, Diagnostic, Document, Node};

use crate::diagnostics::error;

pub fn is_store(filename: &str) -> bool {
    let f = filename.replace('\\', "/");
    f.starts_with("src/stores/") || f.contains("/src/stores/")
}

/// Markup, a style or a prop has no place in a store; blank text and comments do no harm.
pub fn check(doc: &Document, src: &str, diags: &mut Vec<Diagnostic>) {
    let markup = doc.nodes.iter().find(|n| match n {
        Node::Text(t) => !is_blank(t, src),
        Node::Comment(_) => false,
        _ => true,
    });
    if let Some(span) = markup.map(Node::span).or(doc.style.as_ref().map(|s| s.span)) {
        diags.push(error(
            "W0317",
            "A store has no markup",
            span,
            "Move the markup into a component in src/components/, which can read the store.",
        ));
    }
    for d in doc.logic.decls.iter().filter(|d| matches!(d.kind, DeclKind::Prop { .. })) {
        diags.push(error(
            "W0318",
            "A store has no props",
            d.span,
            "Keep its data in `state`, and change it in functions.",
        ));
    }
}

/// `return { … }` with a getter for each top-level name, and a setter for each `state`.
pub fn members(names: &[(String, bool)]) -> String {
    let members: Vec<String> = names
        .iter()
        .map(|(name, state)| match state {
            true => format!("get {name}() {{ return {name} }}, set {name}($$v) {{ {name} = $$v }}"),
            false => format!("get {name}() {{ return {name} }}"),
        })
        .collect();
    format!("return {{ {} }};\n", members.join(", "))
}
