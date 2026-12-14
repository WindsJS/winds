//! Parser for `.winds` files.
//!
//! A file is split into logic (TypeScript with the `prop`/`state`/`derived`/`effect`
//! keywords), markup and one `<style>` block. Expressions stay as spans into the
//! source; the compiler hands them to oxc.

mod ast;
pub mod js;
mod logic;
mod markup;

pub use ast::*;
pub use logic::markup_starts;

pub fn parse(src: &str) -> Document {
    let mut diagnostics = Vec::new();
    let logic = logic::parse(src, &mut diagnostics);
    let (nodes, style) = markup::parse(src, logic.span.end as usize, &mut diagnostics);
    Document { logic, nodes, style, diagnostics }
}

/// Readable tree for tests and debugging.
pub fn dump(doc: &Document, src: &str) -> String {
    let mut out = String::new();
    for d in &doc.logic.decls {
        let kind = match d.kind {
            DeclKind::Prop { optional: true, .. } => "prop?",
            DeclKind::Prop { rest: true, .. } => "prop...",
            DeclKind::Prop { .. } => "prop",
            DeclKind::State => "state",
            DeclKind::Derived => "derived",
            DeclKind::Effect => "effect",
        };
        out += &format!("decl {kind} @{}\n", d.span.start);
    }
    dump_nodes(&doc.nodes, src, 0, &mut out);
    if let Some(s) = &doc.style {
        out += &format!("style {:?}\n", s.content.of(src).trim());
    }
    for d in &doc.diagnostics {
        out += &format!("{} {} @{}..{}\n", d.code, d.message, d.span.start, d.span.end);
    }
    out
}

fn parts(parts: &[Part], src: &str) -> String {
    parts
        .iter()
        .map(|p| match p {
            Part::Text(s) => format!("{:?}", s.of(src)),
            Part::Expr(s) => format!("{{{}}}", s.of(src)),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn dump_nodes(nodes: &[Node], src: &str, depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth);
    for node in nodes {
        match node {
            Node::Text(t) => {
                if t.span.of(src).trim().is_empty() {
                    continue;
                }
                *out += &format!("{pad}text {}\n", parts(&t.parts, src));
            }
            Node::Comment(_) => *out += &format!("{pad}comment\n"),
            Node::Element(e) => {
                let attrs: Vec<String> = e
                    .attrs
                    .iter()
                    .map(|a| match &a.kind {
                        AttrKind::Named { name, value, .. } => match value {
                            AttrValue::None => name.clone(),
                            AttrValue::Text(s) => format!("{name}={:?}", s.of(src)),
                            AttrValue::Expr(s) => format!("{name}={{{}}}", s.of(src)),
                            AttrValue::Parts(p) => format!("{name}=[{}]", parts(p, src)),
                        },
                        AttrKind::Shorthand(s) => format!("{{{}}}", s.of(src)),
                        AttrKind::Spread(s) => format!("{{...{}}}", s.of(src)),
                    })
                    .collect();
                *out += &format!("{pad}<{}{}{}>\n", e.name, if attrs.is_empty() { "" } else { " " }, attrs.join(" "));
                dump_nodes(&e.children, src, depth + 1, out);
            }
            Node::If(b) => {
                for (i, br) in b.branches.iter().enumerate() {
                    let head = match (i, br.test) {
                        (0, Some(t)) => format!("@if ({})", t.of(src)),
                        (_, Some(t)) => format!("@else if ({})", t.of(src)),
                        (_, None) => "@else".into(),
                    };
                    *out += &format!("{pad}{head}\n");
                    dump_nodes(&br.body, src, depth + 1, out);
                }
            }
            Node::For(f) => {
                *out += &format!("{pad}@for ({} of {}", f.item.of(src), f.list.of(src));
                if let Some(k) = f.key {
                    *out += &format!("; key {}", k.of(src));
                }
                if let Some(i) = f.index {
                    *out += &format!("; index {}", i.of(src));
                }
                *out += ")\n";
                dump_nodes(&f.body, src, depth + 1, out);
                if let Some(e) = &f.empty {
                    *out += &format!("{pad}@empty\n");
                    dump_nodes(e, src, depth + 1, out);
                }
            }
            Node::Switch(s) => {
                *out += &format!("{pad}@switch ({})\n", s.subject.of(src));
                for c in &s.cases {
                    if c.tests.is_empty() {
                        *out += &format!("{pad}  @default\n");
                    } else {
                        let t: Vec<_> = c.tests.iter().map(|t| t.of(src)).collect();
                        *out += &format!("{pad}  @case ({})\n", t.join(" | "));
                    }
                    dump_nodes(&c.body, src, depth + 2, out);
                }
            }
            Node::Await(a) => {
                *out += &format!("{pad}@await ({})\n", a.promise.of(src));
                dump_nodes(&a.pending, src, depth + 1, out);
                for (word, part) in [("then", &a.then), ("catch", &a.catch)] {
                    if let Some((binding, body)) = part {
                        *out += &format!("{pad}@{word} ({})\n", binding.map_or("", |b| b.of(src)));
                        dump_nodes(body, src, depth + 1, out);
                    }
                }
            }
            Node::Snippet(s) => {
                *out += &format!("{pad}@snippet {}({})\n", s.name.of(src), s.params.of(src));
                dump_nodes(&s.body, src, depth + 1, out);
            }
            Node::Render(r) => *out += &format!("{pad}@render {}\n", r.expr.of(src)),
        }
    }
}
