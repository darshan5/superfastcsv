//! Splits decoded text into rows of cells.

use super::{Dialect, Rows, Standard};

/// Parses `text` with `dialect`. Never fails: malformed quoting is read the
/// way most spreadsheet programs read it (an unclosed quote runs to the end
/// of the file; text after a closing quote is kept).
pub fn parse(text: &str, dialect: &Dialect) -> Rows {
    match dialect.standard {
        Standard::Ascii => parse_ascii(text),
        Standard::DelimiterOnly => parse_plain(text, &dialect.delimiter),
        Standard::Backslash => parse_quoted(text, &dialect.delimiter, true),
        _ => parse_quoted(text, &dialect.delimiter, false),
    }
}

fn parse_ascii(text: &str) -> Rows {
    let text = text.strip_suffix('\u{1e}').unwrap_or(text);
    if text.is_empty() {
        return Vec::new();
    }
    // A line break after each record separator is common; drop it.
    text.split('\u{1e}')
        .map(|r| r.strip_prefix("\r\n").or_else(|| r.strip_prefix('\n')).unwrap_or(r))
        .map(|r| r.split('\u{1f}').map(str::to_string).collect())
        .collect()
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    let text = text
        .strip_suffix('\n')
        .map(|t| t.strip_suffix('\r').unwrap_or(t))
        .unwrap_or(text);
    let empty = text.is_empty();
    text.split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .filter(move |_| !empty)
}

fn parse_plain(text: &str, delim: &str) -> Rows {
    lines(text)
        .map(|l| {
            if delim.is_empty() {
                vec![l.to_string()]
            } else {
                l.split(delim).map(str::to_string).collect()
            }
        })
        .collect()
}

fn parse_quoted(text: &str, delim: &str, backslash: bool) -> Rows {
    let b = text.as_bytes();
    let d = delim.as_bytes();
    let mut rows: Rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell: Vec<u8> = Vec::new();
    let mut i = 0;
    let n = b.len();
    // Set once the current row has any content, so a trailing line break
    // doesn't add an empty row.
    let mut row_started = false;
    // Push `cell` as a String. Splitting only happens on ASCII bytes or on the
    // delimiter's full UTF-8 sequence, so the bytes stay valid UTF-8.
    let take = |cell: &mut Vec<u8>| {
        String::from_utf8(std::mem::take(cell)).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
    };
    while i < n {
        let c = b[i];
        if c == b'"' && cell.is_empty() {
            // Quoted section.
            row_started = true;
            i += 1;
            loop {
                if i >= n {
                    break;
                }
                let q = b[i];
                if backslash && q == b'\\' && i + 1 < n {
                    cell.push(b[i + 1]);
                    i += 2;
                } else if q == b'"' {
                    if !backslash && i + 1 < n && b[i + 1] == b'"' {
                        cell.push(b'"');
                        i += 2;
                    } else {
                        i += 1;
                        break;
                    }
                } else {
                    cell.push(q);
                    i += 1;
                }
            }
            continue;
        }
        if !d.is_empty() && b[i..].starts_with(d) {
            row.push(take(&mut cell));
            row_started = true;
            i += d.len();
            continue;
        }
        if c == b'\n' || c == b'\r' {
            if row_started || !cell.is_empty() {
                row.push(take(&mut cell));
            }
            rows.push(std::mem::take(&mut row));
            row_started = false;
            i += if c == b'\r' && i + 1 < n && b[i + 1] == b'\n' {
                2
            } else {
                1
            };
            continue;
        }
        if backslash && c == b'\\' && i + 1 < n {
            cell.push(b[i + 1]);
            i += 2;
            row_started = true;
            continue;
        }
        cell.push(c);
        row_started = true;
        i += 1;
    }
    if row_started || !cell.is_empty() || !row.is_empty() {
        row.push(take(&mut cell));
        rows.push(row);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(delim: &str, standard: Standard) -> Dialect {
        Dialect {
            delimiter: delim.into(),
            standard,
            ..Dialect::default()
        }
    }

    #[test]
    fn rfc4180() {
        let r = parse(
            "a,b,c\n1,\"x,y\",\"say \"\"hi\"\"\"\r\n2,\"multi\nline\",\n",
            &d(",", Standard::Rfc4180),
        );
        assert_eq!(
            r,
            vec![
                vec!["a", "b", "c"],
                vec!["1", "x,y", "say \"hi\""],
                vec!["2", "multi\nline", ""],
            ]
        );
    }

    #[test]
    fn empty_lines_are_rows() {
        let r = parse("a\n\nb\n", &d(",", Standard::Rfc4180));
        assert_eq!(r, vec![vec!["a".to_string()], vec![], vec!["b".to_string()]]);
        assert!(parse("", &d(",", Standard::Rfc4180)).is_empty());
    }

    #[test]
    fn multi_char_and_unicode_delimiters() {
        let r = parse("a||b||\"c||d\"\n", &d("||", Standard::Rfc4180));
        assert_eq!(r, vec![vec!["a", "b", "c||d"]]);
        let r = parse("é¦ü¦\"x\"\n", &d("¦", Standard::Rfc4180));
        assert_eq!(r, vec![vec!["é", "ü", "x"]]);
    }

    #[test]
    fn delimiter_only_ignores_quotes() {
        let r = parse("\"a,b\",c\n", &d(",", Standard::DelimiterOnly));
        assert_eq!(r, vec![vec!["\"a", "b\"", "c"]]);
    }

    #[test]
    fn backslash_escapes() {
        let r = parse("a\\,b,\"q\\\"x\"\n", &d(",", Standard::Backslash));
        assert_eq!(r, vec![vec!["a,b", "q\"x"]]);
    }

    #[test]
    fn ascii_separated() {
        let r = parse("a\u{1f}b\u{1e}c\u{1f}d\u{1e}", &d(",", Standard::Ascii));
        assert_eq!(r, vec![vec!["a", "b"], vec!["c", "d"]]);
    }

    #[test]
    fn unclosed_quote_runs_to_end() {
        let r = parse("a,\"b\nc", &d(",", Standard::Rfc4180));
        assert_eq!(r, vec![vec!["a", "b\nc"]]);
    }
}
