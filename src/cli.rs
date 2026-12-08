//! Headless commands: `superfastcsv <command> ...` or `superfastcsv-cli`.
//! Exit codes: 0 ok, 1 nothing found / nothing to do, 2 error.

use std::path::PathBuf;

use crate::csv::{self, Dialect, LineEnding, NewlinePolicy, Standard};
use crate::ops;

pub struct Command {
    pub name: &'static str,
    pub summary: &'static str,
    pub usage: &'static str,
    run: fn(&Opts) -> Result<i32, String>,
}

pub const COMMANDS: &[Command] = &[
    Command {
        name: "info",
        summary: "Show a file's dialect, encoding and size",
        usage: "info FILE [--json]",
        run: info,
    },
    Command {
        name: "convert",
        summary: "Rewrite a file with another delimiter, quoting standard, encoding or line ending",
        usage: "convert FILE --out OUT [--out-delimiter D] [--out-standard S] [--out-encoding E] [--line-ending lf|crlf]",
        run: convert,
    },
    Command {
        name: "sort",
        summary: "Sort rows by a column (numbers numerically, text naturally)",
        usage: "sort FILE --column N [--desc] [--out OUT]",
        run: sort,
    },
    Command {
        name: "dedupe",
        summary: "Remove duplicate rows (optionally comparing only some columns)",
        usage: "dedupe FILE [--columns 1,3] [--out OUT]",
        run: dedupe,
    },
    Command {
        name: "stats",
        summary: "Statistics for each column",
        usage: "stats FILE [--json]",
        run: stats,
    },
    Command {
        name: "unique",
        summary: "Distinct values of a column with counts",
        usage: "unique FILE --column N [--json]",
        run: unique,
    },
];

const COMMON: &str =
    "Input options: --delimiter D (e.g. , ; tab |), --standard S (rfc4180, delimiter-only, backslash, ascii),
               --encoding E, --header-rows N (default 1). Without --out, output goes to stdout.";

pub fn is_command(arg: &str) -> bool {
    COMMANDS.iter().any(|c| c.name == arg) || matches!(arg, "help" | "--help" | "-h")
}

pub fn help() -> String {
    let mut s = format!(
        "superfastcsv {}\n\nUsage: superfastcsv-cli <command> [options]\n\nCommands:\n",
        env!("CARGO_PKG_VERSION")
    );
    for c in COMMANDS {
        s.push_str(&format!("  {:<9} {}\n", c.name, c.summary));
    }
    s.push_str(&format!(
        "\n{COMMON}\n\nRun `superfastcsv-cli <command> --help` for a command's options.\n"
    ));
    s
}

#[derive(Default)]
struct Opts {
    file: Option<PathBuf>,
    out: Option<PathBuf>,
    delimiter: Option<String>,
    standard: Option<Standard>,
    encoding: Option<String>,
    header_rows: usize,
    out_delimiter: Option<String>,
    out_standard: Option<Standard>,
    out_encoding: Option<String>,
    line_ending: Option<LineEnding>,
    column: Option<usize>,
    columns: Option<Vec<usize>>,
    desc: bool,
    json: bool,
}

fn parse_opts(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        header_rows: 1,
        ..Opts::default()
    };
    let mut it = args.iter();
    let col = |s: &str| -> Result<usize, String> {
        s.parse::<usize>()
            .ok()
            .filter(|&n| n > 0)
            .map(|n| n - 1)
            .ok_or_else(|| format!("Not a column number (1-based): {s}"))
    };
    while let Some(a) = it.next() {
        let mut val = || it.next().cloned().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--out" | "-o" => o.out = Some(val()?.into()),
            "--delimiter" | "-d" => o.delimiter = Some(csv::parse_delimiter(&val()?).ok_or("Empty delimiter")?),
            "--standard" => o.standard = Some(standard(&val()?)?),
            "--encoding" => o.encoding = Some(val()?),
            "--header-rows" => o.header_rows = val()?.parse().map_err(|_| "--header-rows needs a number")?,
            "--out-delimiter" => o.out_delimiter = Some(csv::parse_delimiter(&val()?).ok_or("Empty delimiter")?),
            "--out-standard" => o.out_standard = Some(standard(&val()?)?),
            "--out-encoding" => o.out_encoding = Some(val()?),
            "--line-ending" => {
                o.line_ending = Some(match val()?.to_ascii_lowercase().as_str() {
                    "lf" => LineEnding::Lf,
                    "crlf" => LineEnding::CrLf,
                    v => return Err(format!("Line ending must be lf or crlf, not {v}")),
                })
            }
            "--column" | "-c" => o.column = Some(col(&val()?)?),
            "--columns" => o.columns = Some(val()?.split(',').map(|s| col(s.trim())).collect::<Result<_, _>>()?),
            "--desc" => o.desc = true,
            "--json" => o.json = true,
            s if s.starts_with('-') => return Err(format!("Unknown option: {s}")),
            s => {
                if o.file.is_some() {
                    return Err(format!("Unexpected argument: {s}"));
                }
                o.file = Some(s.into());
            }
        }
    }
    Ok(o)
}

fn standard(s: &str) -> Result<Standard, String> {
    Standard::from_name(s).ok_or_else(|| format!("Unknown standard: {s}"))
}

struct Loaded {
    rows: ops::Rows,
    dialect: Dialect,
    encoding: String,
    bytes: u64,
}

fn load(o: &Opts) -> Result<Loaded, String> {
    let path = o.file.as_deref().ok_or("No input file given")?;
    let bytes = std::fs::read(path).map_err(|e| format!("Couldn't read {}: {e}", path.display()))?;
    let decoded = csv::decode(&bytes, o.encoding.as_deref());
    let mut d = Dialect::for_path(path);
    match &o.delimiter {
        Some(delim) => d.delimiter = delim.clone(),
        None if d.delimiter == "," => {
            d.delimiter = csv::detect_delimiter(&decoded.text.chars().take(65536).collect::<String>())
        }
        None => {}
    }
    if let Some(s) = o.standard {
        d.standard = s;
    }
    d.line_ending = LineEnding::detect(&decoded.text).unwrap_or(d.line_ending);
    Ok(Loaded {
        rows: csv::parse(&decoded.text, &d),
        dialect: d,
        encoding: decoded.encoding,
        bytes: bytes.len() as u64,
    })
}

fn emit(o: &Opts, l: &Loaded, rows: &[Vec<String>]) -> Result<(), String> {
    let mut d = l.dialect.clone();
    if let Some(x) = &o.out_delimiter {
        d.delimiter = x.clone();
    }
    if let Some(s) = o.out_standard {
        d.standard = s;
    }
    if let Some(le) = o.line_ending {
        d.line_ending = le;
    }
    let text = csv::write(rows, &d, NewlinePolicy::Refuse).map_err(|e| e.to_string())?;
    let enc = o.out_encoding.as_deref().unwrap_or(&l.encoding);
    let bytes = csv::encode(&text, enc)?;
    match &o.out {
        Some(p) => crate::fsio::write_atomic(p, &bytes),
        None => {
            use std::io::Write;
            std::io::stdout().write_all(&bytes).map_err(|e| e.to_string())
        }
    }
}

fn json_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

fn info(o: &Opts) -> Result<i32, String> {
    let l = load(o)?;
    let (rows, cols) = (l.rows.len(), ops::width(&l.rows));
    if o.json {
        println!(
            "{{\"rows\":{rows},\"columns\":{cols},\"bytes\":{},\"delimiter\":{},\"standard\":{},\"encoding\":{},\"line_ending\":{}}}",
            l.bytes,
            json_str(&l.dialect.delimiter),
            json_str(l.dialect.standard.name()),
            json_str(&l.encoding),
            json_str(l.dialect.line_ending.name())
        );
    } else {
        println!("Rows:        {rows}");
        println!("Columns:     {cols}");
        println!("Size:        {} bytes", l.bytes);
        println!("Delimiter:   {}", csv::delimiter_name(&l.dialect.delimiter));
        println!("Standard:    {}", l.dialect.standard.name());
        println!("Encoding:    {}", l.encoding);
        println!("Line ending: {}", l.dialect.line_ending.name());
    }
    Ok(0)
}

fn convert(o: &Opts) -> Result<i32, String> {
    let l = load(o)?;
    emit(o, &l, &l.rows)?;
    Ok(0)
}

fn sort(o: &Opts) -> Result<i32, String> {
    let mut l = load(o)?;
    let col = o.column.ok_or("--column is required")?;
    let mut rows = std::mem::take(&mut l.rows);
    ops::sort_by_column(&mut rows, col, o.desc, o.header_rows, false);
    emit(o, &l, &rows)?;
    Ok(0)
}

fn dedupe(o: &Opts) -> Result<i32, String> {
    let mut l = load(o)?;
    let mut rows = std::mem::take(&mut l.rows);
    let n = ops::remove_duplicate_rows(&mut rows, o.header_rows, o.columns.as_deref());
    emit(o, &l, &rows)?;
    eprintln!("Removed {n} duplicate row(s)");
    Ok(if n == 0 { 1 } else { 0 })
}

fn header_name(rows: &[Vec<String>], header_rows: usize, c: usize) -> String {
    if header_rows > 0 {
        ops::cell(rows, header_rows - 1, c).to_string()
    } else {
        ops::column_letters(c)
    }
}

fn stats(o: &Opts) -> Result<i32, String> {
    let l = load(o)?;
    let h = o.header_rows;
    let mut out = Vec::new();
    for c in 0..ops::width(&l.rows) {
        let s = ops::stats(l.rows.iter().skip(h).map(|r| r.get(c).map_or("", String::as_str)));
        out.push((header_name(&l.rows, h, c), s));
    }
    if o.json {
        let items: Vec<String> = out
            .iter()
            .map(|(n, s)| {
                format!(
                    "{{\"column\":{},\"count\":{},\"numeric\":{},\"empty\":{},\"sum\":{},\"mean\":{},\"median\":{},\"std_dev\":{},\"min\":{},\"max\":{}}}",
                    json_str(n), s.count, s.numeric, s.empty, s.sum, s.mean, s.median, s.std_dev, s.min, s.max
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
                n.chars().take(24).collect::<String>(),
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

fn unique(o: &Opts) -> Result<i32, String> {
    let l = load(o)?;
    let c = o.column.ok_or("--column is required")?;
    let vals = ops::unique_values(
        l.rows
            .iter()
            .skip(o.header_rows)
            .map(|r| r.get(c).map_or("", String::as_str)),
    );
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

/// Runs `args` (command first). Returns the exit code.
pub fn run(args: &[String]) -> i32 {
    let Some(name) = args.first() else {
        print!("{}", help());
        return 2;
    };
    if matches!(name.as_str(), "help" | "--help" | "-h") {
        print!("{}", help());
        return 0;
    }
    let Some(cmd) = COMMANDS.iter().find(|c| c.name == name) else {
        eprintln!("Unknown command: {name}\n\n{}", help());
        return 2;
    };
    if args[1..].iter().any(|a| a == "--help" || a == "-h") {
        println!("{}\n\nUsage: superfastcsv-cli {}\n\n{COMMON}", cmd.summary, cmd.usage);
        return 0;
    }
    match parse_opts(&args[1..]).and_then(|o| (cmd.run)(&o)) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("superfastcsv: {e}");
            2
        }
    }
}
