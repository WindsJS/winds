//! The Winds formatter, with no options. The logic goes through dprint and the style
//! through malva; the markup printer here keeps what every space in the markup renders.
//!
//! The output is the logic, the markup and the `<style>` block, a blank line apart.

mod check;
mod doc;
mod embed;
mod logic;
mod markup;

use winds_syntax::{Diagnostic, Span, Style};

/// Line width, in columns.
const WIDTH: usize = 100;

/// The formatted file, or the problems that keep it from being formatted.
pub fn format(src: &str) -> Result<String, Vec<Diagnostic>> {
    // The printers write `\n`; a file written with `\r\n` gets them back at the end.
    let crlf = src.contains("\r\n");
    let text = src.replace("\r\n", "\n");
    let doc = winds_syntax::parse(&text);
    if !doc.diagnostics.is_empty() {
        return Err(at_source(src, doc.diagnostics));
    }
    let mut ts = embed::Ts::default();
    let logic = logic::format(&doc.logic, &text, &mut ts).map_err(|d| at_source(src, d))?;
    let markup = markup::format(&doc, &text, &mut ts);
    let style = doc.style.as_ref().map(|s| style(s, &text)).unwrap_or_default();
    let mut out = [logic, markup, style].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n");
    if !out.is_empty() {
        out.push('\n');
    }
    if !check::same(&doc, &text, &winds_syntax::parse(&out), &out) {
        return Err(vec![internal("the formatted file would not compile to the same page")]);
    }
    Ok(if crlf { out.replace('\n', "\r\n") } else { out })
}

/// `<style>` with its CSS formatted and indented, or as written when malva cannot read it.
fn style(s: &Style, src: &str) -> String {
    let open = &src[s.span.start as usize..s.content.start as usize];
    let css = s.content.of(src);
    if css.trim().is_empty() {
        return format!("{open}</style>");
    }
    match embed::css(css, WIDTH - 2) {
        Some(out) => {
            let body: String =
                out.lines().map(|l| if l.is_empty() { "\n".into() } else { format!("  {l}\n") }).collect();
            format!("{open}\n{body}</style>")
        }
        None => format!("{open}{css}</style>"),
    }
}

pub(crate) fn internal(message: &str) -> Diagnostic {
    Diagnostic {
        code: "W0002",
        message: format!("Internal formatter error: {message}"),
        span: Span::default(),
        help: Some("Please report this with the file that caused it.".into()),
        fix: Vec::new(),
    }
}

/// Moves spans from the text without `\r` back onto the source.
fn at_source(src: &str, mut diags: Vec<Diagnostic>) -> Vec<Diagnostic> {
    // Where each removed `\r` was, counted in the text without them.
    let removed: Vec<u32> = src.match_indices("\r\n").enumerate().map(|(k, (i, _))| (i - k) as u32).collect();
    let map = |o: u32| o + removed.partition_point(|&r| r <= o) as u32;
    for d in &mut diags {
        d.span = Span { start: map(d.span.start), end: map(d.span.end) };
    }
    diags
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_point_into_a_crlf_source() {
        let src = "state a = 1\r\n\r\n<p>{a}\r\n";
        let err = format(src).unwrap_err();
        assert_eq!(err[0].code, "W0201");
        let at = err[0].span.start as usize;
        assert_eq!(&src[at..at + 1], "p");
    }

    #[test]
    fn crlf_comes_back() {
        assert_eq!(format("state a=1\r\n<p>{a}</p>\r\n").unwrap(), "state a = 1\r\n\r\n<p>{a}</p>\r\n");
    }
}
