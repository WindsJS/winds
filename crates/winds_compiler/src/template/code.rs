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
    pub(super) fn s(&mut self, t: &str) -> &mut Self {
        self.text.push_str(t);
        self
    }
    pub(super) fn src(&mut self, src: &str, span: Span) -> &mut Self {
        self.segs.push((self.text.len(), span.start as usize, (span.end - span.start) as usize));
        self.text.push_str(span.of(src));
        self
    }
    pub(super) fn mark(&mut self, src: &str, span: Span, m: Mark) -> &mut Self {
        self.marks.push((self.text.len(), m));
        self.src(src, span)
    }
    pub(super) fn append(&mut self, o: Code) -> &mut Self {
        let d = self.text.len();
        self.segs.extend(o.segs.into_iter().map(|(a, b, c)| (a + d, b, c)));
        self.marks.extend(o.marks.into_iter().map(|(a, m)| (a + d, m)));
        self.text.push_str(&o.text);
        self
    }
}

pub(super) fn js_str(s: &str) -> String {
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
