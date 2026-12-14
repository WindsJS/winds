//! Just enough of a JavaScript lexer to find bracket boundaries: it skips strings,
//! template literals, comments, regular expressions and, in markup expressions, JSX.
//! Real parsing is done by oxc.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tok {
    Ident,
    Punct(u8),
    Str,
    Template,
    Regex,
    Num,
    Comment,
    Newline,
    /// A JSX element or fragment, a habit from React.
    Jsx,
}

pub struct Lexer<'a> {
    b: &'a [u8],
    pub pos: usize,
    regex_ok: bool,
    /// Skip JSX where an expression starts. Off in the logic, where `<T>(x: T) => x` is a generic arrow.
    jsx: bool,
}

pub fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c == b'$' || c >= 0x80
}

pub fn is_ident_char(c: u8) -> bool {
    is_ident_start(c) || c.is_ascii_digit()
}

/// Keywords after which a `/` starts a regular expression.
fn expr_keyword(word: &[u8]) -> bool {
    matches!(
        word,
        b"return"
            | b"typeof"
            | b"instanceof"
            | b"in"
            | b"of"
            | b"new"
            | b"delete"
            | b"void"
            | b"throw"
            | b"case"
            | b"do"
            | b"else"
            | b"yield"
            | b"await"
    )
}

impl Iterator for Lexer<'_> {
    type Item = (Tok, usize, usize);

    /// Next token as `(kind, start, end)`. Spaces, tabs and `\r` are skipped; `\n` is a token.
    fn next(&mut self) -> Option<Self::Item> {
        self.token()
    }
}

impl<'a> Lexer<'a> {
    pub fn new(b: &'a [u8], pos: usize) -> Self {
        Self { b, pos, regex_ok: true, jsx: false }
    }

    fn at(&self, i: usize) -> u8 {
        self.b.get(i).copied().unwrap_or(0)
    }

    fn token(&mut self) -> Option<(Tok, usize, usize)> {
        while matches!(self.at(self.pos), b' ' | b'\t' | b'\r' | 0x0c) {
            self.pos += 1;
        }
        let s = self.pos;
        let c = *self.b.get(s)?;
        if c == b'<' && self.jsx && self.regex_ok && self.jsx_element() {
            self.regex_ok = false;
            return Some((Tok::Jsx, s, self.pos));
        }
        let tok = match c {
            b'\n' => {
                self.pos += 1;
                return Some((Tok::Newline, s, s + 1));
            }
            b'/' if self.at(s + 1) == b'/' => {
                while self.pos < self.b.len() && self.b[self.pos] != b'\n' {
                    self.pos += 1;
                }
                return Some((Tok::Comment, s, self.pos));
            }
            b'/' if self.at(s + 1) == b'*' => {
                self.pos += 2;
                while self.pos < self.b.len() && !(self.b[self.pos] == b'*' && self.at(self.pos + 1) == b'/') {
                    self.pos += 1;
                }
                self.pos = (self.pos + 2).min(self.b.len());
                return Some((Tok::Comment, s, self.pos));
            }
            b'/' if self.regex_ok => {
                self.regex();
                Tok::Regex
            }
            b'\'' | b'"' => {
                self.string(c);
                Tok::Str
            }
            b'`' => {
                self.template();
                Tok::Template
            }
            b'0'..=b'9' => {
                while is_ident_char(self.at(self.pos)) || self.at(self.pos) == b'.' {
                    self.pos += 1;
                }
                Tok::Num
            }
            c if is_ident_start(c) => {
                while is_ident_char(self.at(self.pos)) {
                    self.pos += 1;
                }
                Tok::Ident
            }
            _ => {
                self.pos += 1;
                Tok::Punct(c)
            }
        };
        self.regex_ok = match tok {
            Tok::Ident => expr_keyword(&self.b[s..self.pos]),
            Tok::Punct(b')' | b']') => false,
            Tok::Punct(_) => true,
            _ => false,
        };
        Some((tok, s, self.pos))
    }

    fn string(&mut self, quote: u8) {
        self.pos += 1;
        while self.pos < self.b.len() {
            match self.b[self.pos] {
                b'\\' => self.pos += 2,
                b'\n' => return, // unterminated: stop at the line end
                c => {
                    self.pos += 1;
                    if c == quote {
                        return;
                    }
                }
            }
        }
        self.pos = self.pos.min(self.b.len());
    }

    fn template(&mut self) {
        self.pos += 1;
        while self.pos < self.b.len() {
            match self.b[self.pos] {
                b'\\' => self.pos += 2,
                b'`' => {
                    self.pos += 1;
                    return;
                }
                b'$' if self.at(self.pos + 1) == b'{' => {
                    self.pos += 2;
                    self.skip_balanced(b'}');
                }
                _ => self.pos += 1,
            }
        }
        self.pos = self.pos.min(self.b.len());
    }

    fn regex(&mut self) {
        self.pos += 1;
        let mut class = false;
        while self.pos < self.b.len() {
            match self.b[self.pos] {
                b'\\' => self.pos += 1,
                b'[' => class = true,
                b']' => class = false,
                b'/' if !class => {
                    self.pos += 1;
                    while is_ident_char(self.at(self.pos)) {
                        self.pos += 1;
                    }
                    return;
                }
                b'\n' => return,
                _ => {}
            }
            self.pos += 1;
        }
        self.pos = self.pos.min(self.b.len());
    }

    /// At `<`: skips `<a b="c" {...d}>…</a>`, `<a />` or `<>…</>`, or returns false and stays.
    fn jsx_element(&mut self) -> bool {
        let start = self.pos;
        let ok = self.jsx_tag();
        if !ok {
            self.pos = start;
        }
        ok
    }

    fn jsx_name(&mut self) -> usize {
        let s = self.pos;
        while is_ident_char(self.at(self.pos)) || matches!(self.at(self.pos), b'-' | b'.' | b':') {
            self.pos += 1;
        }
        self.pos - s
    }

    fn jsx_tag(&mut self) -> bool {
        self.pos += 1;
        if self.at(self.pos) != b'>' && !(is_ident_start(self.at(self.pos)) && self.jsx_name() > 0) {
            return false;
        }
        loop {
            while self.at(self.pos).is_ascii_whitespace() {
                self.pos += 1;
            }
            match self.at(self.pos) {
                b'/' if self.at(self.pos + 1) == b'>' => {
                    self.pos += 2;
                    return true;
                }
                b'>' => {
                    self.pos += 1;
                    break;
                }
                b'{' => {
                    self.pos += 1;
                    if self.skip_balanced(b'}').is_none() {
                        return false;
                    }
                }
                c if is_ident_start(c) => {
                    self.jsx_name();
                    if self.at(self.pos) == b'=' {
                        self.pos += 1;
                        match self.at(self.pos) {
                            q @ (b'"' | b'\'') => {
                                let Some(n) = self.b[self.pos + 1..].iter().position(|&c| c == q) else { return false };
                                self.pos += n + 2;
                            }
                            b'{' => {
                                self.pos += 1;
                                if self.skip_balanced(b'}').is_none() {
                                    return false;
                                }
                            }
                            _ => return false,
                        }
                    }
                }
                _ => return false,
            }
        }
        // Children: text, `{expr}` and elements, up to the closing tag.
        while self.pos < self.b.len() {
            match self.b[self.pos] {
                b'{' => {
                    self.pos += 1;
                    if self.skip_balanced(b'}').is_none() {
                        return false;
                    }
                }
                b'<' if self.at(self.pos + 1) == b'/' => {
                    self.pos += 2;
                    self.jsx_name();
                    while self.at(self.pos).is_ascii_whitespace() {
                        self.pos += 1;
                    }
                    if self.at(self.pos) != b'>' {
                        return false;
                    }
                    self.pos += 1;
                    return true;
                }
                b'<' => {
                    if !self.jsx_tag() {
                        return false;
                    }
                }
                _ => self.pos += 1,
            }
        }
        false
    }

    /// Consumes tokens up to and including the bracket `close` that matches depth 0.
    /// Returns the offset of that bracket, or `None` at end of input.
    pub fn skip_balanced(&mut self, close: u8) -> Option<usize> {
        let mut stack = vec![close];
        let saved = self.regex_ok;
        self.regex_ok = true;
        while let Some((tok, s, _)) = self.next() {
            if let Tok::Punct(c) = tok {
                match c {
                    b'(' => stack.push(b')'),
                    b'[' => stack.push(b']'),
                    b'{' => stack.push(b'}'),
                    b')' | b']' | b'}' => {
                        // On a mismatch, unwind to the bracket it closes (if any).
                        if let Some(i) = stack.iter().rposition(|&x| x == c) {
                            stack.truncate(i);
                            if stack.is_empty() {
                                self.regex_ok = saved;
                                return Some(s);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        None
    }
}

/// Offset of the bracket that closes the one at `open` (`(`, `[` or `{`) in markup.
pub fn matching(b: &[u8], open: usize) -> Option<usize> {
    let close = match b[open] {
        b'(' => b')',
        b'[' => b']',
        _ => b'}',
    };
    Lexer { jsx: true, ..Lexer::new(b, open + 1) }.skip_balanced(close)
}

/// Splits `start..end` at `sep` bytes that are outside brackets, strings and comments.
pub fn split_top(b: &[u8], start: usize, end: usize, sep: u8) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let lx = Lexer::new(&b[..end], start);
    let mut seg = start;
    let mut depth = 0i32;
    for (tok, s, e) in lx {
        match tok {
            Tok::Punct(b'(' | b'[' | b'{') => depth += 1,
            Tok::Punct(b')' | b']' | b'}') => depth -= 1,
            Tok::Punct(c) if c == sep && depth == 0 => {
                out.push((seg, s));
                seg = e;
            }
            _ => {}
        }
    }
    out.push((seg, end));
    out
}

/// Offset of the first identifier `word` outside brackets in `start..end`.
pub fn find_word(b: &[u8], start: usize, end: usize, word: &[u8]) -> Option<usize> {
    let lx = Lexer::new(&b[..end], start);
    let mut depth = 0i32;
    for (tok, s, e) in lx {
        match tok {
            Tok::Punct(b'(' | b'[' | b'{') => depth += 1,
            Tok::Punct(b')' | b']' | b'}') => depth -= 1,
            Tok::Ident if depth == 0 && &b[s..e] == word => return Some(s),
            _ => {}
        }
    }
    None
}

/// Trims ASCII whitespace from both ends of `start..end`.
pub fn trim(b: &[u8], mut start: usize, mut end: usize) -> (usize, usize) {
    while start < end && b[start].is_ascii_whitespace() {
        start += 1;
    }
    while end > start && b[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    (start, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(src: &str) -> Option<usize> {
        matching(src.as_bytes(), 0)
    }

    #[test]
    fn skips_strings_templates_comments_regex() {
        assert_eq!(close("{a}"), Some(2));
        assert_eq!(close("{'}'}"), Some(4));
        assert_eq!(close("{`${ {a:1} }`}"), Some(13));
        assert_eq!(close("{/* } */ x}"), Some(10));
        assert_eq!(close("{x.replace(/}/g, '')}"), Some(20));
        assert_eq!(close("{a / b}"), Some(6));
        assert_eq!(close("{ {} "), None);
    }

    #[test]
    fn skips_jsx_in_markup_expressions() {
        assert_eq!(close("{ok && <p class=\"a}\">Don't {x}</p>}"), Some(34));
        assert_eq!(close("{xs.map((x) => <li key={x}><b>{x}</b></li>)}"), Some(43));
        assert_eq!(close("{<>a</>}"), Some(7));
        assert_eq!(close("{a < b ? c : d}"), Some(14));
        assert_eq!(close("{f(<T,>(x: T) => x)}"), Some(19));
    }

    #[test]
    fn splits_at_top_level() {
        let s = "a; f(b; c); `;`; d";
        let parts: Vec<_> =
            split_top(s.as_bytes(), 0, s.len(), b';').into_iter().map(|(a, b)| s[a..b].trim()).collect();
        assert_eq!(parts, ["a", "f(b; c)", "`;`", "d"]);
        assert_eq!(find_word(b"x of (of) of y", 0, 14, b"of"), Some(2));
    }
}
