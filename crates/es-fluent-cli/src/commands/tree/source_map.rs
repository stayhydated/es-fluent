#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct SourcePosition {
    pub(super) line: usize,
    pub(super) column: usize,
}

pub(super) struct FtlSourceMap<'a> {
    source: &'a str,
    line_starts: Vec<usize>,
}

impl<'a> FtlSourceMap<'a> {
    pub(super) fn new(source: &'a str) -> Self {
        let mut line_starts = vec![0];
        for (offset, byte) in source.bytes().enumerate() {
            if byte == b'\n' && offset + 1 < source.len() {
                line_starts.push(offset + 1);
            }
        }

        Self {
            source,
            line_starts,
        }
    }

    pub(super) fn identifier_position(&self, id: &str) -> Option<SourcePosition> {
        Some(self.position(self.source.substr_range(id)?.start))
    }

    // Fluent identifier slices exclude the preceding `-`, `.` or `$`.
    pub(super) fn prefixed_position(&self, id: &str) -> Option<SourcePosition> {
        let start = self.source.substr_range(id)?.start;
        Some(self.position(start.checked_sub(1)?))
    }

    fn position(&self, offset: usize) -> SourcePosition {
        let line_index = self.line_index(offset);
        SourcePosition {
            line: line_index + 1,
            column: self.source[self.line_starts[line_index]..offset]
                .chars()
                .count()
                + 1,
        }
    }

    fn line_index(&self, offset: usize) -> usize {
        match self.line_starts.binary_search(&offset) {
            Ok(index) => index,
            Err(index) => index.saturating_sub(1),
        }
    }
}
