//! The component as one TS module: hoisted imports and exports, the runtime, the
//! templates, then the component function holding the logic and the render code.
//! It maps its offsets back to the source, so errors point at what the user wrote.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use winds_syntax::{DeclKind, Logic, Span};

use crate::logic::Analysis;
use crate::template::{Code, Gen, Mark};
use crate::{Options, store};

pub struct Module {
    pub text: String,
    /// `(offset in text, offset in source, len)`, sorted by the first field.
    pub segs: Vec<(usize, usize, usize)>,
    /// Reactive declarations, by their offset in `text`.
    pub decls: HashMap<u32, DeclKind>,
    /// Offsets in `text` of the `{` that opens each `effect` block.
    pub effects: HashSet<u32>,
    /// Template bindings whose reads are rewritten, by their offset in `text`.
    pub marks: HashMap<u32, Mark>,
    /// `state` passes its name to the runtime, for hot updates.
    pub hmr: bool,
}

impl Module {
    /// A store's module when `store` is set: its logic returns the store's members.
    pub fn new(logic: &Logic, analysis: &Analysis, generator: &Gen, body: &Code, opts: &Options, store: bool) -> Self {
        let code = &logic.code;
        let hoisted = &analysis.hoisted;
        let mut text = String::new();
        let mut segs = Vec::new();
        for s in hoisted {
            segs.push((text.len(), s.start as usize, (s.end - s.start) as usize));
            text += &code[s.start as usize..s.end as usize];
            text.push('\n');
        }
        text += match opts.ssr {
            true => "import * as $ from 'windsjs/internal/server';\n",
            false => "import * as $ from 'windsjs/internal';\n",
        };
        for f in &generator.frameworks {
            text += &format!("import {{ {f} as $${f} }} from 'windsjs/{f}';\n");
        }
        // The server keeps no state between renders, so it never hot-updates.
        let hmr = opts.hmr && !opts.ssr;
        text += &generator.hoisted;
        let name = component_name(opts.filename);
        text += &match store {
            true => "export default $.store(() => {\n".to_string(),
            false => format!("export default function {name}($$props) {{\n"),
        };
        let l = text.len();
        segs.push((l, 0, code.len()));
        let mut blanked = code.clone().into_bytes();
        for s in hoisted {
            for c in &mut blanked[s.start as usize..s.end as usize] {
                if *c != b'\n' {
                    *c = b' ';
                }
            }
        }
        text += &String::from_utf8(blanked).expect("only whole statements are blanked");
        text += "\n;\n";
        let t = text.len();
        if store {
            text += &store::members(&analysis.members);
            // In dev the store's file names it, so a new version keeps its state.
            text += &match hmr {
                true => format!("}}, {:?});\n", opts.filename),
                false => "});\n".to_string(),
            };
        } else {
            segs.extend(body.segs.iter().map(|&(a, b, c)| (a + t, b, c)));
            text += &body.text;
            text += "}\n";
        }
        if !generator.delegated.is_empty() && !opts.ssr {
            let events: Vec<String> = generator.delegated.iter().map(|e| format!("'{e}'")).collect();
            text += &format!("$.delegate([{}]);\n", events.join(", "));
        }
        if hmr && !store {
            // The function becomes a stable wrapper, which a new version of this file updates in place.
            text += &format!(
                "if (import.meta.hot) {{\n{name} = $.hmr({:?}, {name});\nimport.meta.hot.accept();\n}}\n",
                opts.filename
            );
        }

        let b = code.as_bytes();
        let (mut decls, mut effects) = (HashMap::new(), HashSet::new());
        for d in &logic.decls {
            if d.kind == DeclKind::Effect {
                let brace = (d.span.end as usize..b.len()).find(|&i| b[i] == b'{').unwrap_or(b.len());
                effects.insert((l + brace) as u32);
            } else {
                decls.insert((l + d.span.start as usize) as u32, d.kind);
            }
        }
        let marks = body.marks.iter().map(|&(p, m)| ((t + p) as u32, m)).collect();
        Self { text, segs, decls, effects, marks, hmr }
    }

    /// The source offset of an offset in `text`.
    pub fn to_src(&self, pos: usize) -> usize {
        match self.segs.iter().rev().find(|s| s.0 <= pos) {
            Some(&(a, b, c)) => b + (pos - a).min(c),
            None => 0,
        }
    }

    /// The source span of a span in `text`.
    pub fn src_span(&self, s: oxc::span::Span) -> Span {
        let start = self.to_src(s.start as usize);
        Span::new(start, self.to_src(s.end as usize).max(start))
    }
}

/// A component keeps its file's name, so it can render itself. Any other file, such as a page, gets a name
/// user code cannot see, so `cart.winds` never hides the `cart` store and `new.winds` is valid JS.
fn component_name(filename: &str) -> String {
    let stem = Path::new(filename).file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let name: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_uppercase() => name,
        // Generated names are `$$` and a lowercase letter, so an uppercase one never meets them.
        Some(c) => format!("$${}{}", c.to_ascii_uppercase(), chars.as_str()),
        None => "$$Component".to_string(),
    }
}
