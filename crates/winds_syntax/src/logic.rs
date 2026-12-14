//! Finds where the logic ends and desugars `prop`/`state`/`derived`/`effect`
//! into plain TypeScript of the same length, so oxc spans equal source spans.

use crate::ast::{Decl, DeclKind, Diagnostic, Logic, Span};
use crate::js::{Lexer, Tok, is_ident_char, is_ident_start};

const BLOCKS: [&[u8]; 6] = [b"if", b"for", b"switch", b"await", b"snippet", b"render"];

/// Words that may legally follow an identifier, so `state in x` is not a declaration.
const OPERATOR_WORDS: [&[u8]; 8] = [b"as", b"satisfies", b"in", b"of", b"instanceof", b"is", b"extends", b"implements"];

/// Does markup start at `i`? (`<tag`, `<!--` or an `@` block.)
pub fn markup_starts(b: &[u8], i: usize) -> bool {
    match b.get(i) {
        // `<>` is a React fragment: markup, so the lint can rewrite it.
        Some(b'<') => {
            b.get(i + 1).is_some_and(|&c| c.is_ascii_alphabetic() || c == b'>') || b[i..].starts_with(b"<!--")
        }
        Some(b'@') => BLOCKS
            .iter()
            .any(|kw| b[i + 1..].starts_with(kw) && !b.get(i + 1 + kw.len()).is_some_and(|&c| is_ident_char(c))),
        _ => false,
    }
}

fn first_non_ws(b: &[u8], mut i: usize) -> usize {
    while matches!(b.get(i), Some(b' ' | b'\t' | b'\r')) {
        i += 1;
    }
    i
}

pub fn parse(src: &str, diags: &mut Vec<Diagnostic>) -> Logic {
    let b = src.as_bytes();
    let mut code = b.to_vec();
    let mut decls = Vec::new();

    let start = first_non_ws(b, 0);
    if markup_starts(b, start) {
        return Logic { span: Span::new(0, 0), code: String::new(), decls };
    }

    let lx = Lexer::new(b, 0);
    let mut depth = 0i32; // all bracket kinds
    let mut braces = 0i32; // `{` only: 0 means top level
    let mut stmt_start = true;
    let mut end = b.len();

    for (tok, s, e) in lx {
        match tok {
            Tok::Newline => {
                if depth == 0 {
                    let i = first_non_ws(b, e);
                    if markup_starts(b, i) {
                        end = i;
                        break;
                    }
                }
                stmt_start = true;
                continue;
            }
            Tok::Comment => continue,
            Tok::Punct(c) => {
                match c {
                    b'(' | b'[' => depth += 1,
                    b'{' => {
                        depth += 1;
                        braces += 1;
                    }
                    b')' | b']' => depth -= 1,
                    b'}' => {
                        depth -= 1;
                        braces -= 1;
                    }
                    _ => {}
                }
                stmt_start = matches!(c, b';' | b'{' | b'}');
                continue;
            }
            Tok::Ident if stmt_start => {
                if let Some(d) = keyword(b, &mut code, s, e, braces == 0) {
                    if matches!(d.kind, DeclKind::Prop { .. }) && !d.top_level {
                        diags.push(Diagnostic {
                            code: "W0101",
                            message: "`prop` is only allowed at the top level".into(),
                            span: d.span,
                            help: Some("Move this prop declaration out of the function or block.".into()),
                            fix: Vec::new(),
                        });
                    }
                    decls.push(d);
                }
            }
            _ => {}
        }
        stmt_start = false;
    }

    // An unclosed bracket swallows the markup: recover at the first column-0 markup line.
    if end == b.len() && depth > 0 {
        let mut i = 0;
        while let Some(nl) = b[i..].iter().position(|&c| c == b'\n') {
            i += nl + 1;
            if markup_starts(b, i) {
                end = i;
                diags.push(Diagnostic {
                    code: "W0102",
                    message: "Unclosed bracket in the logic section".into(),
                    span: Span::new(0, end),
                    help: Some("Close every `(`, `[` and `{` before the markup starts.".into()),
                    fix: Vec::new(),
                });
                decls.retain(|d| (d.span.end as usize) <= end);
                break;
            }
        }
    }

    // Trailing whitespace belongs to neither part.
    let mut logic_end = end;
    while logic_end > 0 && b[logic_end - 1].is_ascii_whitespace() {
        logic_end -= 1;
    }
    code.truncate(logic_end);
    Logic {
        span: Span::new(0, logic_end),
        code: String::from_utf8(code).expect("only ASCII bytes are replaced"),
        decls,
    }
}

/// Recognizes a keyword at `s..e` and blanks it in `code`.
fn keyword(b: &[u8], code: &mut [u8], s: usize, e: usize, top_level: bool) -> Option<Decl> {
    let word = &b[s..e];
    let kind = match word {
        b"prop" => DeclKind::Prop { optional: false, rest: false },
        b"state" => DeclKind::State,
        b"derived" => DeclKind::Derived,
        b"effect" => DeclKind::Effect,
        _ => return None,
    };
    // The keyword must be followed, on the same line, by what it declares.
    let mut i = e;
    while matches!(b.get(i), Some(b' ' | b'\t')) {
        i += 1;
    }
    if i == e {
        return None;
    }
    let next = *b.get(i)?;
    let follows_name = || {
        let mut j = i;
        while b.get(j).is_some_and(|&c| is_ident_char(c)) {
            j += 1;
        }
        !OPERATOR_WORDS.contains(&&b[i..j])
    };
    let ok = match kind {
        DeclKind::Effect => next == b'{',
        DeclKind::Prop { .. } => (is_ident_start(next) && follows_name()) || b[i..].starts_with(b"..."),
        _ => (is_ident_start(next) && follows_name()) || next == b'{' || next == b'[',
    };
    if !ok {
        return None;
    }

    let replacement: &[u8] = match kind {
        DeclKind::Prop { .. } => b"let ",
        DeclKind::State => b"let  ",
        DeclKind::Derived => b"let    ",
        DeclKind::Effect => b"      ",
    };
    code[s..e].copy_from_slice(replacement);

    let mut kind = kind;
    if let DeclKind::Prop { optional, rest } = &mut kind {
        if b[i..].starts_with(b"...") {
            code[i..i + 3].copy_from_slice(b"   ");
            *rest = true;
        } else {
            let mut j = i;
            while b.get(j).is_some_and(|&c| is_ident_char(c)) {
                j += 1;
            }
            if b.get(j) == Some(&b'?') && b.get(j + 1) != Some(&b'?') {
                code[j] = b' ';
                *optional = true;
            }
        }
    }
    Some(Decl { kind, span: Span::new(s, e), top_level })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(src: &str) -> (Logic, Vec<Diagnostic>) {
        let mut d = Vec::new();
        (parse(src, &mut d), d)
    }

    #[test]
    fn desugars_keywords_same_length() {
        let src = "prop title = 'x'\nprop onsave?: () => void\nprop ...rest\nstate n: number = 0\nderived d = n * 2\neffect { console.log(n) }\n\n<p>{n}</p>";
        let (l, d) = run(src);
        assert!(d.is_empty());
        assert_eq!(l.span.end as usize, src.find("\n\n<p>").unwrap());
        assert_eq!(l.code.len(), l.span.end as usize);
        assert_eq!(
            l.code,
            "let  title = 'x'\nlet  onsave : () => void\nlet     rest\nlet   n: number = 0\nlet     d = n * 2\n       { console.log(n) }"
        );
        let kinds: Vec<_> = l.decls.iter().map(|d| d.kind).collect();
        assert_eq!(
            kinds,
            [
                DeclKind::Prop { optional: false, rest: false },
                DeclKind::Prop { optional: true, rest: false },
                DeclKind::Prop { optional: false, rest: true },
                DeclKind::State,
                DeclKind::Derived,
                DeclKind::Effect,
            ]
        );
    }

    #[test]
    fn keywords_used_as_identifiers_stay() {
        let src = "let state = 1\nif (prop in obj) state = 2\nconst x = state as number\nfor (prop of list) {}\neffect(fn)\nconst o = { state: 1, effect }";
        let (l, _) = run(src);
        assert_eq!(l.code, src);
        assert!(l.decls.is_empty());
    }

    #[test]
    fn logic_ends_at_markup_outside_brackets() {
        let src = "function f() {\n<div>not markup</div>\n}\nconst s = `\n<p>`\n@if (x) { <p/> }";
        let (l, _) = run(src);
        assert_eq!(&src[l.span.end as usize..], "\n@if (x) { <p/> }");
    }

    #[test]
    fn no_logic() {
        let (l, _) = run("  <p>hi</p>");
        assert_eq!(l.span, Span::new(0, 0));
    }

    #[test]
    fn local_state_and_prop_error() {
        let (l, d) = run("function f() {\n  state n = 0\n  prop p = 1\n}\n<p/>");
        assert_eq!(l.decls.len(), 2);
        assert!(!l.decls[0].top_level);
        assert_eq!(d[0].code, "W0101");
    }

    #[test]
    fn recovers_from_unclosed_bracket() {
        let (l, d) = run("function f() {\n  state n = 0\n<p>{n}</p>");
        assert_eq!(d[0].code, "W0102");
        assert_eq!(l.code, "function f() {\n  let   n = 0");
    }
}
