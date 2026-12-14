//! Elements and their attributes.

use winds_syntax::{Attr, AttrKind, AttrValue, Element, Part};

use winds_syntax::whitespace::keeps_whitespace;

use super::{Kind, Printer};
use crate::doc::{Doc, group, indent, text};

const VOID: [&str; 14] =
    ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"];

impl Printer<'_> {
    pub(super) fn element(&mut self, el: &Element) -> Doc {
        let closes = el.self_closing || VOID.contains(&el.name.to_ascii_lowercase().as_str());
        let open = self.open_tag(el, closes);
        if closes {
            return open;
        }
        let close = text(format!("</{}>", el.name));
        if keeps_whitespace(&el.name) {
            let inner = match (el.children.first(), el.children.last()) {
                (Some(a), Some(b)) => &self.src[a.span().start as usize..b.span().end as usize],
                _ => "",
            };
            return Doc::Concat(vec![open, text(inner), close]);
        }
        let inner = self.children(&el.children, Kind::Element);
        group(Doc::Concat(vec![open, inner, close]))
    }

    /// `<name attrs>` on one line, or one attribute per line when they do not fit.
    fn open_tag(&mut self, el: &Element, closes: bool) -> Doc {
        self.depth += 1;
        let mut attrs = Vec::new();
        for a in &el.attrs {
            attrs.push(Doc::Line);
            attrs.push(self.attr(a));
        }
        self.depth -= 1;
        let end = if closes { vec![Doc::Line, text("/>")] } else { vec![Doc::SoftLine, text(">")] };
        group(Doc::Concat(vec![text(format!("<{}", el.name)), indent(Doc::Concat(attrs)), Doc::Concat(end)]))
    }

    fn attr(&mut self, a: &Attr) -> Doc {
        let src = self.src;
        let (name, value) = match &a.kind {
            AttrKind::Shorthand(s) => return text(format!("{{{}}}", s.of(src))),
            AttrKind::Spread(s) => return Doc::Concat(vec![text("{..."), self.expr(*s, 4), text("}")]),
            AttrKind::Named { name, value, .. } => (name, value),
        };
        match value {
            AttrValue::None => text(name.as_str()),
            AttrValue::Text(s) => text(format!("{name}={}", quote(s.of(src)))),
            AttrValue::Expr(s) => {
                Doc::Concat(vec![text(format!("{name}={{")), self.expr(*s, name.len() + 2), text("}")])
            }
            AttrValue::Parts(parts) => {
                let q = if parts.iter().any(|p| matches!(p, Part::Text(s) if s.of(src).contains('"'))) {
                    "'"
                } else {
                    "\""
                };
                let mut out = vec![text(format!("{name}={q}"))];
                for p in parts {
                    match *p {
                        Part::Text(s) => out.push(text(s.of(src))),
                        Part::Expr(s) => out.extend([text("{"), self.expr(s, 1), text("}")]),
                    }
                }
                out.push(text(q));
                Doc::Concat(out)
            }
        }
    }
}

/// An attribute value in double quotes, or in single quotes when it holds a double one.
fn quote(v: &str) -> String {
    // A `{` shows the value was written without quotes: quoted, it would become an expression.
    if v.contains('{') || (v.contains('"') && v.contains('\'')) {
        v.to_string()
    } else if v.contains('"') {
        format!("'{v}'")
    } else {
        format!("\"{v}\"")
    }
}
