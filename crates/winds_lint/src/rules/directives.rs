//! Structural directives on elements: Vue's `v-if`/`v-else-if`/`v-else` and `v-for`, and
//! Angular's `*ngIf` and `*ngFor`. Each becomes an `@if` or `@for` block around the element.
//! A `<template>` that only carries a directive is unwrapped.

use winds_syntax::*;

use super::{Lint, attr, code, remove, tags};

const IF_HELP: &str = "Conditions are blocks: `@if (a) { … } @else if (b) { … } @else { … }`.";
const FOR_HELP: &str = "Lists are blocks: `@for (item of items; key item.id; index i) { … }`.";

pub fn run(l: &mut Lint, nodes: &[Node]) {
    let mut chained = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        let Node::Element(e) = n else { continue };
        if let Some(a) = attr(e, &["v-if", "*ngIf"]) {
            chain(l, nodes, i, e, a, &mut chained);
        } else if let Some(a) = attr(e, &["v-else-if", "v-else"]).filter(|a| !chained.contains(&a.span)) {
            let name = super::name(a).unwrap_or_default();
            l.report("W0406", a.span, format!("`{name}` must follow an element with `v-if`"), IF_HELP, Vec::new());
        }
        if let Some(a) = attr(e, &["v-for", "*ngFor"]) {
            each(l, e, a);
        }
    }
}

/// `v-if` and the `v-else-if`/`v-else` siblings that follow it, as one `@if` block.
fn chain(l: &mut Lint, nodes: &[Node], first: usize, e: &Element, a: &Attr, chained: &mut Vec<Span>) {
    let name = super::name(a).unwrap_or_default();
    let mut links = vec![(e, a, open("@if", code(l.src, a)))];
    if name == "v-if" {
        for n in &nodes[first + 1..] {
            match n {
                Node::Text(t) if t.span.of(l.src).trim().is_empty() => continue,
                Node::Comment(_) => continue,
                Node::Element(next) => match attr(next, &["v-else-if", "v-else"]) {
                    Some(b) => {
                        chained.push(b.span);
                        let last = super::name(b) == Some("v-else");
                        let head =
                            if last { Some("} @else {".to_string()) } else { open("} @else if", code(l.src, b)) };
                        links.push((next, b, head));
                        if last {
                            break;
                        }
                    }
                    None => break,
                },
                _ => break,
            }
        }
    }
    // `*ngIf="items; else empty"` and `*ngIf="user$ | async as user"` have no block form.
    let plain = name == "v-if" || code(l.src, a).is_some_and(|c| !c.contains(';') && !c.contains(" as ") && !pipe(c));
    let mut fix = Vec::new();
    if plain && links.iter().all(|(_, _, head)| head.is_some()) {
        let count = links.len();
        for (i, (el, at, head)) in links.into_iter().enumerate() {
            let head = head.unwrap_or_default();
            let tail = if i + 1 == count { "}" } else { "" };
            wrap(l.src, el, at, &head, tail, &mut fix);
        }
    }
    let message = format!("Write `@if (…) {{ … }}`, not `{name}`");
    l.report("W0406", a.span, message, IF_HELP, fix);
}

/// `@if (c) {`, or `None` when the directive has no condition.
fn open(keyword: &str, test: Option<&str>) -> Option<String> {
    test.map(|t| format!("{keyword} ({t}) {{"))
}

/// Puts `head` before an element and `tail` after it, and removes its directive. A `<template>`
/// is replaced by the block, since Winds blocks group nodes without a wrapper.
fn wrap(src: &str, e: &Element, directive: &Attr, head: &str, tail: &str, fix: &mut Vec<Edit>) {
    let template = e.name == "template" && e.attrs.iter().all(|a| a.span == directive.span || is_key(a));
    match tags(src, e).filter(|_| template) {
        Some((open, close)) => {
            fix.push(Edit::new(open, head));
            fix.push(Edit::new(close, tail));
        }
        None => {
            fix.push(Edit::new(Span::new(e.span.start as usize, e.span.start as usize), head));
            fix.push(remove(e, directive));
            fix.push(Edit::new(Span::new(e.span.end as usize, e.span.end as usize), tail));
        }
    }
}

fn is_key(a: &Attr) -> bool {
    matches!(super::name(a), Some(":key" | "v-bind:key" | "[key]" | "key"))
}

/// `v-for` or `*ngFor` as an `@for` block.
fn each(l: &mut Lint, e: &Element, a: &Attr) {
    let name = super::name(a).unwrap_or_default();
    let key = e.attrs.iter().find(|a| is_key(a) && super::name(a) != Some("key"));
    let header = code(l.src, a).and_then(|c| if name == "v-for" { vue_for(c) } else { ng_for(c) });
    let mut fix = Vec::new();
    if let Some((item, list, index)) = header {
        let mut head = format!("@for ({item} of {list}");
        if let Some(k) = key.and_then(|k| code(l.src, k)) {
            head.push_str(&format!("; key {k}"));
        }
        if let Some(i) = index {
            head.push_str(&format!("; index {i}"));
        }
        head.push_str(") {");
        // `v-if` on the same element opens its block first, so the `@for` goes inside it.
        if let Some(k) = key.filter(|_| e.name != "template") {
            fix.push(remove(e, k));
        }
        wrap(l.src, e, a, &head, "}", &mut fix);
    }
    l.report("W0407", a.span, format!("Write `@for (… of …) {{ … }}`, not `{name}`"), FOR_HELP, fix);
}

/// `item in items`, `(item, i) of items`: item, list and index. Objects and number ranges have no fix.
fn vue_for(code: &str) -> Option<(String, String, Option<String>)> {
    let b = code.as_bytes();
    let at = js::find_word(b, 0, b.len(), b"in").or_else(|| js::find_word(b, 0, b.len(), b"of"))?;
    let (left, list) = (code[..at].trim(), code[at + 2..].trim());
    let names = left.strip_prefix('(').and_then(|l| l.strip_suffix(')')).unwrap_or(left);
    let names: Vec<&str> = names.split(',').map(str::trim).collect();
    let simple = names.iter().all(|n| !n.is_empty() && n.bytes().all(js::is_ident_char));
    if !simple || names.len() > 2 || list.is_empty() || list.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((names[0].to_string(), list.to_string(), names.get(1).map(|s| s.to_string())))
}

/// `let item of items; let i = index; trackBy: byId`. Winds keys by the item when no key is given,
/// so `trackBy` is dropped; other locals like `first` have no fix.
fn ng_for(code: &str) -> Option<(String, String, Option<String>)> {
    let mut parts = code.split(';').map(str::trim).filter(|p| !p.is_empty());
    let (item, list) = parts.next()?.strip_prefix("let ")?.split_once(" of ")?;
    let (item, list) = (item.trim(), list.trim());
    if pipe(list) || !item.bytes().all(js::is_ident_char) {
        return None;
    }
    let mut index = None;
    for p in parts {
        if p.starts_with("trackBy:") || p.starts_with("trackBy ") {
            continue;
        }
        let var = match p.strip_prefix("let ") {
            Some(rest) => rest.split_once('=').filter(|(_, v)| v.trim() == "index").map(|(n, _)| n.trim()),
            None => p.strip_prefix("index as ").map(str::trim),
        };
        index = Some(var?.to_string());
    }
    Some((item.to_string(), list.to_string(), index))
}

/// An Angular pipe, `items | async`, which is not a JavaScript operator.
fn pipe(code: &str) -> bool {
    code.replace("||", "").contains('|')
}
