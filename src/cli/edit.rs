//! Commands that change a file: create, set, insert-rows, delete-rows,
//! insert-column, delete-columns, rename-column, move-column, replace, and
//! the sort, dedupe and convert transforms.

use regex::{NoExpand, Regex, RegexBuilder};

use super::{Loaded, Opts, column_name, finish, json_str, load, resolve_col, resolve_cols, row_number, selected_rows};
use crate::csv::{self, Dialect};
use crate::ops;

/// One CSV line (comma-separated, RFC 4180 quoting) as cells.
fn csv_line(s: &str) -> Vec<String> {
    let d = Dialect {
        delimiter: ",".into(),
        ..Dialect::default()
    };
    csv::parse(s, &d).into_iter().next().unwrap_or_default()
}

pub fn create(o: &Opts) -> Result<i32, String> {
    let path = o.file()?.to_path_buf();
    if path.exists() && !o.force {
        return Err(format!("{} already exists (--force to overwrite)", path.display()));
    }
    let header = csv_line(
        &o.unescape(
            o.header
                .as_deref()
                .ok_or("--header is required, e.g. --header \"id,name\"")?,
        ),
    );
    let mut dialect = Dialect::for_path(&path);
    if let Some(d) = &o.delimiter {
        dialect.delimiter = d.clone();
    }
    let l = Loaded {
        rows: Vec::new(),
        dialect,
        encoding: "UTF-8".into(),
        bytes: 0,
        lossy: false,
    };
    let rows = vec![header];
    let n = rows[0].len();
    // `create` always writes FILE (or --out / --stdout).
    finish(o, &l, &rows, &format!("Created with {n} column(s)"), n.max(1), true)
}

/// The rows an edit applies to: `--row`, `--rows`, `--where` or `--all`.
fn target_rows(o: &Opts, l: &Loaded) -> Result<Vec<usize>, String> {
    if let Some(r) = &o.row {
        if o.rows.is_some() || !o.wheres.is_empty() {
            return Err("Give --row, or --rows/--where, not both".into());
        }
        return Ok(vec![row_number(r, l.rows.len())?]);
    }
    if o.rows.is_none() && o.wheres.is_empty() && !o.all {
        return Err("Say which rows: --row R, --rows RANGE, --where EXPR or --all".into());
    }
    selected_rows(o, l, o.rows.as_deref())
}

pub fn set(o: &Opts) -> Result<i32, String> {
    let mut l = load(o)?;
    let h = l.header_rows(o);
    let c = resolve_col(&l.rows, h, o.column.as_deref().ok_or("--column is required")?)?;
    let value = o.unescape(
        o.value
            .as_deref()
            .ok_or("--value is required (may be empty: --value \"\")")?,
    );
    let targets = target_rows(o, &l)?;
    let mut rows = std::mem::take(&mut l.rows);
    let mut changed = 0;
    for r in &targets {
        if ops::cell(&rows, *r, c) != value {
            ops::set_cell(&mut rows, *r, c, value.clone());
            changed += 1;
        }
    }
    let name = column_name(&rows, h, c);
    let summary = format!(
        "Set {changed} cell(s) in column {name:?} ({} row(s) matched, {} already had the value)",
        targets.len(),
        targets.len() - changed
    );
    finish(o, &l, &rows, &summary, changed, true)
}

/// A JSON value as cell text: strings as they are, null as empty.
fn json_cell(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

pub fn insert_rows(o: &Opts) -> Result<i32, String> {
    let mut l = load(o)?;
    let h = l.header_rows(o);
    let mut new_rows: Vec<Vec<String>> = o.values.iter().map(|v| csv_line(&o.unescape(v))).collect();
    for obj in &o.objects {
        let v: serde_json::Value = serde_json::from_str(obj).map_err(|e| format!("--object isn't valid JSON: {e}"))?;
        match v {
            serde_json::Value::Array(a) => new_rows.push(a.iter().map(json_cell).collect()),
            serde_json::Value::Object(m) => {
                let mut row = Vec::new();
                for (k, v) in &m {
                    let c = resolve_col(&l.rows, h, k)?;
                    if row.len() <= c {
                        row.resize(c + 1, String::new());
                    }
                    row[c] = json_cell(v);
                }
                new_rows.push(row);
            }
            _ => return Err("--object must be a JSON object or array".into()),
        }
    }
    if o.stdin {
        let mut text = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut text)
            .map_err(|e| format!("Couldn't read stdin: {e}"))?;
        if !text.trim().is_empty() {
            let d = Dialect {
                delimiter: csv::detect_delimiter(&text.chars().take(65536).collect::<String>()),
                ..Dialect::default()
            };
            let mut parsed: Vec<Vec<String>> = csv::parse(&text, &d)
                .into_iter()
                .filter(|r| r.iter().any(|c| !c.is_empty()))
                .collect();
            // A first line made of the file's column names is a header: skip
            // it, and place each value under the column it names.
            let map = parsed.first().and_then(|first| header_map(&l.rows, h, first));
            if let Some(map) = map {
                parsed.remove(0);
                for row in parsed {
                    let mut out = Vec::new();
                    for (v, &c) in row.into_iter().zip(&map) {
                        if out.len() <= c {
                            out.resize(c + 1, String::new());
                        }
                        out[c] = v;
                    }
                    new_rows.push(out);
                }
            } else {
                new_rows.extend(parsed);
            }
        }
    }
    if new_rows.is_empty() {
        return Err("Nothing to insert: give --values, --object or --stdin".into());
    }
    let len = l.rows.len();
    let at = match &o.at {
        Some(r) => row_number(r, len)?.min(len),
        None => len,
    };
    let n = new_rows.len();
    let mut rows = std::mem::take(&mut l.rows);
    rows.splice(at..at, new_rows);
    let summary = if n == 1 {
        format!("Inserted 1 row as row {}", at + 1)
    } else {
        format!("Inserted {n} rows as rows {}-{}", at + 1, at + n)
    };
    finish(o, &l, &rows, &summary, n, true)
}

/// When every cell of `line` is one of the file's column names (ignoring
/// case), the column each one names.
pub(super) fn header_map(rows: &[Vec<String>], header_rows: usize, line: &[String]) -> Option<Vec<usize>> {
    let header = rows.get(header_rows.checked_sub(1)?)?;
    line.iter()
        .map(|cell| {
            let cell = cell.trim().to_lowercase();
            if cell.is_empty() {
                return None;
            }
            header.iter().position(|h| h.trim().to_lowercase() == cell)
        })
        .collect()
}

pub fn delete_rows(o: &Opts) -> Result<i32, String> {
    let mut l = load(o)?;
    if o.rows.is_none() && o.wheres.is_empty() {
        return Err("Say which rows: --rows RANGE or --where EXPR".into());
    }
    let targets: Vec<usize> = if o.wheres.is_empty() {
        super::parse_range(o.rows.as_deref().unwrap_or_default(), l.rows.len())?
    } else {
        selected_rows(o, &l, o.rows.as_deref())?
    };
    let mut rows = std::mem::take(&mut l.rows);
    for &r in targets.iter().rev() {
        rows.remove(r);
    }
    let summary = format!("Deleted {} row(s)", targets.len());
    finish(o, &l, &rows, &summary, targets.len(), true)
}

pub fn insert_column(o: &Opts) -> Result<i32, String> {
    let mut l = load(o)?;
    let h = l.header_rows(o);
    let width = ops::width(&l.rows);
    let at = match &o.at {
        Some(c) => resolve_col(&l.rows, h, c)?.min(width),
        None => width,
    };
    let mut rows = std::mem::take(&mut l.rows);
    ops::insert_columns(&mut rows, at, 1);
    if let Some(name) = &o.name {
        if h == 0 {
            return Err("--name needs a header row (--header-rows is 0)".into());
        }
        ops::set_cell(&mut rows, h - 1, at, o.unescape(name));
    }
    if let Some(v) = &o.value {
        let v = o.unescape(v);
        for r in h..rows.len() {
            ops::set_cell(&mut rows, r, at, v.clone());
        }
    }
    // Pad so the new column exists even when it's empty and at the end.
    if at >= width {
        for row in &mut rows {
            if row.len() <= at {
                row.resize(at + 1, String::new());
            }
        }
    }
    let summary = format!("Inserted column {} ({:?})", at + 1, column_name(&rows, h, at));
    finish(o, &l, &rows, &summary, 1, true)
}

pub fn delete_columns(o: &Opts) -> Result<i32, String> {
    let mut l = load(o)?;
    let h = l.header_rows(o);
    let list = o
        .columns
        .as_deref()
        .or(o.column.as_deref())
        .ok_or("--columns is required")?;
    let mut cols = resolve_cols(&l.rows, h, list)?;
    cols.sort_unstable();
    cols.dedup();
    let names: Vec<String> = cols.iter().map(|&c| column_name(&l.rows, h, c)).collect();
    let mut rows = std::mem::take(&mut l.rows);
    for &c in cols.iter().rev() {
        ops::remove_columns(&mut rows, c, 1);
    }
    let summary = format!("Deleted {} column(s): {}", cols.len(), names.join(", "));
    finish(o, &l, &rows, &summary, cols.len(), true)
}

pub fn rename_column(o: &Opts) -> Result<i32, String> {
    let mut l = load(o)?;
    let h = l.header_rows(o);
    if h == 0 {
        return Err("The file has no header row (--header-rows is 0)".into());
    }
    let c = resolve_col(&l.rows, h, o.column.as_deref().ok_or("--column is required")?)?;
    let name = o.unescape(o.name.as_deref().ok_or("--name is required")?);
    let old = column_name(&l.rows, h, c);
    let mut rows = std::mem::take(&mut l.rows);
    let changed = usize::from(ops::cell(&rows, h - 1, c) != name);
    ops::set_cell(&mut rows, h - 1, c, name.clone());
    finish(
        o,
        &l,
        &rows,
        &format!("Renamed column {} from {old:?} to {name:?}", c + 1),
        changed,
        true,
    )
}

pub fn move_column(o: &Opts) -> Result<i32, String> {
    let mut l = load(o)?;
    let h = l.header_rows(o);
    let width = ops::width(&l.rows);
    let from = resolve_col(&l.rows, h, o.column.as_deref().ok_or("--column is required")?)?;
    let to_s =
        o.to.as_deref()
            .ok_or("--to is required (a position, a column name, or end)")?;
    let to = if to_s.trim().eq_ignore_ascii_case("end") {
        width.saturating_sub(1)
    } else {
        resolve_col(&l.rows, h, to_s)?
    };
    let name = column_name(&l.rows, h, from);
    let gap = if to < from { to } else { to + 1 };
    let mut rows = std::mem::take(&mut l.rows);
    let moved = ops::move_columns(&mut rows, from, 1, gap);
    let summary = match moved {
        Some(at) => format!("Moved column {name:?} from {} to {}", from + 1, at + 1),
        None => format!("Column {name:?} is already at {}", from + 1),
    };
    finish(o, &l, &rows, &summary, usize::from(moved.is_some()), true)
}

/// The `--text` or `--regex` pattern, with `-i` and `--whole-cell`.
pub fn pattern(o: &Opts) -> Result<Regex, String> {
    let src = match (&o.text, &o.regex) {
        (Some(t), None) => regex::escape(&o.unescape(t)),
        (None, Some(r)) => r.clone(),
        _ => return Err("Give --text S or --regex RE".into()),
    };
    let src = if o.whole_cell { format!("^(?:{src})$") } else { src };
    RegexBuilder::new(&src)
        .case_insensitive(o.ignore_case)
        .build()
        .map_err(|e| format!("Bad regex: {e}"))
}

pub fn replace(o: &Opts) -> Result<i32, String> {
    let mut l = load(o)?;
    let h = l.header_rows(o);
    let re = pattern(o)?;
    let with = o.unescape(
        o.with
            .as_deref()
            .ok_or("--with is required (may be empty: --with \"\")")?,
    );
    let cols: Option<Vec<usize>> = match o.columns.as_deref().or(o.column.as_deref()) {
        Some(list) => Some(resolve_cols(&l.rows, h, list)?),
        None => None,
    };
    let targets = selected_rows(o, &l, o.rows.as_deref())?;
    let mut rows = std::mem::take(&mut l.rows);
    let mut changes: Vec<(usize, usize, String, String)> = Vec::new();
    for r in targets {
        let all: Vec<usize> = match &cols {
            Some(cs) => cs.clone(),
            None => (0..rows[r].len()).collect(),
        };
        for c in all {
            let old = ops::cell(&rows, r, c);
            if !re.is_match(old) {
                continue;
            }
            let new = if o.text.is_some() {
                re.replace_all(old, NoExpand(&with)).into_owned()
            } else {
                re.replace_all(old, with.as_str()).into_owned()
            };
            if new != old {
                changes.push((r, c, old.to_string(), new.clone()));
                ops::set_cell(&mut rows, r, c, new);
            }
        }
    }
    let show = if o.dry_run { 50 } else { 10 };
    if !o.json {
        for (r, c, old, new) in changes.iter().take(show) {
            let name = column_name(&rows, h, *c);
            println!(
                "row {}, col {} ({name}): {} -> {}",
                r + 1,
                c + 1,
                json_str(old),
                json_str(new)
            );
        }
        if changes.len() > show {
            println!("… and {} more", changes.len() - show);
        }
    }
    let summary = format!("Replaced in {} cell(s)", changes.len());
    finish(o, &l, &rows, &summary, changes.len(), true)
}

pub fn sort(o: &Opts) -> Result<i32, String> {
    let mut l = load(o)?;
    let h = l.header_rows(o);
    let col = resolve_col(&l.rows, h, o.column.as_deref().ok_or("--column is required")?)?;
    let mut rows = std::mem::take(&mut l.rows);
    ops::sort_by_column(&mut rows, col, o.desc, h, !o.ignore_case);
    let summary = format!(
        "Sorted {} row(s) by {:?}{}",
        rows.len() - h,
        column_name(&rows, h, col),
        if o.desc { ", descending" } else { "" }
    );
    finish(o, &l, &rows, &summary, rows.len(), false)
}

pub fn dedupe(o: &Opts) -> Result<i32, String> {
    let mut l = load(o)?;
    let h = l.header_rows(o);
    let cols = match o.columns.as_deref() {
        Some(list) => Some(resolve_cols(&l.rows, h, list)?),
        None => None,
    };
    let mut rows = std::mem::take(&mut l.rows);
    let n = ops::remove_duplicate_rows(&mut rows, h, cols.as_deref());
    let code = finish(
        o,
        &l,
        &rows,
        &format!("Removed {n} duplicate row(s)"),
        rows.len(),
        false,
    )?;
    Ok(if n == 0 { 1 } else { code })
}

pub fn convert(o: &Opts) -> Result<i32, String> {
    let mut l = load(o)?;
    let rows = std::mem::take(&mut l.rows);
    finish(
        o,
        &l,
        &rows,
        &format!("Converted {} row(s)", rows.len()),
        rows.len().max(1),
        false,
    )
}
