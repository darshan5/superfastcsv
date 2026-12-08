//! Turns rows of cells back into text.

use super::{Dialect, Standard};

/// What to do with line breaks inside cells when the standard (Delimiter
/// Only) can't represent them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewlinePolicy {
    /// Refuse to save (the caller asks the user).
    Refuse,
    /// Replace each line break with a space.
    Replace,
    /// Remove line breaks.
    Remove,
}

#[derive(Debug, PartialEq, Eq)]
pub enum WriteError {
    /// Delimiter Only can't save these cells (row, column) without losing
    /// line breaks or delimiters.
    Unrepresentable { cells: Vec<(usize, usize)>, newline: bool },
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WriteError::Unrepresentable { cells, newline } => {
                let (r, c) = cells[0];
                write!(
                    f,
                    "{} cell(s) contain {} that Delimiter Only can't save (first at row {}, column {})",
                    cells.len(),
                    if *newline { "line breaks" } else { "the delimiter" },
                    r + 1,
                    c + 1
                )
            }
        }
    }
}

/// Writes `rows`. With `dialect.trailing_delimiters` every row is padded
/// with empty cells to the table's width (so a rectangular file stays
/// rectangular after edits); without it, each row's trailing empty cells are
/// dropped.
pub fn write(rows: &[Vec<String>], dialect: &Dialect, newlines: NewlinePolicy) -> Result<String, WriteError> {
    let nl = dialect.line_ending.as_str();
    let (sep, end) = match dialect.standard {
        Standard::Ascii => ("\u{1f}", "\u{1e}"),
        _ => (dialect.delimiter.as_str(), nl),
    };
    if dialect.standard == Standard::DelimiterOnly && newlines == NewlinePolicy::Refuse {
        let mut bad = Vec::new();
        let mut newline = false;
        for (r, row) in rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                let has_nl = cell.contains(['\n', '\r']);
                if has_nl || (!sep.is_empty() && cell.contains(sep)) {
                    newline |= has_nl;
                    bad.push((r, c));
                }
            }
        }
        if !bad.is_empty() {
            return Err(WriteError::Unrepresentable { cells: bad, newline });
        }
    }
    let mut out = String::with_capacity(
        rows.iter()
            .map(|r| r.iter().map(|c| c.len() + 1).sum::<usize>() + 2)
            .sum(),
    );
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    for row in rows {
        let n = if dialect.trailing_delimiters {
            width
        } else {
            row.iter().rposition(|c| !c.is_empty()).map_or(0, |i| i + 1)
        };
        for c in 0..n {
            if c > 0 {
                out.push_str(sep);
            }
            let cell = row.get(c).map_or("", String::as_str);
            write_cell(&mut out, cell, dialect, sep, newlines);
        }
        out.push_str(end);
    }
    Ok(out)
}

/// Minimal RFC 4180 quoting: only a quote, a line break or the delimiter
/// needs it. Leading and trailing spaces are kept without quotes.
fn needs_quotes(cell: &str, sep: &str) -> bool {
    cell.contains(['"', '\n', '\r']) || (!sep.is_empty() && cell.contains(sep))
}

fn write_cell(out: &mut String, cell: &str, dialect: &Dialect, sep: &str, newlines: NewlinePolicy) {
    match dialect.standard {
        Standard::Ascii => out.push_str(cell),
        Standard::DelimiterOnly => match newlines {
            NewlinePolicy::Replace => out.push_str(&cell.replace("\r\n", " ").replace(['\n', '\r'], " ")),
            NewlinePolicy::Remove => out.push_str(&cell.replace(['\n', '\r'], "")),
            NewlinePolicy::Refuse => out.push_str(cell),
        },
        Standard::Backslash => {
            if cell.contains(['\n', '\r']) || (!sep.is_empty() && cell.contains(sep)) {
                out.push('"');
                for ch in cell.chars() {
                    if ch == '"' || ch == '\\' {
                        out.push('\\');
                    }
                    out.push(ch);
                }
                out.push('"');
            } else {
                for ch in cell.chars() {
                    if ch == '"' || ch == '\\' {
                        out.push('\\');
                    }
                    out.push(ch);
                }
            }
        }
        Standard::Rfc4180 | Standard::AllQuotes | Standard::SparseQuotes => {
            let quote = match dialect.standard {
                Standard::AllQuotes => true,
                Standard::SparseQuotes => cell.is_empty() || needs_quotes(cell, sep),
                _ => needs_quotes(cell, sep),
            };
            if quote {
                out.push('"');
                out.push_str(&cell.replace('"', "\"\""));
                out.push('"');
            } else {
                out.push_str(cell);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{LineEnding, parse};
    use super::*;

    fn dialect(standard: Standard) -> Dialect {
        Dialect {
            delimiter: ",".into(),
            standard,
            line_ending: LineEnding::Lf,
            trailing_delimiters: true,
        }
    }

    fn rows(v: &[&[&str]]) -> Vec<Vec<String>> {
        v.iter().map(|r| r.iter().map(|s| s.to_string()).collect()).collect()
    }

    #[test]
    fn round_trips_every_standard() {
        let data = rows(&[&["a", "b,c", "say \"hi\""], &["multi\nline", "", "x\\y"]]);
        for st in [
            Standard::Rfc4180,
            Standard::AllQuotes,
            Standard::SparseQuotes,
            Standard::Backslash,
            Standard::Ascii,
        ] {
            let d = dialect(st);
            let text = write(&data, &d, NewlinePolicy::Refuse).unwrap();
            assert_eq!(parse(&text, &d), data, "{st:?}: {text:?}");
        }
    }

    #[test]
    fn quoting_styles() {
        let data = rows(&[&["a", ""]]);
        assert_eq!(
            write(&data, &dialect(Standard::Rfc4180), NewlinePolicy::Refuse).unwrap(),
            "a,\n"
        );
        assert_eq!(
            write(&data, &dialect(Standard::AllQuotes), NewlinePolicy::Refuse).unwrap(),
            "\"a\",\"\"\n"
        );
        assert_eq!(
            write(&data, &dialect(Standard::SparseQuotes), NewlinePolicy::Refuse).unwrap(),
            "a,\"\"\n"
        );
    }

    #[test]
    fn delimiter_only_newlines() {
        let data = rows(&[&["a\nb", "c"]]);
        let d = dialect(Standard::DelimiterOnly);
        assert!(write(&data, &d, NewlinePolicy::Refuse).is_err());
        assert_eq!(write(&data, &d, NewlinePolicy::Replace).unwrap(), "a b,c\n");
        assert_eq!(write(&data, &d, NewlinePolicy::Remove).unwrap(), "ab,c\n");
    }

    #[test]
    fn trailing_delimiters_pad_or_trim() {
        let mut d = dialect(Standard::Rfc4180);
        d.line_ending = LineEnding::CrLf;
        let data = rows(&[&["a"], &["b", "c", ""], &[" spaced ", ""]]);
        // On (the default): every row is padded to the table width, and
        // leading/trailing spaces don't need quotes.
        assert_eq!(
            write(&data, &d, NewlinePolicy::Refuse).unwrap(),
            "a,,\r\nb,c,\r\n spaced ,,\r\n"
        );
        // Off: each row's trailing empty cells are dropped.
        d.trailing_delimiters = false;
        assert_eq!(
            write(&data, &d, NewlinePolicy::Refuse).unwrap(),
            "a\r\nb,c\r\n spaced \r\n"
        );
    }
}
