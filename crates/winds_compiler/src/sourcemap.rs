//! The source map from the JS to the `.winds` file. oxc's printer maps the JS to the
//! rewritten module, the reactive pass's chunks map that to the module, and the
//! module's segments map it to the source. Generated code maps to nothing.

use oxc_sourcemap::{SourceMap, SourceMapBuilder};

/// `(offset in the output, offset in the input, len)`. A list of them is sorted by the first field.
pub type Seg = (usize, usize, usize);

/// The input offset of an output offset, or `None` inside generated text.
pub fn locate(segs: &[Seg], pos: usize) -> Option<usize> {
    let i = segs.partition_point(|s| s.0 <= pos).checked_sub(1)?;
    let (at, from, len) = segs[i];
    (pos - at < len).then(|| from + pos - at)
}

/// The printer's map, carried back to `src` and written as JSON.
pub fn compose(
    printed: &SourceMap,
    rewritten: &str,
    chunks: &[Seg],
    module: &[Seg],
    src: &str,
    filename: &str,
) -> String {
    let (from, to) = (Lines::new(rewritten), Lines::new(src));
    let mut map = SourceMapBuilder::default();
    let id = map.set_source_and_content(filename, src);
    for t in printed.get_tokens() {
        let at = t
            .get_source_id()
            .and_then(|_| from.offset(t.get_src_line(), t.get_src_col()))
            .and_then(|p| locate(chunks, p))
            .and_then(|p| locate(module, p));
        match at {
            Some(p) => {
                let (line, col) = to.position(p);
                map.add_token(t.get_dst_line(), t.get_dst_col(), line, col, Some(id), None);
            }
            None => map.add_token(t.get_dst_line(), t.get_dst_col(), 0, 0, None, None),
        }
    }
    map.into_sourcemap().to_json_string()
}

/// Lines of a text, with columns in UTF-16 units as source maps count them.
struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
    /// In ASCII text a column is a byte count, so no line is walked.
    ascii: bool,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str) -> Self {
        let starts = std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect();
        Self { text, starts, ascii: text.is_ascii() }
    }

    fn offset(&self, line: u32, col: u32) -> Option<usize> {
        let start = *self.starts.get(line as usize)?;
        if self.ascii {
            let end = self.starts.get(line as usize + 1).map_or(self.text.len(), |&e| e - 1);
            return (start + col as usize <= end).then_some(start + col as usize);
        }
        let mut units = 0;
        for (i, c) in self.text[start..].char_indices() {
            if units >= col || c == '\n' {
                return (units == col).then_some(start + i);
            }
            units += c.len_utf16() as u32;
        }
        (units == col).then_some(self.text.len())
    }

    fn position(&self, offset: usize) -> (u32, u32) {
        let line = self.starts.partition_point(|&s| s <= offset) - 1;
        let start = self.starts[line];
        if self.ascii {
            return (line as u32, (offset - start) as u32);
        }
        let col = self.text.get(start..offset).map_or(0, |s| s.encode_utf16().count());
        (line as u32, col as u32)
    }
}
