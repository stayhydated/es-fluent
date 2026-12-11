use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct SourcePosition {
    pub(super) line: usize,
    pub(super) column: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct EntryLocation {
    pub(super) id_position: SourcePosition,
    pub(super) start: usize,
    pub(super) end: usize,
}

pub(super) struct FtlSourceMap<'a> {
    source: &'a str,
    line_starts: Vec<usize>,
    entries: HashMap<&'a str, EntryLocation>,
}

impl<'a> FtlSourceMap<'a> {
    pub(super) fn new(source: &'a str) -> Self {
        let mut line_starts = vec![0];
        for (offset, byte) in source.bytes().enumerate() {
            if byte == b'\n' && offset + 1 < source.len() {
                line_starts.push(offset + 1);
            }
        }

        // The resource has already parsed. Only unindented definitions start
        // entries, even when a continuation line looks like another definition.
        // Walk backwards so each entry ends at the next definition or comment.
        let mut entries = HashMap::new();
        let mut end = source.len();
        for (index, &start) in line_starts.iter().enumerate().rev() {
            let line = &source[start..line_starts.get(index + 1).copied().unwrap_or(source.len())];
            if line.starts_with('#') {
                end = start;
            } else if line.starts_with(|ch: char| ch.is_ascii_alphabetic() || ch == '-')
                && let Some((key, _)) = line.split_once('=')
            {
                entries.insert(
                    key.trim_end(),
                    EntryLocation {
                        id_position: SourcePosition {
                            line: index + 1,
                            column: 1,
                        },
                        start,
                        end,
                    },
                );
                end = start;
            }
        }
        Self {
            source,
            line_starts,
            entries,
        }
    }

    pub(super) fn find_entry(&self, key: &str) -> Option<EntryLocation> {
        self.entries.get(key).copied()
    }

    pub(super) fn find_attribute(&self, entry: EntryLocation, id: &str) -> Option<SourcePosition> {
        let first_line = self.line_index(entry.start);
        let last_line = self.line_index(entry.end.saturating_sub(1));

        for line_index in first_line..=last_line {
            let line = self.line(line_index);
            let trimmed = line.trim_start();
            let leading = line.len() - trimmed.len();
            let Some(rest) = trimmed.strip_prefix('.') else {
                continue;
            };
            let Some(after_id) = rest.strip_prefix(id) else {
                continue;
            };
            if after_id.trim_start().starts_with('=') {
                return Some(self.position(self.line_starts[line_index] + leading));
            }
        }

        None
    }

    pub(super) fn find_variable(&self, entry: EntryLocation, name: &str) -> Option<SourcePosition> {
        let needle = format!("${name}");
        let mut offset = entry.start;

        while offset < entry.end {
            let relative = self.source[offset..entry.end].find(&needle)?;
            let candidate = offset + relative;
            let after = candidate + needle.len();
            if self.is_variable_boundary(after) {
                return Some(self.position(candidate));
            }
            offset = after;
        }

        None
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

    fn line(&self, index: usize) -> &str {
        let start = self.line_starts[index];
        let end = self
            .line_starts
            .get(index + 1)
            .map_or(self.source.len(), |next| next.saturating_sub(1));
        &self.source[start..end]
    }

    fn is_variable_boundary(&self, offset: usize) -> bool {
        self.source[offset..]
            .chars()
            .next()
            .is_none_or(|ch| !is_identifier_continue(ch))
    }
}

fn is_identifier_continue(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-')
}
