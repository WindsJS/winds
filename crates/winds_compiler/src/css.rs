//! Scoped CSS: adds the component class to every compound selector.
//! `:global(...)` opts out. `@keyframes`, `@font-face` and other non-rule blocks are copied as they are.

/// Short stable class for a component, e.g. `w-1x9k2a`.
pub fn class_name(seed: &str) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for b in seed.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    let mut digits = Vec::new();
    loop {
        digits.push(char::from_digit(h % 36, 36).unwrap());
        h /= 36;
        if h == 0 {
            break;
        }
    }
    format!("w-{}", digits.iter().rev().collect::<String>())
}

pub fn scope(css: &str, class: &str) -> String {
    let src = strip_comments(css);
    let mut out = String::with_capacity(src.len() + 64);
    rules(&src, 0, src.len(), class, &mut out);
    out
}

fn strip_comments(css: &str) -> String {
    let b = css.as_bytes();
    let mut out = String::with_capacity(css.len());
    let (mut i, mut last) = (0, 0);
    while i < b.len() {
        match b[i] {
            b'"' | b'\'' => i = skip_string(b, i),
            b'/' if b.get(i + 1) == Some(&b'*') => {
                out.push_str(&css[last..i]);
                i = css[i + 2..].find("*/").map_or(b.len(), |e| i + 2 + e + 2);
                last = i;
            }
            _ => i += 1,
        }
    }
    out.push_str(&css[last..]);
    out
}

/// Index just past the string that starts at `i`.
fn skip_string(b: &[u8], i: usize) -> usize {
    let q = b[i];
    let mut j = i + 1;
    while j < b.len() && b[j] != q {
        j += if b[j] == b'\\' { 2 } else { 1 };
    }
    (j + 1).min(b.len())
}

/// First `{` or `;` outside strings and brackets, or `end`.
fn prelude_end(b: &[u8], mut i: usize, end: usize) -> usize {
    let mut depth = 0i32;
    while i < end {
        match b[i] {
            b'"' | b'\'' => {
                i = skip_string(b, i);
                continue;
            }
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth -= 1,
            b'{' | b';' if depth <= 0 => return i,
            _ => {}
        }
        i += 1;
    }
    end
}

/// Index of the `}` that closes the `{` at `open`, or `end`.
fn block_end(b: &[u8], open: usize, end: usize) -> usize {
    let (mut i, mut depth) = (open + 1, 1);
    while i < end {
        match b[i] {
            b'"' | b'\'' => {
                i = skip_string(b, i);
                continue;
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
        i += 1;
    }
    end
}

fn rules(s: &str, mut i: usize, end: usize, class: &str, out: &mut String) {
    let b = s.as_bytes();
    while i < end {
        let ws = i;
        while i < end && b[i].is_ascii_whitespace() {
            i += 1;
        }
        out.push_str(&s[ws..i]);
        if i >= end {
            break;
        }
        let stop = prelude_end(b, i, end);
        if stop >= end || b[stop] == b';' {
            let to = (stop + 1).min(end);
            out.push_str(&s[i..to]);
            i = to;
            continue;
        }
        let close = block_end(b, stop, end);
        let prelude = &s[i..stop];
        let after = (close + 1).min(end);
        if let Some(at) = prelude.strip_prefix('@') {
            let name: String = at.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
            if matches!(
                name.to_ascii_lowercase().as_str(),
                "media" | "supports" | "container" | "layer" | "scope" | "document"
            ) {
                out.push_str(prelude);
                out.push('{');
                rules(s, stop + 1, close, class, out);
                out.push_str(&s[close..after]);
            } else {
                out.push_str(&s[i..after]);
            }
        } else {
            // shortcut: nested rules inside a block are copied unscoped; scope them when CSS nesting is needed.
            out.push_str(&selector_list(prelude, class));
            out.push_str(&s[stop..after]);
        }
        i = after;
    }
}

fn selector_list(list: &str, class: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_every_compound() {
        assert_eq!(
            scope(".a .b > p:hover, h1::before { color: red }", "w-x"),
            ".a.w-x .b.w-x > p:hover.w-x, h1.w-x::before { color: red }"
        );
        assert_eq!(scope("a[href^=\"a b\"]:not(.c, .d) {}", "w-x"), "a[href^=\"a b\"]:not(.c, .d).w-x {}");
        assert_eq!(scope("li:after{}", "w-x"), "li.w-x:after{}");
    }

    #[test]
    fn global_escape() {
        assert_eq!(scope(":global(body) .x {}", "w-x"), "body .x.w-x {}");
        assert_eq!(scope(".a :global(.b:hover) {}", "w-x"), ".a.w-x .b:hover {}");
    }

    #[test]
    fn at_rules() {
        assert_eq!(
            scope("@media (max-width: 600px) { .a { b: c } }", "w-x"),
            "@media (max-width: 600px) { .a.w-x { b: c } }"
        );
        let kf = "@keyframes spin { from { a: b } to { c: d } }";
        assert_eq!(scope(kf, "w-x"), kf);
        assert_eq!(scope("@import 'x.css'; p {}", "w-x"), "@import 'x.css'; p.w-x {}");
    }

    #[test]
    fn strings_and_comments() {
        assert_eq!(scope("/* } */ .a { content: \"}\" } b {}", "w-x"), " .a.w-x { content: \"}\" } b.w-x {}");
    }

    #[test]
    fn class_is_stable() {
        assert_eq!(class_name("src/App.winds"), class_name("src/App.winds"));
        assert_ne!(class_name("src/App.winds"), class_name("src/B.winds"));
        assert!(class_name("x").starts_with("w-"));
    }
}
