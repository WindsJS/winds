//! A Wadler-style document and its printer, as in Prettier: a group prints on one line
//! when it fits, and a fill puts as many of its parts on each line as fit.

use unicode_width::UnicodeWidthStr;

pub enum Doc {
    /// Printed as is. A newline inside breaks the enclosing groups.
    Text(String),
    /// A space, or a newline when its group breaks.
    Line,
    /// Nothing, or a newline when its group breaks.
    SoftLine,
    /// Always a newline.
    HardLine,
    Indent(Box<Doc>),
    /// The flag is set when the contents hold a forced break.
    Group(Box<Doc>, bool),
    /// Contents and separators alternate: `[content, separator, content, …]`.
    Fill(Vec<Doc>),
    Concat(Vec<Doc>),
}

pub fn text(s: impl Into<String>) -> Doc {
    Doc::Text(s.into())
}

pub fn indent(d: Doc) -> Doc {
    Doc::Indent(Box::new(d))
}

pub fn group(d: Doc) -> Doc {
    let breaks = d.breaks();
    Doc::Group(Box::new(d), breaks)
}

impl Doc {
    pub fn breaks(&self) -> bool {
        match self {
            Doc::Text(s) => s.contains('\n'),
            Doc::HardLine => true,
            Doc::Line | Doc::SoftLine => false,
            Doc::Indent(d) => d.breaks(),
            Doc::Group(_, b) => *b,
            Doc::Fill(v) | Doc::Concat(v) => v.iter().any(Doc::breaks),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Flat,
    Break,
}

#[derive(Clone, Copy)]
enum Cmd<'a> {
    Doc(&'a Doc),
    /// The rest of a fill, from a content part on.
    Fill(&'a [Doc]),
}

type Frame<'a> = (usize, Mode, Cmd<'a>);

pub fn print(doc: &Doc, width: usize) -> String {
    let mut out = String::new();
    let mut col = 0;
    let mut stack: Vec<Frame> = vec![(0, Mode::Break, Cmd::Doc(doc))];
    while let Some((ind, mode, cmd)) = stack.pop() {
        let d = match cmd {
            Cmd::Doc(d) => d,
            Cmd::Fill(parts) => {
                fill(parts, ind, mode, width.saturating_sub(col) as isize, &mut stack);
                continue;
            }
        };
        match d {
            Doc::Text(s) => {
                out.push_str(s);
                col = match s.rfind('\n') {
                    Some(i) => s[i + 1..].width(),
                    None => col + s.width(),
                };
            }
            Doc::Concat(v) => stack.extend(v.iter().rev().map(|d| (ind, mode, Cmd::Doc(d)))),
            Doc::Indent(d) => stack.push((ind + 2, mode, Cmd::Doc(d))),
            Doc::Group(d, breaks) => {
                let flat = !breaks
                    && (mode == Mode::Flat
                        || fits(&[(ind, Mode::Flat, Cmd::Doc(d))], &stack, width as isize - col as isize, false));
                stack.push((ind, if flat { Mode::Flat } else { Mode::Break }, Cmd::Doc(d)));
            }
            Doc::Fill(parts) => stack.push((ind, mode, Cmd::Fill(parts))),
            Doc::Line if mode == Mode::Flat => {
                out.push(' ');
                col += 1;
            }
            Doc::SoftLine if mode == Mode::Flat => {}
            Doc::Line | Doc::SoftLine | Doc::HardLine => {
                out.truncate(out.trim_end_matches(' ').len());
                out.push('\n');
                out.extend(std::iter::repeat_n(' ', ind));
                col = ind;
            }
        }
    }
    out
}

/// Prettier's fill: a separator breaks only when the content after it does not fit.
fn fill<'a>(parts: &'a [Doc], ind: usize, mode: Mode, rem: isize, stack: &mut Vec<Frame<'a>>) {
    let Some(content) = parts.first() else { return };
    let flat = |docs: &[&'a Doc]| {
        let cmds: Vec<Frame> = docs.iter().map(|d| (ind, Mode::Flat, Cmd::Doc(d))).collect();
        fits(&cmds, &[], rem, true)
    };
    let content_fits = flat(&[content]);
    let content_mode = if content_fits { Mode::Flat } else { Mode::Break };
    let Some(sep) = parts.get(1) else {
        stack.push((ind, content_mode, Cmd::Doc(content)));
        return;
    };
    let sep_mode = match parts.get(2) {
        None => content_mode,
        Some(next) => {
            stack.push((ind, mode, Cmd::Fill(&parts[2..])));
            if flat(&[content, sep, next]) { Mode::Flat } else { Mode::Break }
        }
    };
    stack.push((ind, sep_mode, Cmd::Doc(sep)));
    stack.push((ind, content_mode, Cmd::Doc(content)));
}

/// Whether `next` fits in `rem` columns, followed by the `rest` of the line.
fn fits(next: &[Frame], rest: &[Frame], mut rem: isize, must_be_flat: bool) -> bool {
    let mut cmds: Vec<(Mode, Cmd)> = next.iter().rev().map(|&(_, m, c)| (m, c)).collect();
    let mut rest_idx = rest.len();
    while rem >= 0 {
        let Some((mode, cmd)) = cmds.pop() else {
            if rest_idx == 0 {
                return true;
            }
            rest_idx -= 1;
            cmds.push((rest[rest_idx].1, rest[rest_idx].2));
            continue;
        };
        let d = match cmd {
            Cmd::Doc(d) => d,
            Cmd::Fill(parts) => {
                cmds.extend(parts.iter().rev().map(|d| (mode, Cmd::Doc(d))));
                continue;
            }
        };
        match d {
            Doc::Text(s) => match s.find('\n') {
                Some(i) => return rem >= s[..i].width() as isize,
                None => rem -= s.width() as isize,
            },
            Doc::Concat(v) | Doc::Fill(v) => cmds.extend(v.iter().rev().map(|d| (mode, Cmd::Doc(d)))),
            Doc::Indent(d) => cmds.push((mode, Cmd::Doc(d))),
            Doc::Group(d, breaks) => {
                if must_be_flat && *breaks {
                    return false;
                }
                cmds.push((if *breaks { Mode::Break } else { mode }, Cmd::Doc(d)));
            }
            Doc::Line | Doc::SoftLine if mode == Mode::Break => return true,
            Doc::HardLine => return true,
            Doc::Line => rem -= 1,
            Doc::SoftLine => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(n: usize) -> Doc {
        let mut parts = Vec::new();
        for i in 0..n {
            if i > 0 {
                parts.push(Doc::Line);
            }
            parts.push(text(format!("w{i}")));
        }
        Doc::Fill(parts)
    }

    #[test]
    fn group_breaks_only_when_too_wide() {
        let doc = |w| {
            group(Doc::Concat(vec![
                text("<p>"),
                indent(Doc::Concat(vec![Doc::SoftLine, text(w)])),
                Doc::SoftLine,
                text("</p>"),
            ]))
        };
        assert_eq!(print(&doc("short"), 20), "<p>short</p>");
        assert_eq!(print(&doc("a much longer text"), 20), "<p>\n  a much longer text\n</p>");
    }

    #[test]
    fn fill_wraps_words() {
        assert_eq!(print(&words(7), 8), "w0 w1 w2\nw3 w4 w5\nw6");
    }

    #[test]
    fn hard_lines_break_groups_and_blank_lines_have_no_spaces() {
        let doc = group(indent(Doc::Concat(vec![text("a"), Doc::HardLine, Doc::HardLine, text("b")])));
        assert_eq!(print(&doc, 80), "a\n\n  b");
    }
}
