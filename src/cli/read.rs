//! Commands that only read: info, headers, rows, get, search, stats, unique.

use super::{
    Loaded, Opts, column_keys, column_name, json_str, load, resolve_col, resolve_cols, row_number, selected_rows,
};
use crate::csv;
use crate::ops;

/// Rows printed to a terminal when no range, limit or output file is given.
const DEFAULT_PAGE: usize = 50;

pub fn info(o: &Opts) -> Result<i32, String> {
    let l = load(o)?;
    let (rows, cols) = (l.rows.len(), ops::width(&l.rows));
    let h = l.header_rows(o);
    if o.json {
        println!(
            "{{\"rows\":{rows},\"data_rows\":{},\"header_rows\":{h},\"columns\":{cols},\"bytes\":{},\"delimiter\":{},\"standard\":{},\"encoding\":{},\"line_ending\":{}}}",
            rows - h,
            l.bytes,
            json_str(&l.dialect.delimiter),
            json_str(l.dialect.standard.name()),
            json_str(&l.encoding),
            json_str(l.dialect.line_ending.name())
        );
    } else {
        println!("Rows:        {rows} ({h} header, {} data)", rows - h);
        println!("Columns:     {cols}");
        println!("Size:        {} bytes", l.bytes);
        println!("Delimiter:   {}", csv::delimiter_name(&l.dialect.delimiter));
        println!("Standard:    {}", l.dialect.standard.name());
        println!("Encoding:    {}", l.encoding);
        println!("Line ending: {}", l.dialect.line_ending.name());
    }
    Ok(0)
}

pub fn headers(o: &Opts) -> Result<i32, String> {
    let l = load(o)?;
    let h = l.header_rows(o);
    let width = ops::width(&l.rows);
    let mut items = Vec::new();
    for c in 0..width {
        let values = || l.rows.iter().skip(h).map(|r| r.get(c).map_or("", String::as_str));
        let s = ops::stats(values());
        let filled = s.count - s.empty;
        let kind = if filled == 0 {
            "empty"
        } else if s.numeric == filled {
            "number"
        } else if s.numeric == 0 {
            "text"
        } else {
            "mixed"
        };
        let sample = values().find(|v| !v.is_empty()).unwrap_or("").to_string();
        items.push((c, column_name(&l.rows, h, c), kind, filled, sample));
    }
    if o.json {
        let v: Vec<String> = items
            .iter()
            .map(|(c, name, kind, filled, sample)| {
                format!(
                    "{{\"number\":{},\"letter\":{},\"name\":{},\"type\":{},\"filled\":{filled},\"sample\":{}}}",
                    c + 1,
                    json_str(&ops::column_letters(*c)),
                    json_str(name),
                    json_str(kind),
                    json_str(sample)
                )
            })
            .collect();
        println!("[{}]", v.join(","));
    } else {
        let nw = items
            .iter()
            .map(|i| i.1.chars().count())
            .max()
            .unwrap_or(4)
            .clamp(4, 32);
        println!(
            "{:>4}  {:<3}  {:<nw$}  {:<6}  {:>9}  sample",
            "#", "col", "name", "type", "filled"
        );
        for (c, name, kind, filled, sample) in &items {
            println!(
                "{:>4}  {:<3}  {:<nw$}  {:<6}  {:>9}  {}",
                c + 1,
                ops::column_letters(*c),
                clip(name, 32),
                kind,
                filled,
                clip(sample, 40)
            );
        }
    }
    Ok(if width == 0 { 1 } else { 0 })
}

/// `s` on one line, cut to `max` characters.
fn clip(s: &str, max: usize) -> String {
    let one_line = s.replace("\r\n", "⏎").replace(['\n', '\r'], "⏎");
    if one_line.chars().count() <= max {
        one_line
    } else {
        let mut t: String = one_line.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

pub fn rows(o: &Opts) -> Result<i32, String> {
    let l = load(o)?;
    let h = l.header_rows(o);
    let cols: Vec<usize> = match &o.columns {
        Some(list) => resolve_cols(&l.rows, h, list)?,
        None => (0..ops::width(&l.rows)).collect(),
    };
    let range = o.rows.as_deref().or(o.args.get(1).map(String::as_str));
    let matched = selected_rows(o, &l, range)?;
    if o.count {
        if o.json {
            println!("{{\"count\":{}}}", matched.len());
        } else {
            println!("{}", matched.len());
        }
        return Ok(if matched.is_empty() { 1 } else { 0 });
    }
    let format = o
        .format
        .as_deref()
        .unwrap_or(if o.out.is_some() { "csv" } else { "table" });
    let limit = o
        .limit
        .or((range.is_none() && o.out.is_none() && !o.stdout).then_some(DEFAULT_PAGE));
    let page: Vec<usize> = matched
        .iter()
        .copied()
        .skip(o.offset)
        .take(limit.unwrap_or(usize::MAX))
        .collect();
    let project = |r: usize| -> Vec<String> { cols.iter().map(|&c| ops::cell(&l.rows, r, c).to_string()).collect() };

    let text = match format {
        "csv" | "tsv" => {
            let mut out: Vec<Vec<String>> = (0..h).map(project).collect();
            out.extend(page.iter().map(|&r| project(r)));
            let mut d = l.dialect.clone();
            if format == "tsv" {
                d.delimiter = "\t".into();
                d.standard = csv::Standard::Rfc4180;
            }
            super::serialize(o, &l, &out, Some(&d))?
        }
        "json" | "jsonl" => {
            let keys = column_keys(&l.rows, h, &cols);
            let objs: Vec<String> = page
                .iter()
                .map(|&r| {
                    let fields: Vec<String> = keys
                        .iter()
                        .zip(project(r))
                        .map(|(k, v)| format!("{}:{}", json_str(k), json_str(&v)))
                        .collect();
                    format!("{{\"_row\":{},{}}}", r + 1, fields.join(","))
                })
                .collect();
            let s = if format == "json" {
                format!("[{}]\n", objs.join(",\n"))
            } else if objs.is_empty() {
                String::new()
            } else {
                format!("{}\n", objs.join("\n"))
            };
            s.into_bytes()
        }
        "markdown" | "md" => {
            let mut out: Vec<Vec<String>> = vec![cols.iter().map(|&c| column_name(&l.rows, h, c)).collect()];
            out.extend(page.iter().map(|&r| project(r)));
            format!("{}\n", ops::to_markdown(&out)).into_bytes()
        }
        "table" => table(&l, h, &cols, &page, o.max_width.unwrap_or(40)).into_bytes(),
        f => {
            return Err(format!(
                "Unknown format {f}; use table, csv, tsv, json, jsonl or markdown"
            ));
        }
    };
    super::write_out(o.out.as_deref(), &text)?;
    if let Some(p) = &o.out {
        eprintln!("Wrote {} row(s) to {}", page.len(), p.display());
    }
    let shown_to = o.offset + page.len();
    if shown_to < matched.len() {
        eprintln!(
            "Showed {} of {} matching row(s). Next page: --offset {shown_to}{}",
            page.len(),
            matched.len(),
            if o.limit.is_none() { " (or --limit N)" } else { "" }
        );
    }
    Ok(if matched.is_empty() { 1 } else { 0 })
}

/// An aligned text table with a row-number column.
fn table(l: &Loaded, h: usize, cols: &[usize], page: &[usize], max: usize) -> String {
    let max = max.max(4);
    let header: Vec<String> = cols.iter().map(|&c| clip(&column_name(&l.rows, h, c), max)).collect();
    let body: Vec<Vec<String>> = page
        .iter()
        .map(|&r| cols.iter().map(|&c| clip(ops::cell(&l.rows, r, c), max)).collect())
        .collect();
    let numw = page.last().map_or(1, |r| (r + 1).to_string().len()).max(1);
    let widths: Vec<usize> = (0..cols.len())
        .map(|i| {
            body.iter()
                .map(|row| row[i].chars().count())
                .chain([header[i].chars().count()])
                .max()
                .unwrap_or(0)
        })
        .collect();
    let numeric: Vec<bool> = (0..cols.len())
        .map(|i| {
            body.iter().any(|row| !row[i].is_empty())
                && body
                    .iter()
                    .all(|row| row[i].is_empty() || ops::number(&row[i]).is_some())
        })
        .collect();
    let pad = |s: &str, w: usize, right: bool| {
        let n = w.saturating_sub(s.chars().count());
        if right {
            format!("{}{s}", " ".repeat(n))
        } else {
            format!("{s}{}", " ".repeat(n))
        }
    };
    let mut out = String::new();
    let line = |num: &str, cells: &[String], is_header: bool| {
        let mut s = pad(num, numw, true);
        for (i, cell) in cells.iter().enumerate() {
            s.push_str(" | ");
            s.push_str(&pad(cell, widths[i], numeric[i] && !is_header));
        }
        s.trim_end().to_string() + "\n"
    };
    out.push_str(&line("#", &header, true));
    let mut rule = "-".repeat(numw);
    for w in &widths {
        rule.push_str("-+-");
        rule.push_str(&"-".repeat(*w));
    }
    out.push_str(&rule);
    out.push('\n');
    for (r, row) in page.iter().zip(&body) {
        out.push_str(&line(&(r + 1).to_string(), row, false));
    }
    out
}

pub fn get(o: &Opts) -> Result<i32, String> {
    let l = load(o)?;
    let h = l.header_rows(o);
    let r = row_number(o.row.as_deref().ok_or("--row is required")?, l.rows.len())?;
    let c = resolve_col(&l.rows, h, o.column.as_deref().ok_or("--column is required")?)?;
    let inside = r < l.rows.len() && c < ops::width(&l.rows);
    let v = ops::cell(&l.rows, r, c);
    if o.json {
        println!(
            "{{\"row\":{},\"column\":{},\"name\":{},\"value\":{},\"exists\":{inside}}}",
            r + 1,
            c + 1,
            json_str(&column_name(&l.rows, h, c)),
            json_str(v)
        );
    } else {
        println!("{v}");
    }
    Ok(if inside { 0 } else { 1 })
}

pub fn search(o: &Opts) -> Result<i32, String> {
    let l = load(o)?;
    let h = l.header_rows(o);
    let re = super::edit::pattern(o)?;
    let cols: Option<Vec<usize>> = match o.columns.as_deref().or(o.column.as_deref()) {
        Some(list) => Some(resolve_cols(&l.rows, h, list)?),
        None => None,
    };
    let rows: Vec<usize> = if o.wheres.is_empty() && o.rows.is_none() {
        (0..l.rows.len()).collect()
    } else {
        selected_rows(o, &l, o.rows.as_deref())?
    };
    let limit = o.limit.unwrap_or(usize::MAX);
    let mut hits = Vec::new();
    let mut total = 0usize;
    for r in rows {
        let row = &l.rows[r];
        let mut check = |c: usize| {
            let v = row.get(c).map_or("", String::as_str);
            if re.is_match(v) {
                total += 1;
                if hits.len() < limit {
                    hits.push((r, c, v));
                }
            }
        };
        match &cols {
            Some(cs) => cs.iter().for_each(|&c| check(c)),
            None => (0..row.len()).for_each(&mut check),
        }
    }
    if o.json {
        let v: Vec<String> = hits
            .iter()
            .map(|(r, c, v)| {
                format!(
                    "{{\"row\":{},\"column\":{},\"name\":{},\"value\":{}}}",
                    r + 1,
                    c + 1,
                    json_str(&column_name(&l.rows, h, *c)),
                    json_str(v)
                )
            })
            .collect();
        println!("[{}]", v.join(",\n"));
    } else {
        for (r, c, v) in &hits {
            println!(
                "row {}, col {} ({}): {}",
                r + 1,
                c + 1,
                column_name(&l.rows, h, *c),
                clip(v, 200)
            );
        }
    }
    if total > hits.len() {
        eprintln!("Showed {} of {total} match(es)", hits.len());
    }
    Ok(if total == 0 { 1 } else { 0 })
}

pub fn stats(o: &Opts) -> Result<i32, String> {
    let l = load(o)?;
    let h = l.header_rows(o);
    let cols: Vec<usize> = match &o.columns {
        Some(list) => resolve_cols(&l.rows, h, list)?,
        None => (0..ops::width(&l.rows)).collect(),
    };
    let rows = selected_rows(o, &l, o.rows.as_deref())?;
    let mut out = Vec::new();
    for c in cols {
        let s = ops::stats(rows.iter().map(|&r| ops::cell(&l.rows, r, c)));
        out.push((column_name(&l.rows, h, c), s));
    }
    if o.json {
        let items: Vec<String> = out
            .iter()
            .map(|(n, s)| {
                format!(
                    "{{\"column\":{},\"count\":{},\"numeric\":{},\"empty\":{},\"sum\":{},\"mean\":{},\"median\":{},\"std_dev\":{},\"min\":{},\"max\":{}}}",
                    json_str(n),
                    s.count,
                    s.numeric,
                    s.empty,
                    json_num(s.sum),
                    json_num(s.mean),
                    json_num(s.median),
                    json_num(s.std_dev),
                    json_num(s.min),
                    json_num(s.max)
                )
            })
            .collect();
        println!("[{}]", items.join(","));
    } else {
        println!(
            "{:<24} {:>8} {:>8} {:>14} {:>14} {:>14} {:>14} {:>14}",
            "column", "count", "numeric", "sum", "mean", "median", "min", "max"
        );
        for (n, s) in &out {
            println!(
                "{:<24} {:>8} {:>8} {:>14} {:>14} {:>14} {:>14} {:>14}",
                clip(n, 24),
                s.count,
                s.numeric,
                ops::fmt_num(s.sum),
                ops::fmt_num(s.mean),
                ops::fmt_num(s.median),
                ops::fmt_num(s.min),
                ops::fmt_num(s.max)
            );
        }
    }
    Ok(0)
}

/// JSON has no NaN or infinity; columns without numbers give null.
fn json_num(v: f64) -> String {
    if v.is_finite() { v.to_string() } else { "null".into() }
}

pub fn unique(o: &Opts) -> Result<i32, String> {
    let l = load(o)?;
    let h = l.header_rows(o);
    let c = resolve_col(&l.rows, h, o.column.as_deref().ok_or("--column is required")?)?;
    let rows = selected_rows(o, &l, o.rows.as_deref())?;
    let vals = ops::unique_values(rows.iter().map(|&r| ops::cell(&l.rows, r, c)));
    if o.json {
        let items: Vec<String> = vals
            .iter()
            .map(|(v, n)| format!("{{\"value\":{},\"count\":{n}}}", json_str(v)))
            .collect();
        println!("[{}]", items.join(","));
    } else {
        for (v, n) in &vals {
            println!("{n:>8}  {v}");
        }
    }
    Ok(if vals.is_empty() { 1 } else { 0 })
}
