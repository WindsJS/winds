//! Parser for `.winds` files.
//!
//! A file is split into logic (TypeScript with the `prop`/`state`/`derived`/`effect`
//! keywords), markup and one `<style>` block. Expressions stay as spans into the
//! source; the compiler hands them to oxc.

mod ast;
mod dump;
pub mod js;
mod logic;
mod markup;
pub mod whitespace;

pub use ast::*;
pub use dump::dump;
pub use logic::markup_starts;

pub fn parse(src: &str) -> Document {
    let mut diagnostics = Vec::new();
    let logic = logic::parse(src, &mut diagnostics);
    let (nodes, style) = markup::parse(src, logic.span.end as usize, &mut diagnostics);
    Document { logic, nodes, style, diagnostics }
}
