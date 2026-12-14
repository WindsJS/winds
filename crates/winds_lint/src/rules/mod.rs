//! The rules. Each module reads one part of the document and reports what it finds, with a fix
//! when the rewrite is safe. Codes are W0402 to W0418; see `spec/ERRORS.md`.

mod a11y;
mod attrs;
mod directives;
mod jsx;
mod logic;
mod svelte;
mod text;
mod wrappers;

use winds_syntax::*;

pub(crate) struct Lint<'a> {
    pub src: &'a str,
    pub out: Vec<Diagnostic>,
}

impl Lint<'_> {
    /// Adds a finding. An edit inside an earlier edit of the same fix is dropped: a rename of a
    /// name inside the declaration that the fix rewrites whole.
    pub fn report(&mut self, code: &'static str, span: Span, message: impl Into<String>, help: &str, fix: Vec<Edit>) {
        let mut edits: Vec<Edit> = Vec::with_capacity(fix.len());
        for e in fix {
            let inside = |k: &Edit| match e.span.is_empty() {
                true => k.span.start < e.span.start && e.span.start < k.span.end,
                false => !k.span.is_empty() && k.span.start <= e.span.start && e.span.end <= k.span.end,
            };
            if !edits.iter().any(inside) {
                edits.push(e);
            }
        }
        self.out.push(Diagnostic { code, message: message.into(), span, help: Some(help.into()), fix: edits });
    }
}

/// Every rule's findings, in the order their fixes should win when two overlap.
pub fn run(src: &str, doc: &Document) -> Vec<Diagnostic> {
    let mut l = Lint { src, out: Vec::new() };
    logic::run(&mut l, doc);
    wrappers::run(&mut l, doc);
    svelte::run(&mut l, &doc.nodes);
    lists(&doc.nodes, &mut |nodes| {
        directives::run(&mut l, nodes);
        for n in nodes {
            match n {
                Node::Element(e) => {
                    attrs::run(&mut l, e);
                    for a in &e.attrs {
                        if let AttrKind::Named { value: AttrValue::Parts(parts), .. } = &a.kind {
                            text::run(&mut l, parts);
                        }
                    }
                }
                Node::Text(t) => {
                    jsx::run(&mut l, t);
                    text::run(&mut l, &t.parts);
                }
                _ => {}
            }
        }
    });
    a11y::run(&mut l, &doc.nodes);
    l.out
}

/// Calls `f` with each list of sibling nodes: the document's, then each element's and block's.
pub fn lists<'d>(nodes: &'d [Node], f: &mut impl FnMut(&'d [Node])) {
    f(nodes);
    for n in nodes {
        for body in bodies(n) {
            lists(body, f);
        }
    }
}

/// The node lists directly inside a node.
pub fn bodies(n: &Node) -> Vec<&[Node]> {
    match n {
        Node::Element(e) => vec![&e.children],
        Node::If(b) => b.branches.iter().map(|br| br.body.as_slice()).collect(),
        Node::For(b) => [Some(&b.body), b.empty.as_ref()].into_iter().flatten().map(Vec::as_slice).collect(),
        Node::Switch(b) => b.cases.iter().map(|c| c.body.as_slice()).collect(),
        Node::Await(b) => {
            let more = b.then.iter().chain(&b.catch).map(|(_, body)| body.as_slice());
            std::iter::once(b.pending.as_slice()).chain(more).collect()
        }
        Node::Snippet(b) => vec![&b.body],
        Node::Text(_) | Node::Comment(_) | Node::Render(_) => Vec::new(),
    }
}

/// Every expression in the markup, in source order.
pub fn expressions(nodes: &[Node], out: &mut Vec<Span>) {
    let part = |p: &Part| match p {
        Part::Expr(s) => Some(*s),
        Part::Text(_) => None,
    };
    for n in nodes {
        match n {
            Node::Element(e) => {
                for a in &e.attrs {
                    match &a.kind {
                        AttrKind::Named { value: AttrValue::Expr(s), .. }
                        | AttrKind::Shorthand(s)
                        | AttrKind::Spread(s) => out.push(*s),
                        AttrKind::Named { value: AttrValue::Parts(parts), .. } => {
                            out.extend(parts.iter().filter_map(part))
                        }
                        AttrKind::Named { .. } => {}
                    }
                }
            }
            Node::Text(t) => out.extend(t.parts.iter().filter_map(part)),
            Node::If(b) => out.extend(b.branches.iter().filter_map(|br| br.test)),
            Node::For(b) => out.extend(std::iter::once(b.list).chain(b.key)),
            Node::Switch(b) => {
                out.extend(std::iter::once(b.subject).chain(b.cases.iter().flat_map(|c| c.tests.clone())))
            }
            Node::Await(b) => out.push(b.promise),
            Node::Render(r) => out.push(r.expr),
            Node::Snippet(_) | Node::Comment(_) => {}
        }
        for body in bodies(n) {
            expressions(body, out);
        }
    }
}

/// The span of `{ … }` around an expression's trimmed inner span.
pub fn braced(src: &str, inner: Span) -> Span {
    let start = src[..inner.start as usize].trim_end().len().saturating_sub(1);
    let after = &src[inner.end as usize..];
    let end = inner.end as usize + (after.len() - after.trim_start().len()) + 1;
    Span::new(start, end.min(src.len()))
}

/// The name of a named attribute.
pub fn name(a: &Attr) -> Option<&str> {
    match &a.kind {
        AttrKind::Named { name, .. } => Some(name),
        _ => None,
    }
}

pub fn attr<'e>(e: &'e Element, names: &[&str]) -> Option<&'e Attr> {
    e.attrs.iter().find(|a| name(a).is_some_and(|n| names.contains(&n)))
}

/// The JavaScript in a habit's attribute value: the text in Vue's and Angular's quotes, or Svelte's `{…}`.
pub fn code<'s>(src: &'s str, a: &Attr) -> Option<&'s str> {
    let AttrKind::Named { name_span, value, .. } = &a.kind else { return None };
    let code = match value {
        AttrValue::None => return None,
        AttrValue::Text(s) | AttrValue::Expr(s) => s.of(src),
        AttrValue::Parts(_) => {
            let raw = src[name_span.end as usize..a.span.end as usize].trim_start().strip_prefix('=')?.trim_start();
            let q = raw.chars().next().filter(|&c| c == '"' || c == '\'')?;
            raw.strip_prefix(q)?.strip_suffix(q)?
        }
    };
    Some(code.trim()).filter(|c| !c.is_empty())
}

/// Removes an attribute and the space before it.
pub fn remove(e: &Element, a: &Attr) -> Edit {
    let i = e.attrs.iter().position(|x| x.span == a.span).unwrap_or(0);
    let start = if i == 0 { e.name_span.end } else { e.attrs[i - 1].span.end };
    Edit::new(Span::new(start as usize, a.span.end as usize), "")
}

/// The ends of an element's opening and closing tags, or `None` for a self-closing or unclosed one.
pub fn tags(src: &str, e: &Element) -> Option<(Span, Span)> {
    if e.self_closing || !src[..e.span.end as usize].ends_with('>') {
        return None;
    }
    let from = e.attrs.last().map_or(e.name_span.end, |a| a.span.end) as usize;
    let open_end = from + src[from..].find('>')? + 1;
    let close = src[..e.span.end as usize].rfind("</")?;
    (close >= open_end).then(|| (Span::new(e.span.start as usize, open_end), Span::new(close, e.span.end as usize)))
}

/// A JavaScript string literal.
pub fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}
