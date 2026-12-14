//! Accessibility: images need `alt`, clickable elements need a keyboard, and buttons, links
//! and form controls need a name a screen reader can announce. None of these has a safe fix.

use winds_syntax::*;

use super::{Lint, attr, bodies, name};

const INTERACTIVE: [&str; 9] = ["a", "button", "input", "select", "textarea", "summary", "details", "label", "option"];

pub fn run(l: &mut Lint, nodes: &[Node]) {
    let mut ids = Vec::new();
    label_targets(l.src, nodes, &mut ids);
    walk(l, nodes, false, &ids);
}

fn walk(l: &mut Lint, nodes: &[Node], in_label: bool, ids: &[&str]) {
    for n in nodes {
        if let Node::Element(e) = n {
            check(l, e, in_label, ids);
        }
        let in_label = in_label || matches!(n, Node::Element(e) if e.name == "label");
        for body in bodies(n) {
            walk(l, body, in_label, ids);
        }
    }
}

fn check(l: &mut Lint, e: &Element, in_label: bool, ids: &[&str]) {
    let spread = e.attrs.iter().any(|a| matches!(a.kind, AttrKind::Spread(_)));
    if spread || !e.name.starts_with(|c: char| c.is_ascii_lowercase()) {
        return;
    }
    let has = |names: &[&str]| attr(e, names).is_some();
    let named = has(&["aria-label", "aria-labelledby", "title"]);
    // A screen reader announces a placeholder when nothing else names the field.
    let placeholder = attr(e, &["placeholder"]).is_some_and(
        |a| !matches!(&a.kind, AttrKind::Named { value: AttrValue::Text(s), .. } if s.of(l.src).trim().is_empty()),
    );
    match e.name.as_str() {
        "img" if !has(&["alt"]) => {
            let help = "Describe the image in `alt`, or write `alt=\"\"` when it is decoration.";
            l.report("W0414", e.name_span, "<img> needs an `alt` attribute", help, Vec::new());
        }
        "button" | "a" if !named && !(e.name == "a" && !has(&["href"])) && !content(l.src, &e.children) => {
            let help = "Put text inside it, or give it an `aria-label`.";
            l.report("W0416", e.name_span, format!("<{}> has no text for screen readers", e.name), help, Vec::new());
        }
        "input" | "select" | "textarea"
            if !named && !placeholder && !in_label && !labelled(l.src, e, ids) && !exempt(l.src, e) =>
        {
            let help = "Wrap it in a <label>, point a <label for=\"id\"> at it, or give it an `aria-label`.";
            l.report("W0417", e.name_span, format!("<{}> has no label", e.name), help, Vec::new());
        }
        _ => {}
    }
    let click = e.attrs.iter().any(|a| name(a).is_some_and(|n| n == "onclick" || n.starts_with("onclick.")));
    let keys = e.attrs.iter().any(|a| name(a).is_some_and(|n| n.starts_with("onkey")));
    let special = matches!(e.name.as_str(), "window" | "document" | "body");
    if click && !keys && !special && !INTERACTIVE.contains(&e.name.as_str()) && !has(&["role"]) {
        let help = "Use a <button>, or add role=\"button\", tabindex=\"0\" and an `onkeydown` handler. \
                    When the keyboard has another way, such as Esc for a backdrop, add role=\"presentation\".";
        l.report(
            "W0415",
            e.name_span,
            format!("<{}> is clickable but not reachable by keyboard", e.name),
            help,
            Vec::new(),
        );
    }
}

/// Text, an expression, a component, a slot or an image with `alt` somewhere inside.
fn content(src: &str, nodes: &[Node]) -> bool {
    nodes.iter().any(|n| match n {
        Node::Text(t) => t.parts.iter().any(|p| matches!(p, Part::Expr(_))) || !t.span.of(src).trim().is_empty(),
        Node::Element(e) if !e.name.starts_with(|c: char| c.is_ascii_lowercase()) || e.name == "slot" => true,
        Node::Element(e) if e.name == "img" => attr(e, &["alt"]).is_some(),
        Node::Element(e) => attr(e, &["aria-label", "aria-labelledby", "title"]).is_some() || content(src, &e.children),
        Node::Comment(_) => false,
        _ => true,
    })
}

/// A `<label for>` names this control's static `id`. A dynamic `id` might match, so it counts.
fn labelled(src: &str, e: &Element, ids: &[&str]) -> bool {
    match attr(e, &["id"]).map(|a| &a.kind) {
        Some(AttrKind::Named { value: AttrValue::Text(s), .. }) => ids.contains(&s.of(src)),
        Some(_) => true,
        None => false,
    }
}

/// Inputs that a screen reader names from their value or never shows.
fn exempt(src: &str, e: &Element) -> bool {
    let kind = match attr(e, &["type"]).map(|a| &a.kind) {
        Some(AttrKind::Named { value: AttrValue::Text(s), .. }) => s.of(src),
        _ => return false,
    };
    e.name == "input" && matches!(kind, "hidden" | "submit" | "button" | "reset" | "image")
}

fn label_targets<'s>(src: &'s str, nodes: &[Node], ids: &mut Vec<&'s str>) {
    for n in nodes {
        if let Node::Element(e) = n
            && e.name == "label"
            && let Some(AttrKind::Named { value: AttrValue::Text(s), .. }) = attr(e, &["for"]).map(|a| &a.kind)
        {
            ids.push(s.of(src));
        }
        for body in bodies(n) {
            label_targets(src, body, ids);
        }
    }
}
