//! Applies the edits of several fixes to one source.

use winds_syntax::{Diagnostic, Edit};

/// The source with each fix applied whose edits overlap no fix taken before it, or `None` when
/// no fix applies. The others wait for the next round, on the new source.
pub fn apply(src: &str, found: &[Diagnostic]) -> Option<String> {
    let mut taken: Vec<&[Edit]> = Vec::new();
    for d in found {
        let whole = d.fix.iter().enumerate().all(|(i, e)| d.fix[i + 1..].iter().all(|f| !overlaps(e, f)));
        debug_assert!(whole, "{}: a fix's own edits overlap: {:?}", d.code, d.fix);
        let free = whole && d.fix.iter().all(|e| taken.iter().flat_map(|t| t.iter()).all(|t| !overlaps(e, t)));
        // Two reports of one habit can carry the same fix; it applies once.
        if !d.fix.is_empty() && free && !taken.contains(&d.fix.as_slice()) {
            taken.push(&d.fix);
        }
    }
    if taken.is_empty() {
        return None;
    }
    let mut edits: Vec<&Edit> = taken.into_iter().flatten().collect();
    // Stable, so inserts at one offset keep the order their fixes were taken in.
    edits.sort_by_key(|e| (e.span.start, e.span.end));
    let mut out = String::with_capacity(src.len());
    let mut at = 0;
    for e in edits {
        out.push_str(&src[at..e.span.start as usize]);
        out.push_str(&e.text);
        at = e.span.end as usize;
    }
    out.push_str(&src[at..]);
    Some(out)
}

/// One edit starts inside the other. An insert at either end of a replacement does not overlap it.
fn overlaps(a: &Edit, b: &Edit) -> bool {
    a.span.start < b.span.end && b.span.start < a.span.end
}

#[cfg(test)]
mod tests {
    use winds_syntax::{Diagnostic, Edit, Span};

    fn fix(edits: &[(usize, usize, &str)]) -> Diagnostic {
        Diagnostic {
            code: "W0402",
            message: String::new(),
            span: Span::default(),
            help: None,
            fix: edits.iter().map(|&(s, e, t)| Edit::new(Span::new(s, e), t)).collect(),
        }
    }

    #[test]
    fn applies_fixes_that_do_not_overlap() {
        let src = "abcdef";
        let found = [fix(&[(0, 0, "<"), (1, 2, "B")]), fix(&[(1, 3, "x")]), fix(&[(2, 2, "|"), (6, 6, ">")])];
        assert_eq!(super::apply(src, &found).unwrap(), "<aB|cdef>");
        assert_eq!(super::apply(src, &[fix(&[(0, 1, "")]), fix(&[(0, 1, "")])]).unwrap(), "bcdef");
        assert_eq!(super::apply(src, &[fix(&[])]), None);
    }
}
