//! Scopes a selector list: the class goes on every compound selector, before any
//! pseudo-element, and `:global(…)` leaves its compound as written.

use super::skip_string;

pub(super) fn selector_list(list: &str, class: &str) -> String {
    let b = list.as_bytes();
    let mut parts = Vec::new();
    let (mut i, mut start, mut depth) = (0, 0, 0i32);
    while i < b.len() {
        match b[i] {
            b'"' | b'\'' => {
                i = skip_string(b, i);
                continue;
            }
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth -= 1,
            b',' if depth == 0 => {
                parts.push(&list[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    parts.push(&list[start..]);
    parts.iter().map(|sel| selector(sel, class)).collect::<Vec<_>>().join(",")
}

fn is_combinator(c: u8) -> bool {
    c.is_ascii_whitespace() || matches!(c, b'>' | b'+' | b'~')
}

fn selector(sel: &str, class: &str) -> String {
    let b = sel.as_bytes();
    let mut out = String::with_capacity(sel.len() + 16);
    let mut i = 0;
    while i < b.len() {
        let comb = i;
        while i < b.len() && is_combinator(b[i]) {
            i += 1;
        }
        out.push_str(&sel[comb..i]);
        if i >= b.len() {
            break;
        }
        let start = i;
        let mut depth = 0i32;
        while i < b.len() {
            match b[i] {
                b'"' | b'\'' => {
                    i = skip_string(b, i);
                    continue;
                }
                b'\\' => {
                    i += 2;
                    continue;
                }
                b'(' | b'[' => depth += 1,
                b')' | b']' => depth -= 1,
                c if depth == 0 && is_combinator(c) => break,
                _ => {}
            }
            i += 1;
        }
        let end = i.min(b.len());
        out.push_str(&compound(&sel[start..end], class));
        i = end;
    }
    out
}

fn compound(c: &str, class: &str) -> String {
    if let Some(at) = c.find(":global(") {
        // `:global(x)` keeps `x` as written and leaves this compound unscoped.
        let open = at + ":global".len();
        let close = matching_paren(c.as_bytes(), open).unwrap_or(c.len() - 1);
        return format!("{}{}{}", &c[..at], &c[open + 1..close], &c[(close + 1).min(c.len())..]);
    }
    let pos = pseudo_element(c).unwrap_or(c.len());
    format!("{}.{class}{}", &c[..pos], &c[pos..])
}

fn matching_paren(b: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0;
    for (i, &c) in b.iter().enumerate().skip(open) {
        match c {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Where a pseudo-element starts (the class must go before it).
fn pseudo_element(c: &str) -> Option<usize> {
    let b = c.as_bytes();
    let mut depth = 0i32;
    for i in 0..b.len() {
        match b[i] {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth -= 1,
            b':' if depth == 0 => {
                if b.get(i + 1) == Some(&b':') {
                    return Some(i);
                }
                let rest = c[i + 1..].to_ascii_lowercase();
                if ["before", "after", "first-line", "first-letter"].iter().any(|p| {
                    rest.starts_with(p)
                        && !rest.as_bytes().get(p.len()).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'-')
                }) {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}
