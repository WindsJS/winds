//! Svelte's blocks in markup: `{#if}`, `{#each}`, `{#await}` and `{#snippet}` with their
//! `{:else}` and `{/if}` tags become `@` blocks, `{@render x()}` becomes `@render x()`, and
//! `{@html x}` alone in an element becomes `innerHTML={x}` on it.
//! One report per block carries the edits for all of its tags.

use winds_syntax::*;

use super::{Lint, attr, braced, lists, tags as element_tags};

/// A block whose closing tag is not reached yet.
struct Open {
    word: String,
    at: Span,
    fix: Option<Vec<Edit>>,
}

pub fn run(l: &mut Lint, nodes: &[Node]) {
    let mut moves = Vec::new();
    lists(nodes, &mut |list| {
        moves.extend(list.iter().filter_map(|n| match n {
            Node::Element(e) => inner_html(l.src, e),
            _ => None,
        }))
    });
    lists(nodes, &mut |nodes| tags(l, nodes, &moves));
}

/// The fix for `{@html x}` as the only content of an element: `innerHTML={x}` on the element.
fn inner_html(src: &str, e: &Element) -> Option<(Span, Vec<Edit>)> {
    if e.name.starts_with(|c: char| c.is_ascii_uppercase()) || attr(e, &["innerHTML", "textContent"]).is_some() {
        return None;
    }
    let mut found = None;
    for n in &e.children {
        let Node::Text(t) = n else { return None };
        for p in &t.parts {
            match *p {
                Part::Text(s) if s.of(src).trim().is_empty() => {}
                Part::Expr(s)
                    if found.is_none()
                        && s.of(src).strip_prefix("@html").is_some_and(|r| r.starts_with(char::is_whitespace)) =>
                {
                    found = Some(s)
                }
                _ => return None,
            }
        }
    }
    let span = found?;
    element_tags(src, e)?;
    let at = e.attrs.last().map_or(e.name_span.end, |a| a.span.end) as usize;
    let value = span.of(src)["@html".len()..].trim();
    let fix = vec![Edit::new(Span::new(at, at), format!(" innerHTML={{{value}}}")), Edit::new(braced(src, span), "")];
    Some((span, fix))
}

/// The block tags among one list of siblings. Svelte blocks cannot cross an element, so each list balances alone.
fn tags(l: &mut Lint, nodes: &[Node], moves: &[(Span, Vec<Edit>)]) {
    let mut stack: Vec<Open> = Vec::new();
    for n in nodes {
        let Node::Text(t) = n else { continue };
        for part in &t.parts {
            let Part::Expr(span) = *part else { continue };
            let code = span.of(l.src);
            let whole = braced(l.src, span);
            let Some(sigil) = code.chars().next().filter(|c| "#:/@".contains(*c)) else { continue };
            let rest = &code[1..];
            let word = rest.split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("");
            let args = rest[word.len()..].trim();
            match sigil {
                '#' => {
                    let head = open(word, args);
                    stack.push(Open { word: word.into(), at: span, fix: head.map(|h| vec![Edit::new(whole, h)]) });
                }
                ':' => {
                    let Some(top) = stack.last_mut() else {
                        unbalanced(l, span, code);
                        continue;
                    };
                    let next = branch(&top.word, word, args);
                    match (&mut top.fix, next) {
                        (Some(fix), Some(text)) => fix.push(Edit::new(whole, text)),
                        (fix, _) => *fix = None,
                    }
                }
                '/' => match stack.pop() {
                    Some(mut top) if top.word == word => {
                        if let Some(fix) = &mut top.fix {
                            fix.push(Edit::new(whole, "}"));
                        }
                        report(l, &top.word, top.at, top.fix.unwrap_or_default());
                    }
                    other => {
                        stack.extend(other);
                        unbalanced(l, span, code);
                    }
                },
                '@' => tag(l, word, args, span, whole, moves),
                _ => {}
            }
        }
    }
    for open in stack {
        unbalanced(l, open.at, open.at.of(l.src));
    }
}

/// The `@` block that opens in place of `{#word args}`.
fn open(word: &str, args: &str) -> Option<String> {
    match word {
        "if" => Some(format!("@if ({args}) {{")),
        "each" => each(args),
        "snippet" => Some(format!("@snippet {args} {{")),
        "await" => {
            let b = args.as_bytes();
            let then = js::find_word(b, 0, b.len(), b"then").map(|i| (i, "@then"));
            let (promise, rest) = match then.or(js::find_word(b, 0, b.len(), b"catch").map(|i| (i, "@catch"))) {
                Some((i, kw)) => {
                    let var = args[i..].split_once(char::is_whitespace).map(|(_, v)| v.trim()).unwrap_or("");
                    let param = if var.is_empty() { String::new() } else { format!("({var}) ") };
                    (args[..i].trim(), format!(" }} {kw} {param}{{"))
                }
                None => (args, String::new()),
            };
            Some(format!("@await ({promise}) {{{rest}"))
        }
        _ => None,
    }
}

/// `items as item, i (item.id)` as the head of an `@for`.
fn each(args: &str) -> Option<String> {
    let b = args.as_bytes();
    let at = js::find_word(b, 0, b.len(), b"as")?;
    let (list, mut rest) = (args[..at].trim(), args[at + 2..].trim());
    let mut key = None;
    if rest.ends_with(')') {
        let mut depth = 0;
        let open = rest.bytes().enumerate().rev().find_map(|(i, c)| {
            depth += (c == b')') as i32 - (c == b'(') as i32;
            (depth == 0).then_some(i)
        })?;
        key = Some(rest[open + 1..rest.len() - 1].trim());
        rest = rest[..open].trim();
    }
    let names = js::split_top(rest.as_bytes(), 0, rest.len(), b',');
    let (item, index) = match names.as_slice() {
        [(s, e)] => (rest[*s..*e].trim(), None),
        [(s, e), (i, j)] => (rest[*s..*e].trim(), Some(rest[*i..*j].trim())),
        _ => return None,
    };
    let mut head = format!("@for ({item} of {list}");
    if let Some(k) = key {
        head.push_str(&format!("; key {k}"));
    }
    if let Some(i) = index {
        head.push_str(&format!("; index {i}"));
    }
    Some(head + ") {")
}

/// The text for `{:word args}` inside an open block, or `None` when it has no Winds form.
fn branch(block: &str, word: &str, args: &str) -> Option<String> {
    Some(match (block, word) {
        ("if", "else") => match args.strip_prefix("if") {
            Some(test) => format!("}} @else if ({}) {{", test.trim()),
            None => "} @else {".into(),
        },
        ("each", "else") => "} @empty {".into(),
        ("await", "then" | "catch") if args.is_empty() => format!("}} @{word} {{"),
        ("await", "then" | "catch") => format!("}} @{word} ({args}) {{"),
        _ => return None,
    })
}

/// `{@render x()}`, `{@html x}`, `{@const}` and `{@debug}`.
fn tag(l: &mut Lint, word: &str, args: &str, span: Span, whole: Span, moves: &[(Span, Vec<Edit>)]) {
    match word {
        "render" => {
            let fix = vec![Edit::new(whole, format!("@render {args}"))];
            l.report(
                "W0409",
                span,
                "Write `@render`, not `{@render}`",
                "Render a snippet with `@render row(item)`.",
                fix,
            );
        }
        "html" => {
            let help = "Set `innerHTML={html}` on the element that should hold it.";
            let fix = moves.iter().find(|m| m.0 == span).map(|m| m.1.clone()).unwrap_or_default();
            l.report("W0409", span, "Winds has no `{@html}` tag", help, fix);
        }
        "const" | "debug" => {
            let help = "Compute values in the logic, with `derived`.";
            l.report("W0409", span, format!("Winds has no `{{@{word}}}` tag"), help, Vec::new());
        }
        _ => {}
    }
}

fn report(l: &mut Lint, word: &str, at: Span, fix: Vec<Edit>) {
    let to = match word {
        "each" => "for",
        w => w,
    };
    let help = "Blocks start with `@`: `@if (a) { … } @else { … }`, `@for (x of xs; key x.id) { … }`.";
    let message = match word {
        "if" | "each" | "await" | "snippet" => format!("Write `@{to} (…) {{ … }}`, not `{{#{word}}}`"),
        _ => format!("Winds has no `{{#{word}}}` block"),
    };
    l.report("W0409", at, message, help, fix);
}

fn unbalanced(l: &mut Lint, span: Span, code: &str) {
    let help = "Blocks start with `@`: `@if (a) { … } @else { … }`.";
    l.report("W0409", span, format!("`{{{code}}}` is a Svelte block tag"), help, Vec::new());
}
