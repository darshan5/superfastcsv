//! Table operations as pure functions on rows of cells. No UI code, so the
//! CLI uses them too.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

pub type Rows = Vec<Vec<String>>;

/// The number of columns: the longest row.
pub fn width(rows: &[Vec<String>]) -> usize {
    rows.iter().map(Vec::len).max().unwrap_or(0)
}

pub fn cell(rows: &[Vec<String>], r: usize, c: usize) -> &str {
    rows.get(r).and_then(|row| row.get(c)).map_or("", String::as_str)
}

/// Sets a cell, growing the table as needed.
pub fn set_cell(rows: &mut Rows, r: usize, c: usize, value: String) {
    if rows.len() <= r {
        rows.resize_with(r + 1, Vec::new);
    }
    let row = &mut rows[r];
    if row.len() <= c {
        if value.is_empty() {
            return;
        }
        row.resize(c + 1, String::new());
    }
    row[c] = value;
}

// ------------------------------------------------------------------ sorting

/// A number in `s`, allowing thousands separators, a currency sign, a
/// percent sign and surrounding spaces.
pub fn number(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    if let Ok(v) = t.parse::<f64>() {
        return v.is_finite().then_some(v);
    }
    let cleaned: String = t
        .trim_start_matches(['$', '€', '£', '¥'])
        .trim_end_matches('%')
        .chars()
        .filter(|&c| c != ',' && c != '_' && c != ' ')
        .collect();
    cleaned.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Compares cells: numbers numerically and before text, text naturally
/// ("a2" < "a10"), empty cells last.
pub fn compare_cells(a: &str, b: &str, case_sensitive: bool) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        _ => {}
    }
    match (number(a), number(b)) {
        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => natural(a, b, case_sensitive),
    }
}

/// Natural order: digit runs compare as numbers ("a2" < "a10"), the rest
/// character by character (case-folded unless `case_sensitive`). Ties
/// between case variants fall back to plain ordering so the sort is stable.
fn natural(a: &str, b: &str, case_sensitive: bool) -> Ordering {
    let (x, y) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    while i < x.len() && j < y.len() {
        let (p, q) = (x[i], y[j]);
        if p.is_ascii_digit() && q.is_ascii_digit() {
            let (si, sj) = (i, j);
            while i < x.len() && x[i].is_ascii_digit() {
                i += 1;
            }
            while j < y.len() && y[j].is_ascii_digit() {
                j += 1;
            }
            let m = trim_zeros(&x[si..i]);
            let n = trim_zeros(&y[sj..j]);
            let o = m.len().cmp(&n.len()).then_with(|| m.cmp(n));
            if o != Ordering::Equal {
                return o;
            }
        } else if p.is_ascii() && q.is_ascii() {
            let o = if case_sensitive {
                p.cmp(&q)
            } else {
                p.to_ascii_lowercase().cmp(&q.to_ascii_lowercase())
            };
            if o != Ordering::Equal {
                return o;
            }
            i += 1;
            j += 1;
        } else {
            // Non-ASCII: compare whole characters.
            let c = a[i..].chars().next().unwrap_or('\0');
            let d = b[j..].chars().next().unwrap_or('\0');
            let o = if case_sensitive {
                c.cmp(&d)
            } else {
                c.to_lowercase().cmp(d.to_lowercase())
            };
            if o != Ordering::Equal {
                return o;
            }
            i += c.len_utf8();
            j += d.len_utf8();
        }
    }
    (x.len() - i)
        .cmp(&(y.len() - j))
        .then_with(|| if case_sensitive { Ordering::Equal } else { a.cmp(b) })
}

fn trim_zeros(d: &[u8]) -> &[u8] {
    let k = d.iter().position(|&c| c != b'0').unwrap_or(d.len());
    &d[k..]
}

/// A cell's sort key, computed once per row instead of on every comparison.
enum SortKey<'a> {
    Number(f64),
    Text(&'a str),
    Empty,
}

impl SortKey<'_> {
    fn of(s: &str) -> SortKey<'_> {
        if s.is_empty() {
            SortKey::Empty
        } else if let Some(n) = number(s) {
            SortKey::Number(n)
        } else {
            SortKey::Text(s)
        }
    }
}

/// Sorts the rows below `header_rows` by column `col` (stable). Same order
/// as [`compare_cells`]; empty cells stay last either way.
pub fn sort_by_column(rows: &mut Rows, col: usize, descending: bool, header_rows: usize, case_sensitive: bool) {
    let start = header_rows.min(rows.len());
    let body = &rows[start..];
    let keys: Vec<SortKey> = body
        .iter()
        .map(|r| SortKey::of(r.get(col).map_or("", String::as_str)))
        .collect();
    let mut order: Vec<usize> = (0..body.len()).collect();
    order.sort_by(|&i, &j| {
        let o = match (&keys[i], &keys[j]) {
            (SortKey::Empty, SortKey::Empty) => return Ordering::Equal,
            (SortKey::Empty, _) => return Ordering::Greater,
            (_, SortKey::Empty) => return Ordering::Less,
            (SortKey::Number(x), SortKey::Number(y)) => x.partial_cmp(y).unwrap_or(Ordering::Equal),
            (SortKey::Number(_), SortKey::Text(_)) => Ordering::Less,
            (SortKey::Text(_), SortKey::Number(_)) => Ordering::Greater,
            (SortKey::Text(x), SortKey::Text(y)) => natural(x, y, case_sensitive),
        };
        if descending { o.reverse() } else { o }
    });
    let mut taken: Vec<Option<Vec<String>>> = rows.drain(start..).map(Some).collect();
    rows.extend(order.into_iter().map(|i| taken[i].take().expect("each index once")));
}

/// Sorts columns right of `header_cols` by the values in row `row`.
pub fn sort_by_row(rows: &mut Rows, row: usize, descending: bool, header_cols: usize, case_sensitive: bool) {
    let mut t = transpose(rows);
    sort_by_column(&mut t, row, descending, header_cols, case_sensitive);
    *rows = transpose(&t);
}

// ------------------------------------------------------------ restructuring

/// Rows become columns. Trailing empty cells are dropped from each row.
pub fn transpose(rows: &[Vec<String>]) -> Rows {
    let w = width(rows);
    let mut out: Rows = (0..w).map(|_| Vec::with_capacity(rows.len())).collect();
    for (c, col) in out.iter_mut().enumerate() {
        for row in rows {
            col.push(row.get(c).cloned().unwrap_or_default());
        }
    }
    for row in &mut out {
        trim_trailing_empty(row);
    }
    out
}

fn trim_trailing_empty(row: &mut Vec<String>) {
    while row.last().is_some_and(String::is_empty) {
        row.pop();
    }
}

/// Removes rows (below the header) equal to an earlier row, comparing only
/// `key_cols` when given. Returns how many were removed.
pub fn remove_duplicate_rows(rows: &mut Rows, header_rows: usize, key_cols: Option<&[usize]>) -> usize {
    let before = rows.len();
    let mut seen: HashSet<Vec<String>> = HashSet::new();
    let mut i = 0;
    rows.retain(|row| {
        i += 1;
        if i <= header_rows {
            return true;
        }
        let mut key: Vec<String> = match key_cols {
            Some(cols) => cols.iter().map(|&c| row.get(c).cloned().unwrap_or_default()).collect(),
            None => row.clone(),
        };
        trim_trailing_empty(&mut key);
        seen.insert(key)
    });
    before - rows.len()
}

/// Removes rows whose cells are all empty. Returns how many were removed.
pub fn remove_empty_rows(rows: &mut Rows, header_rows: usize) -> usize {
    let before = rows.len();
    let mut i = 0;
    rows.retain(|row| {
        i += 1;
        i <= header_rows || row.iter().any(|c| !c.is_empty())
    });
    before - rows.len()
}

/// Removes columns whose cells are all empty. Returns how many were removed.
pub fn remove_empty_columns(rows: &mut Rows) -> usize {
    let w = width(rows);
    let keep: Vec<bool> = (0..w)
        .map(|c| rows.iter().any(|r| r.get(c).is_some_and(|s| !s.is_empty())))
        .collect();
    for row in rows.iter_mut() {
        let mut c = 0;
        row.retain(|_| {
            c += 1;
            keep[c - 1]
        });
    }
    keep.iter().filter(|k| !**k).count()
}

pub fn insert_rows(rows: &mut Rows, at: usize, n: usize) {
    if rows.len() < at {
        rows.resize_with(at, Vec::new);
    }
    rows.splice(at..at, (0..n).map(|_| Vec::new()));
}

pub fn remove_rows(rows: &mut Rows, from: usize, n: usize) {
    let end = (from + n).min(rows.len());
    if from < end {
        rows.drain(from..end);
    }
}

pub fn insert_columns(rows: &mut Rows, at: usize, n: usize) {
    for row in rows.iter_mut() {
        if row.len() > at {
            row.splice(at..at, (0..n).map(|_| String::new()));
        }
    }
}

pub fn remove_columns(rows: &mut Rows, from: usize, n: usize) {
    for row in rows.iter_mut() {
        let end = (from + n).min(row.len());
        if from < end {
            row.drain(from..end);
        }
    }
}

/// Moves columns `from..from + n` so they start before column `gap` (a
/// position between columns, `0..=width`, counted before the move). Returns
/// the block's new first column, or `None` when the move changes nothing.
/// Rows shorter than the touched range are padded.
pub fn move_columns(rows: &mut Rows, from: usize, n: usize, gap: usize) -> Option<usize> {
    if n == 0 || (gap >= from && gap <= from + n) {
        return None;
    }
    let to = if gap > from { gap - n } else { gap };
    let need = (from + n).max(gap);
    for row in rows.iter_mut() {
        if row.len() < need {
            row.resize(need, String::new());
        }
        if gap > from {
            row[from..gap].rotate_left(n);
        } else {
            row[gap..from + n].rotate_right(n);
        }
    }
    Some(to)
}

// ------------------------------------------------------------- cell text

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseOp {
    Upper,
    Lower,
    Title,
    UpperCamel,
    LowerCamel,
    UpperSnake,
    LowerSnake,
    Acronym,
}

fn words(s: &str) -> Vec<String> {
    // Splits on non-alphanumerics and on lower→upper changes ("fooBar").
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut prev_lower = false;
    for c in s.chars() {
        if !c.is_alphanumeric() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            prev_lower = false;
            continue;
        }
        if c.is_uppercase() && prev_lower && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        prev_lower = c.is_lowercase() || c.is_ascii_digit();
        cur.push(c);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn capitalize(w: &str) -> String {
    let mut c = w.chars();
    c.next().map_or_else(String::new, |f| {
        f.to_uppercase().chain(c.flat_map(char::to_lowercase)).collect()
    })
}

pub fn apply_case(s: &str, op: CaseOp) -> String {
    match op {
        CaseOp::Upper => s.to_uppercase(),
        CaseOp::Lower => s.to_lowercase(),
        CaseOp::Title => {
            let mut out = String::with_capacity(s.len());
            let mut start = true;
            for c in s.chars() {
                if start && c.is_alphanumeric() {
                    out.extend(c.to_uppercase());
                } else {
                    out.extend(c.to_lowercase());
                }
                start = !c.is_alphanumeric() && c != '\'';
            }
            out
        }
        CaseOp::UpperCamel => words(s).iter().map(|w| capitalize(w)).collect(),
        CaseOp::LowerCamel => {
            let w = words(s);
            w.iter()
                .enumerate()
                .map(|(i, w)| if i == 0 { w.to_lowercase() } else { capitalize(w) })
                .collect()
        }
        CaseOp::UpperSnake => words(s).iter().map(|w| w.to_uppercase()).collect::<Vec<_>>().join("_"),
        CaseOp::LowerSnake => words(s).iter().map(|w| w.to_lowercase()).collect::<Vec<_>>().join("_"),
        CaseOp::Acronym => words(s)
            .iter()
            .filter_map(|w| w.chars().next())
            .flat_map(char::to_uppercase)
            .collect(),
    }
}

// --------------------------------------------------------- clipboard text

/// Cells as tab-separated text (quoting cells that contain tabs, quotes or
/// line breaks), the format spreadsheets paste.
pub fn to_tsv(rows: &[Vec<String>]) -> String {
    let mut out = String::new();
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        for (j, c) in row.iter().enumerate() {
            if j > 0 {
                out.push('\t');
            }
            if c.contains(['\t', '"', '\n', '\r']) {
                out.push('"');
                out.push_str(&c.replace('"', "\"\""));
                out.push('"');
            } else {
                out.push_str(c);
            }
        }
    }
    out
}

pub fn to_markdown(rows: &[Vec<String>]) -> String {
    let w = width(rows).max(1);
    let esc = |s: &str| s.replace('|', "\\|").replace('\n', "<br>");
    let line = |row: &[String]| {
        let cells: Vec<String> = (0..w).map(|c| esc(row.get(c).map_or("", String::as_str))).collect();
        format!("| {} |", cells.join(" | "))
    };
    let mut out = Vec::new();
    let empty = Vec::new();
    out.push(line(rows.first().unwrap_or(&empty)));
    out.push(format!("|{}", " --- |".repeat(w)));
    for row in rows.iter().skip(1) {
        out.push(line(row));
    }
    out.join("\n")
}

pub fn to_html(rows: &[Vec<String>]) -> String {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let mut out = String::from("<table>\n");
    for row in rows {
        out.push_str("  <tr>");
        for c in row {
            out.push_str("<td>");
            out.push_str(&esc(c));
            out.push_str("</td>");
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</table>");
    out
}

/// Reads clipboard text as a table: a Markdown table, tab-separated text,
/// or (when it has no tabs) a detected delimiter.
pub fn parse_clipboard(text: &str) -> Rows {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() >= 2 && lines.iter().all(|l| l.trim_start().starts_with('|')) {
        return lines
            .iter()
            .filter(|l| !l.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')))
            .map(|l| {
                let mut cells = split_markdown_row(l.trim());
                // The outer pipes leave empty first and last pieces.
                if cells.first().is_some_and(|c| c.trim().is_empty()) {
                    cells.remove(0);
                }
                if cells.len() > 1 && cells.last().is_some_and(|c| c.trim().is_empty()) {
                    cells.pop();
                }
                cells.iter().map(|c| c.trim().replace("<br>", "\n")).collect()
            })
            .collect();
    }
    let delimiter = if text.contains('\t') || !text.contains(['\n']) && !text.contains(',') {
        "\t".to_string()
    } else {
        crate::csv::detect_delimiter(text)
    };
    let d = crate::csv::Dialect {
        delimiter,
        ..crate::csv::Dialect::default()
    };
    crate::csv::parse(text, &d)
}

/// Splits a Markdown table row on `|`, reading `\|` as a literal pipe.
fn split_markdown_row(line: &str) -> Vec<String> {
    let mut cells = vec![String::new()];
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&'|') {
            chars.next();
            cells.last_mut().expect("never empty").push('|');
        } else if c == '|' {
            cells.push(String::new());
        } else {
            cells.last_mut().expect("never empty").push(c);
        }
    }
    cells
}

// ------------------------------------------------------------ generators

/// `count` values of a series. `spec` is "start [step]": numbers count
/// ("5 3" → 5, 8, 11); text ending in a number counts that number
/// ("ID-007" → ID-007, ID-008); other text repeats.
pub fn series(spec: &str, count: usize) -> Vec<String> {
    let mut parts = spec.split_whitespace();
    let start = parts.next().unwrap_or("1");
    let step: f64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    if let Ok(v) = start.parse::<f64>() {
        let decimals = start.split('.').nth(1).map_or(0, str::len).max(parts_decimals(spec));
        return (0..count)
            .map(|i| format!("{:.*}", decimals, v + step * i as f64))
            .collect();
    }
    let digits_at = start.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + 1);
    let (prefix, digits) = start.split_at(digits_at);
    if let Ok(n) = digits.parse::<i64>() {
        let step = step as i64;
        return (0..count)
            .map(|i| format!("{prefix}{:0w$}", n + step * i as i64, w = digits.len()))
            .collect();
    }
    vec![start.to_string(); count]
}

fn parts_decimals(spec: &str) -> usize {
    spec.split_whitespace()
        .nth(1)
        .and_then(|s| s.split('.').nth(1))
        .map_or(0, str::len)
}

/// A random (version 4) UUID.
/// The cells of the rectangle between `from` and `to`, starting at `from`
/// and moving toward `to`: down (or up) each column in turn when it spans
/// several rows, otherwise along the row.
pub fn cells_from(from: (usize, usize), to: (usize, usize)) -> Vec<(usize, usize)> {
    let span = |a: usize, b: usize| -> Vec<usize> {
        if a <= b {
            (a..=b).collect()
        } else {
            (b..=a).rev().collect()
        }
    };
    let (rows, cols) = (span(from.0, to.0), span(from.1, to.1));
    if rows.len() > 1 {
        cols.iter().flat_map(|&c| rows.iter().map(move |&r| (r, c))).collect()
    } else {
        rows.iter().flat_map(|&r| cols.iter().map(move |&c| (r, c))).collect()
    }
}

/// A whole number, as Fill Series counts from ("7", " -3 ", "+2").
pub fn whole_number(s: &str) -> Option<i64> {
    s.trim().parse().ok()
}

pub fn uuid_v4() -> String {
    let mut b = [0u8; 16];
    let _ = getrandom::fill(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

// ------------------------------------------------------------- analysis

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Stats {
    pub count: usize,
    pub numeric: usize,
    pub empty: usize,
    pub sum: f64,
    pub mean: f64,
    pub min: f64,
    pub max: f64,
    pub median: f64,
    pub std_dev: f64,
    pub min_len: usize,
    pub max_len: usize,
}

/// Statistics over cell values.
pub fn stats<'a>(values: impl Iterator<Item = &'a str>) -> Stats {
    let mut s = Stats {
        min_len: usize::MAX,
        ..Stats::default()
    };
    let mut nums = Vec::new();
    for v in values {
        s.count += 1;
        if v.is_empty() {
            s.empty += 1;
        }
        let len = v.chars().count();
        s.min_len = s.min_len.min(len);
        s.max_len = s.max_len.max(len);
        if let Some(n) = number(v) {
            nums.push(n);
        }
    }
    if s.count == 0 {
        s.min_len = 0;
    }
    s.numeric = nums.len();
    if !nums.is_empty() {
        let n = nums.len() as f64;
        s.sum = nums.iter().sum();
        s.mean = s.sum / n;
        s.std_dev = (nums.iter().map(|x| (x - s.mean).powi(2)).sum::<f64>() / n).sqrt();
        nums.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
        s.min = nums[0];
        s.max = nums[nums.len() - 1];
        let m = nums.len() / 2;
        s.median = if nums.len() % 2 == 0 {
            (nums[m - 1] + nums[m]) / 2.0
        } else {
            nums[m]
        };
    }
    s
}

/// Each distinct value with how often it occurs, most frequent first.
pub fn unique_values<'a>(values: impl Iterator<Item = &'a str>) -> Vec<(String, usize)> {
    let mut m: HashMap<&str, usize> = HashMap::new();
    for v in values {
        *m.entry(v).or_default() += 1;
    }
    let mut v: Vec<(String, usize)> = m.into_iter().map(|(k, n)| (k.to_string(), n)).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| compare_cells(&a.0, &b.0, false)));
    v
}

/// A number for display: integers without decimals, others with up to 6.
pub fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{v:.0}")
    } else {
        let s = format!("{v:.6}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// Column labels: A, B, …, Z, AA, AB, …
pub fn column_letters(mut c: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (c % 26) as u8);
        if c < 26 {
            break;
        }
        c = c / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn fill_order_starts_at_the_first_cell() {
        use super::cells_from;
        assert_eq!(cells_from((1, 0), (3, 0)), [(1, 0), (2, 0), (3, 0)]);
        // Selected upwards: counts upwards from where it started.
        assert_eq!(cells_from((3, 0), (1, 0)), [(3, 0), (2, 0), (1, 0)]);
        assert_eq!(cells_from((0, 2), (0, 0)), [(0, 2), (0, 1), (0, 0)]);
        // A block goes down each column in turn.
        assert_eq!(cells_from((0, 0), (1, 1)), [(0, 0), (1, 0), (0, 1), (1, 1)]);
        assert_eq!(super::whole_number(" -3 "), Some(-3));
        assert_eq!(super::whole_number("1.5"), None);
    }

    use super::*;

    fn rows(v: &[&[&str]]) -> Rows {
        v.iter().map(|r| r.iter().map(|s| s.to_string()).collect()).collect()
    }

    #[test]
    fn moves_columns() {
        let mut t = rows(&[&["a", "b", "c", "d"], &["1", "2"]]);
        // B before D.
        assert_eq!(move_columns(&mut t, 1, 1, 3), Some(2));
        assert_eq!(t[0], ["a", "c", "b", "d"]);
        assert_eq!(t[1], ["1", "", "2"]);
        // C..B (two columns) to the front.
        assert_eq!(move_columns(&mut t, 1, 2, 0), Some(0));
        assert_eq!(t[0], ["c", "b", "a", "d"]);
        // To the very end.
        assert_eq!(move_columns(&mut t, 0, 1, 4), Some(3));
        assert_eq!(t[0], ["b", "a", "d", "c"]);
        // Dropping on itself or its own edges does nothing.
        assert_eq!(move_columns(&mut t, 1, 2, 1), None);
        assert_eq!(move_columns(&mut t, 1, 2, 2), None);
        assert_eq!(move_columns(&mut t, 1, 2, 3), None);
        assert_eq!(t[0], ["b", "a", "d", "c"]);
    }

    #[test]
    fn sorts_numbers_text_and_empties() {
        let mut t = rows(&[&["h"], &["10"], &["b"], &[""], &["9"], &["a2"], &["a10"], &["1,000"]]);
        sort_by_column(&mut t, 0, false, 1, false);
        let col: Vec<&str> = t.iter().map(|r| r[0].as_str()).collect();
        assert_eq!(col, ["h", "9", "10", "1,000", "a2", "a10", "b", ""]);
        sort_by_column(&mut t, 0, true, 1, false);
        let col: Vec<&str> = t.iter().map(|r| r[0].as_str()).collect();
        assert_eq!(col, ["h", "b", "a10", "a2", "1,000", "10", "9", ""]);
    }

    #[test]
    fn dedupes_and_removes_empties() {
        let mut t = rows(&[&["h"], &["a", "1"], &["a", "1", ""], &["a", "2"], &[], &["", ""]]);
        // Trailing empty cells don't make rows differ, so the two empty rows
        // are duplicates of each other too.
        assert_eq!(remove_duplicate_rows(&mut t.clone(), 1, Some(&[0])), 3);
        assert_eq!(remove_duplicate_rows(&mut t, 1, None), 2);
        assert_eq!(remove_empty_rows(&mut t, 1), 1);
        assert_eq!(t, rows(&[&["h"], &["a", "1"], &["a", "2"]]));
    }

    #[test]
    fn transposes() {
        let t = rows(&[&["a", "b"], &["c"]]);
        assert_eq!(transpose(&t), rows(&[&["a", "c"], &["b"]]));
    }

    #[test]
    fn cases() {
        assert_eq!(apply_case("hello wORLD", CaseOp::Title), "Hello World");
        assert_eq!(apply_case("first name", CaseOp::UpperCamel), "FirstName");
        assert_eq!(apply_case("First Name", CaseOp::LowerCamel), "firstName");
        assert_eq!(apply_case("firstName", CaseOp::LowerSnake), "first_name");
        assert_eq!(apply_case("portable network graphics", CaseOp::Acronym), "PNG");
    }

    #[test]
    fn series_and_letters() {
        assert_eq!(series("5 3", 3), ["5", "8", "11"]);
        assert_eq!(series("ID-007", 2), ["ID-007", "ID-008"]);
        assert_eq!(series("0.5 0.25", 2), ["0.50", "0.75"]);
        assert_eq!(column_letters(0), "A");
        assert_eq!(column_letters(27), "AB");
        assert_eq!(uuid_v4().len(), 36);
    }

    #[test]
    fn clipboard_formats() {
        let t = rows(&[&["a", "b|c"], &["1", "x\ny"]]);
        assert_eq!(parse_clipboard(&to_markdown(&t)), t);
        assert_eq!(parse_clipboard(&to_tsv(&t)), t);
        assert_eq!(parse_clipboard("a,b\n1,2"), rows(&[&["a", "b"], &["1", "2"]]));
    }

    #[test]
    fn statistics() {
        let s = stats(["1", "2", "3", "4", "", "x"].into_iter());
        assert_eq!((s.count, s.numeric, s.empty), (6, 4, 1));
        assert_eq!((s.sum, s.mean, s.median, s.min, s.max), (10.0, 2.5, 2.5, 1.0, 4.0));
        let u = unique_values(["b", "a", "b"].into_iter());
        assert_eq!(u[0], ("b".to_string(), 2));
    }
}
