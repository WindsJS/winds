//! The output buffer: generated JS that remembers where copied source text and
//! reactive bindings sit in it, plus the escapes for JS literals.

use winds_syntax::Span;

/// How a template binding is read: `x.v` (signal) or `x()` (snippet parameter).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Value,
    Thunk,
}

/// Generated code, plus where copied source text and reactive bindings sit in it.
#[derive(Default, Debug)]
pub struct Code {
    pub text: String,
    /// `(offset in text, offset in source, len)`.
    pub segs: Vec<(usize, usize, usize)>,
    /// Offsets of binding identifiers whose reads must be rewritten.
    pub marks: Vec<(usize, Mark)>,
}

impl Code {
    pub(crate) fn s(&mut self, t: &str) -> &mut Self {
        self.text.push_str(t);
        self
    }
    pub(crate) fn src(&mut self, src: &str, span: Span) -> &mut Self {
        self.segs.push((self.text.len(), span.start as usize, (span.end - span.start) as usize));
        self.text.push_str(span.of(src));
        self
    }
    pub(super) fn mark(&mut self, src: &str, span: Span, m: Mark) -> &mut Self {
        self.marks.push((self.text.len(), m));
        self.src(src, span)
    }
    /// Replaces each copy of the source text at `span` with `with`, which maps back to the span.
    pub(super) fn replace_src(&mut self, span: Span, with: &str) {
        let (s, e) = (span.start as usize, span.end as usize);
        let mut i = 0;
        while i < self.segs.len() {
            let (t, o, l) = self.segs[i];
            if s < o || o + l < e {
                i += 1;
                continue;
            }
            let at = t + s - o;
            self.text.replace_range(at..at + e - s, with);
            let shift = |x: &mut usize| *x = *x + with.len() - (e - s);
            for g in &mut self.segs[i + 1..] {
                shift(&mut g.0);
            }
            for m in self.marks.iter_mut().filter(|m| m.0 > at) {
                shift(&mut m.0);
            }
            let parts: Vec<_> = [(t, o, s - o), (at, s, e - s), (at + with.len(), e, o + l - e)]
                .into_iter()
                .filter(|p| p.2 > 0)
                .collect();
            let n = parts.len();
            self.segs.splice(i..=i, parts);
            i += n;
        }
    }
    pub(crate) fn append(&mut self, o: Code) -> &mut Self {
        let d = self.text.len();
        self.segs.extend(o.segs.into_iter().map(|(a, b, c)| (a + d, b, c)));
        self.marks.extend(o.marks.into_iter().map(|(a, m)| (a + d, m)));
        self.text.push_str(&o.text);
        self
    }
}

pub(crate) fn js_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('\'');
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '\'' => o.push_str("\\'"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\u{2028}' => o.push_str("\\u2028"),
            '\u{2029}' => o.push_str("\\u2029"),
            _ => o.push(c),
        }
    }
    o.push('\'');
    o
}

pub(super) fn tpl_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('`', "\\`").replace("${", "\\${")
}
