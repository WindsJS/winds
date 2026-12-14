//! The static HTML a template holds, and the HTML text rules: entities and whitespace.

use winds_syntax::{AttrKind, AttrValue, Element};

use super::Gen;
use super::element::{is_directive, is_dynamic};
use super::tree::{K, P, TN, is_dyn};

const VOID: [&str; 14] =
    ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"];

pub(super) fn is_void(name: &str) -> bool {
    VOID.contains(&name)
}

impl Gen<'_> {
    pub(super) fn html(&self, items: &[TN], out: &mut String) {
        for it in items {
            match &it.kind {
                K::El { el, kids, .. } => {
                    self.open_tag(el, out);
                    out.push('>');
                    if !is_void(&el.name) {
                        self.html(kids, out);
                        out.push_str("</");
                        out.push_str(&el.name);
                        out.push('>');
                    }
                }
                K::Text(parts) if is_dyn(parts) => out.push(' '),
                K::Text(parts) => {
                    for p in parts {
                        if let P::Text(t) = p {
                            out.push_str(t);
                        }
                    }
                }
                _ => out.push_str("<!>"),
            }
        }
    }

    /// `<name` and the static attributes, without the closing `>`.
    pub(super) fn open_tag(&self, el: &Element, out: &mut String) {
        out.push('<');
        out.push_str(&el.name);
        let mut has_class = false;
        for a in &el.attrs {
            match &a.kind {
                AttrKind::Named { name, value, .. } => {
                    if name == "class" {
                        has_class = true;
                    }
                    if is_directive(name) || is_dynamic(value) {
                        continue;
                    }
                    out.push(' ');
                    match (&self.class, name.as_str(), value) {
                        (Some(c), "class", AttrValue::Text(sp)) => {
                            let text = sp.of(self.src).replace('"', "&quot;");
                            out.push_str(&format!("class=\"{} {c}\"", text.trim()));
                        }
                        (Some(c), "class", _) => out.push_str(&format!("class=\"{c}\"")),
                        // Quoted one way, so the output does not depend on how the source quotes it.
                        (_, _, AttrValue::Text(sp)) => {
                            out.push_str(&format!("{name}=\"{}\"", sp.of(self.src).replace('"', "&quot;")))
                        }
                        _ => out.push_str(name),
                    }
                }
                AttrKind::Shorthand(sp) if sp.of(self.src) == "class" => has_class = true,
                _ => {}
            }
        }
        if let (Some(c), false) = (&self.class, has_class) {
            out.push_str(&format!(" class=\"{c}\""));
        }
    }
}

/// Decodes the HTML entities that matter in attribute and text values.
pub(super) fn decode(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let semi = rest.find(';').filter(|&e| e <= 10);
        let ch = semi.and_then(|e| {
            let ent = &rest[1..e];
            match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                    u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
                }
                _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
                _ => None,
            }
        });
        match (ch, semi) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entities() {
        assert_eq!(decode("a &amp; b &lt;&#65;&#x42;&nbsp;&bogus; &"), "a & b <AB\u{a0}&bogus; &");
    }
}
