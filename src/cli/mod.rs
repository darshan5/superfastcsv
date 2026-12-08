//! Headless commands: `superfastcsv <command> ...` or `superfastcsv-cli`.
//!
//! Made for scripts and AI agents: columns can be named by their header,
//! rows are numbered as in the app (the header is row 1), edits are written
//! atomically and can be previewed with `--dry-run`, and `--json` gives
//! machine-readable output. Exit codes: 0 ok, 1 nothing found / nothing to
//! do, 2 error.

mod edit;
mod read;

use std::path::{Path, PathBuf};

use regex::{Regex, RegexBuilder};

use crate::csv::{self, Dialect, LineEnding, NewlinePolicy, Standard};
use crate::ops;

pub struct Command {
    pub name: &'static str,
    pub group: Group,
    pub summary: &'static str,
    pub usage: &'static str,
    pub details: &'static str,
    run: fn(&Opts) -> Result<i32, String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Read,
    Edit,
    Transform,
}

pub const COMMANDS: &[Command] = &[
    // ------------------------------------------------------------ read
    Command {
        name: "info",
        group: Group::Read,
        summary: "dialect, encoding, size, and row and column counts",
        usage: "info FILE [--json]",
        details: "",
        run: read::info,
    },
    Command {
        name: "headers",
        group: Group::Read,
        summary: "the columns: number, letter, name, type and a sample value",
        usage: "headers FILE [--json]",
        details: "Type is number, text, mixed or empty, from the data rows.",
        run: read::headers,
    },
    Command {
        name: "rows",
        group: Group::Read,
        summary: "print rows: a range, filtered, chosen columns; as a table, CSV, TSV, JSON or Markdown",
        usage: "rows FILE [RANGE] [--where EXPR]... [--columns LIST] [--limit N] [--offset N] [--count]
          [--format table|csv|tsv|json|jsonl|markdown] [--out OUT]",
        details: "RANGE is file row numbers, as in the app (the header is row 1): 5, 10-40, 100-, -20, 2,7,9-12.
Header rows are always printed as the header, never as data.

  --where EXPR           keep rows where EXPR holds; repeat to require several
  --columns LIST         only these columns, in this order (names or numbers)
  --limit N / --offset N page through the matching rows
  --count                print only the number of matching rows
  --format F             table (default), csv (the file's own delimiter and
                         quoting), tsv, json (objects keyed by header, with
                         \"_row\"), jsonl or markdown
  --max-width N          table: cut cells longer than N characters (default 40)

Printing to the terminal without a RANGE, --limit or --out shows 50 rows and
says on stderr how to get the next page.
Write a filtered copy: rows data.csv --where \"city=Lima\" --format csv --out lima.csv",
        run: read::rows,
    },
    Command {
        name: "get",
        group: Group::Read,
        summary: "print one cell's value exactly",
        usage: "get FILE --row R --column C [--json]",
        details: "Exit code 1 when the cell is outside the table.",
        run: read::get,
    },
    Command {
        name: "search",
        group: Group::Read,
        summary: "find cells containing text or matching a regex",
        usage: "search FILE (--text S | --regex RE) [--columns LIST] [--where EXPR]... [-i] [--whole-cell]
          [--limit N] [--json]",
        details: "Header rows are searched too. Output: row, column, column name and value.",
        run: read::search,
    },
    Command {
        name: "stats",
        group: Group::Read,
        summary: "statistics for each column (count, sum, mean, median, min, max)",
        usage: "stats FILE [--columns LIST] [--where EXPR]... [--json]",
        details: "",
        run: read::stats,
    },
    Command {
        name: "unique",
        group: Group::Read,
        summary: "distinct values of a column, with counts",
        usage: "unique FILE --column C [--where EXPR]... [--json]",
        details: "",
        run: read::unique,
    },
    // ------------------------------------------------------------ edit
    Command {
        name: "create",
        group: Group::Edit,
        summary: "make a new file with a header row",
        usage: "create FILE --header LIST [--delimiter D] [--force]",
        details: "LIST is one CSV line: --header \"id,name,city\". --force overwrites an existing file.",
        run: edit::create,
    },
    Command {
        name: "set",
        group: Group::Edit,
        summary: "set cells in a column: one row, a range, rows matching --where, or all",
        usage: "set FILE --column C --value V (--row R | --rows RANGE | --where EXPR... | --all)",
        details: "--row may be past the end; the table grows.
Example: set data.csv --column status --value done --where \"id=42\"",
        run: edit::set,
    },
    Command {
        name: "insert-rows",
        group: Group::Edit,
        summary: "add rows, at the end or before row R",
        usage: "insert-rows FILE (--values CSV-LINE | --object JSON)... [--stdin] [--at R]",
        details: "  --values LINE          one row as a CSV line (comma-separated, quotes as in
                         CSV): --values '7,\"Smith, J\",Lima'
  --object JSON          one row as a JSON object keyed by column (name or
                         number), or a JSON array: --object '{\"name\":\"Ann\",\"age\":31}'
  --stdin                rows as CSV text on stdin (delimiter detected); a first
                         line of column names maps values by name
  --at R                 insert before file row R (default: append)",
        run: edit::insert_rows,
    },
    Command {
        name: "delete-rows",
        group: Group::Edit,
        summary: "remove rows by number or by --where",
        usage: "delete-rows FILE (--rows RANGE | --where EXPR...)",
        details: "--where only ever matches data rows; a RANGE can include the header.",
        run: edit::delete_rows,
    },
    Command {
        name: "insert-column",
        group: Group::Edit,
        summary: "add a column, at the end or before column C",
        usage: "insert-column FILE [--name NAME] [--value V] [--at C]",
        details: "--value fills every data row.",
        run: edit::insert_column,
    },
    Command {
        name: "delete-columns",
        group: Group::Edit,
        summary: "remove columns",
        usage: "delete-columns FILE --columns LIST",
        details: "",
        run: edit::delete_columns,
    },
    Command {
        name: "rename-column",
        group: Group::Edit,
        summary: "change a column's header",
        usage: "rename-column FILE --column C --name NEW",
        details: "",
        run: edit::rename_column,
    },
    Command {
        name: "move-column",
        group: Group::Edit,
        summary: "move a column to another position",
        usage: "move-column FILE --column C --to (POSITION | NAME | end)",
        details: "--to 1 makes it the first column; --to NAME puts it where that column is now.",
        run: edit::move_column,
    },
    Command {
        name: "replace",
        group: Group::Edit,
        summary: "find and replace in data cells",
        usage: "replace FILE (--text S | --regex RE) --with S [--columns LIST] [--where EXPR]... [-i] [--whole-cell]",
        details: "With --regex, $1 and ${name} in --with are groups. Header rows are left alone
(use rename-column). --dry-run lists the changes.",
        run: edit::replace,
    },
    // ------------------------------------------------------- transform
    Command {
        name: "sort",
        group: Group::Transform,
        summary: "sort rows by a column (numbers numerically, text naturally)",
        usage: "sort FILE --column C [--desc] [--out OUT | --in-place]",
        details: "",
        run: edit::sort,
    },
    Command {
        name: "dedupe",
        group: Group::Transform,
        summary: "remove duplicate rows (optionally comparing only some columns)",
        usage: "dedupe FILE [--columns LIST] [--out OUT | --in-place]",
        details: "",
        run: edit::dedupe,
    },
    Command {
        name: "convert",
        group: Group::Transform,
        summary: "rewrite with another delimiter, quoting standard, encoding or line ending",
        usage: "convert FILE [--out OUT | --in-place] [--out-delimiter D] [--out-standard S] [--out-encoding E]
          [--line-ending lf|crlf]",
        details: "An --out name ending in .csv, .tsv or .psv sets the delimiter (comma, tab, pipe) unless
--out-delimiter is given; for .dsv pass --out-delimiter (any text, e.g. ';' or '^').
  convert data.csv --out data.tsv
  convert data.csv --out data.dsv --out-delimiter '^'",
        run: edit::convert,
    },
];

const COMMON: &str = "Columns (C, LIST): a header name (city), a number counted from 1 (3), or a letter (C);
  LIST is comma-separated: --columns name,3,age.
Rows (R, RANGE): file row numbers as in the app; the header is row 1.
--where EXPR: COLUMN OP VALUE, with OP one of
  =  !=  >  >=  <  <=   (numbers compare as numbers, else as text)
  ~  !~                 (contains / doesn't contain)
  =~ !=~                (matches / doesn't match a regex)
  e.g. --where \"age>=30\" --where \"city~to\" --where \"notes=\" (empty). -i ignores case.
Input: --delimiter D (, ; tab | or any text), --standard S (rfc4180, delimiter-only, backslash, ascii),
  --encoding E, --header-rows N (default 1; 0 when the file has no header).
Edits change FILE in place (written to a temporary file, then renamed over it), keeping its
  delimiter, quoting, encoding and line endings. --dry-run shows what would change and writes
  nothing; --out OUT writes the result elsewhere; --stdout prints it; --backup keeps FILE.bak.
  --escapes turns \\n \\t \\\\ in values into a line break, tab and backslash.
--json: machine-readable output (results, or a summary of an edit).";

const AGENT_NOTES: &str = "Quick start for agents:
  superfastcsv-cli headers data.csv --json            # learn the columns
  superfastcsv-cli rows data.csv --where \"status=open\" --format json --limit 20
  superfastcsv-cli set data.csv --column status --value done --where \"id=42\" --dry-run
  superfastcsv-cli insert-rows data.csv --object '{\"id\":43,\"status\":\"open\"}'";

pub fn is_command(arg: &str) -> bool {
    COMMANDS.iter().any(|c| c.name == arg) || matches!(arg, "help" | "--help" | "-h")
}

pub fn help() -> String {
    let mut s = format!(
        "superfastcsv {}\n\nUsage: superfastcsv-cli <command> FILE [options]\n",
        env!("CARGO_PKG_VERSION")
    );
    for (group, title) in [
        (Group::Read, "Read"),
        (Group::Edit, "Edit (change FILE in place; --dry-run to preview)"),
        (
            Group::Transform,
            "Transform (write to stdout or --out; --in-place to change FILE)",
        ),
    ] {
        s.push_str(&format!("\n{title}:\n"));
        for c in COMMANDS.iter().filter(|c| c.group == group) {
            s.push_str(&format!("  {:<15} {}\n", c.name, c.summary));
        }
    }
    s.push_str(&format!(
        "\n{COMMON}\n\nExit code: 0 done or found, 1 nothing found or nothing to change, 2 error.\n\n{AGENT_NOTES}\n\nRun `superfastcsv-cli <command> --help` for a command's options.\n"
    ));
    s
}

fn command_help(c: &Command) -> String {
    let mut s = format!("{}: {}\n\nUsage: superfastcsv-cli {}\n", c.name, c.summary, c.usage);
    if !c.details.is_empty() {
        s.push_str(&format!("\n{}\n", c.details));
    }
    s.push_str(&format!("\n{COMMON}\n"));
    s
}

#[derive(Default)]
pub(crate) struct Opts {
    /// FILE, then any other plain arguments (a RANGE for `rows`).
    args: Vec<String>,
    out: Option<PathBuf>,
    delimiter: Option<String>,
    standard: Option<Standard>,
    encoding: Option<String>,
    header_rows: usize,
    out_delimiter: Option<String>,
    out_standard: Option<Standard>,
    out_encoding: Option<String>,
    line_ending: Option<LineEnding>,
    column: Option<String>,
    columns: Option<String>,
    row: Option<String>,
    rows: Option<String>,
    wheres: Vec<String>,
    all: bool,
    value: Option<String>,
    values: Vec<String>,
    objects: Vec<String>,
    stdin: bool,
    name: Option<String>,
    header: Option<String>,
    at: Option<String>,
    to: Option<String>,
    text: Option<String>,
    regex: Option<String>,
    with: Option<String>,
    ignore_case: bool,
    whole_cell: bool,
    format: Option<String>,
    limit: Option<usize>,
    offset: usize,
    count: bool,
    max_width: Option<usize>,
    desc: bool,
    json: bool,
    dry_run: bool,
    in_place: bool,
    stdout: bool,
    backup: bool,
    force: bool,
    escapes: bool,
}

impl Opts {
    fn file(&self) -> Result<&Path, String> {
        self.args
            .first()
            .map(Path::new)
            .ok_or_else(|| "No input file given".to_string())
    }

    /// A value option, with `\n`, `\t` and `\\` turned into characters when
    /// `--escapes` is given.
    fn unescape(&self, s: &str) -> String {
        if !self.escapes {
            return s.to_string();
        }
        let mut out = String::with_capacity(s.len());
        let mut it = s.chars();
        while let Some(ch) = it.next() {
            if ch != '\\' {
                out.push(ch);
                continue;
            }
            match it.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some(o) => {
                    out.push('\\');
                    out.push(o);
                }
                None => out.push('\\'),
            }
        }
        out
    }
}

fn parse_opts(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        header_rows: 1,
        ..Opts::default()
    };
    let mut it = args.iter();
    let num = |s: String, what: &str| {
        s.trim()
            .parse::<usize>()
            .map_err(|_| format!("{what} needs a number, not {s}"))
    };
    while let Some(a) = it.next() {
        let mut val = || it.next().cloned().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--out" | "-o" => o.out = Some(val()?.into()),
            "--delimiter" | "-d" => o.delimiter = Some(csv::parse_delimiter(&val()?).ok_or("Empty delimiter")?),
            "--standard" => o.standard = Some(standard(&val()?)?),
            "--encoding" => o.encoding = Some(val()?),
            "--header-rows" => o.header_rows = num(val()?, "--header-rows")?,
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
            "--column" | "-c" => o.column = Some(val()?),
            "--columns" => o.columns = Some(val()?),
            "--row" | "-r" => o.row = Some(val()?),
            "--rows" => o.rows = Some(val()?),
            "--where" | "-w" => o.wheres.push(val()?),
            "--all" => o.all = true,
            "--value" | "-v" => o.value = Some(val()?),
            "--values" => o.values.push(val()?),
            "--object" => o.objects.push(val()?),
            "--stdin" => o.stdin = true,
            "--name" => o.name = Some(val()?),
            "--header" => o.header = Some(val()?),
            "--at" => o.at = Some(val()?),
            "--to" => o.to = Some(val()?),
            "--text" => o.text = Some(val()?),
            "--regex" => o.regex = Some(val()?),
            "--with" => o.with = Some(val()?),
            "--ignore-case" | "-i" => o.ignore_case = true,
            "--whole-cell" => o.whole_cell = true,
            "--format" | "-f" => o.format = Some(val()?.to_ascii_lowercase()),
            "--limit" | "-n" => o.limit = Some(num(val()?, "--limit")?),
            "--offset" => o.offset = num(val()?, "--offset")?,
            "--count" => o.count = true,
            "--max-width" => o.max_width = Some(num(val()?, "--max-width")?),
            "--desc" => o.desc = true,
            "--json" => o.json = true,
            "--dry-run" => o.dry_run = true,
            "--in-place" => o.in_place = true,
            "--stdout" => o.stdout = true,
            "--backup" => o.backup = true,
            "--force" => o.force = true,
            "--escapes" => o.escapes = true,
            // A lone "-" is a value (e.g. a range like "-20" is handled below).
            s if s.starts_with("--")
                || (s.starts_with('-') && s.len() == 2 && !s[1..].starts_with(|c: char| c.is_ascii_digit())) =>
            {
                return Err(format!("Unknown option: {s}"));
            }
            s => o.args.push(s.to_string()),
        }
    }
    Ok(o)
}

fn standard(s: &str) -> Result<Standard, String> {
    Standard::from_name(s).ok_or_else(|| format!("Unknown standard: {s}"))
}

pub(crate) struct Loaded {
    rows: ops::Rows,
    dialect: Dialect,
    encoding: String,
    bytes: u64,
    /// Some bytes weren't valid in the encoding; writing back would lose them.
    lossy: bool,
}

impl Loaded {
    /// Header rows actually present.
    fn header_rows(&self, o: &Opts) -> usize {
        o.header_rows.min(self.rows.len())
    }
}

fn load(o: &Opts) -> Result<Loaded, String> {
    let path = o.file()?;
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
    let mut rows = csv::parse(&decoded.text, &d);
    // An empty file is one empty row to the parser; it has no rows.
    if rows.len() == 1 && rows[0].iter().all(String::is_empty) {
        rows.clear();
    }
    Ok(Loaded {
        rows,
        dialect: d,
        encoding: decoded.encoding,
        bytes: bytes.len() as u64,
        lossy: decoded.lossy,
    })
}

/// The file's text for `rows`, with the `--out-*` options applied.
fn serialize(o: &Opts, l: &Loaded, rows: &[Vec<String>], dialect: Option<&Dialect>) -> Result<Vec<u8>, String> {
    let mut d = dialect.unwrap_or(&l.dialect).clone();
    if let Some(x) = &o.out_delimiter {
        d.delimiter = x.clone();
    } else if let Some(x) = o.out.as_deref().and_then(Dialect::delimiter_for_path) {
        // --out data.tsv writes tabs, .psv pipes, .csv commas.
        d.delimiter = x.to_string();
    }
    if let Some(s) = o.out_standard {
        d.standard = s;
    }
    if let Some(le) = o.line_ending {
        d.line_ending = le;
    }
    let text = csv::write(rows, &d, NewlinePolicy::Refuse).map_err(|e| e.to_string())?;
    let enc = o.out_encoding.as_deref().unwrap_or(&l.encoding);
    csv::encode(&text, enc)
}

fn write_out(dest: Option<&Path>, bytes: &[u8]) -> Result<(), String> {
    match dest {
        Some(p) => crate::fsio::write_atomic(p, bytes),
        None => {
            use std::io::Write;
            std::io::stdout().write_all(bytes).map_err(|e| e.to_string())
        }
    }
}

/// Where a command's result goes.
enum Dest {
    Stdout,
    File(PathBuf),
    /// Back over the input file.
    InPlace(PathBuf),
}

/// Edits go back to FILE unless `--out` or `--stdout` says otherwise;
/// transforms go to stdout unless `--out` or `--in-place`.
fn destination(o: &Opts, edit: bool) -> Result<Dest, String> {
    if let Some(p) = &o.out {
        return Ok(Dest::File(p.clone()));
    }
    if o.stdout || (!edit && !o.in_place) {
        return Ok(Dest::Stdout);
    }
    Ok(Dest::InPlace(o.file()?.to_path_buf()))
}

/// Writes an edit's result (or reports it, for `--dry-run`), then prints
/// `summary`. `changed` is how many cells, rows or columns changed: none
/// means nothing is written and the exit code is 1.
fn finish(
    o: &Opts,
    l: &Loaded,
    rows: &[Vec<String>],
    summary: &str,
    changed: usize,
    edit: bool,
) -> Result<i32, String> {
    let dest = destination(o, edit)?;
    let report = |written: Option<&Path>| {
        let to_stderr = matches!(dest, Dest::Stdout) && !o.dry_run;
        let line = if o.json {
            format!(
                "{{\"changed\":{changed},\"dry_run\":{},\"rows\":{},\"columns\":{},\"written\":{},\"summary\":{}}}",
                o.dry_run,
                rows.len(),
                ops::width(rows),
                written.map_or("null".into(), |p| json_str(&p.display().to_string())),
                json_str(summary)
            )
        } else if o.dry_run {
            format!("Dry run: {summary}. Nothing was written.")
        } else if let Some(p) = written {
            format!("{summary}. Saved {}.", p.display())
        } else {
            summary.to_string()
        };
        if to_stderr {
            eprintln!("{line}");
        } else {
            println!("{line}");
        }
    };
    if changed == 0 && edit {
        report(None);
        return Ok(1);
    }
    if o.dry_run {
        report(None);
        return Ok(0);
    }
    let bytes = serialize(o, l, rows, None)?;
    match &dest {
        Dest::Stdout => {
            write_out(None, &bytes)?;
            report(None);
        }
        Dest::File(p) => {
            write_out(Some(p), &bytes)?;
            report(Some(p));
        }
        Dest::InPlace(p) => {
            if l.lossy && !o.force {
                return Err(format!(
                    "{} has bytes that aren't valid {}; writing it back would change them. Pass --encoding, or --force to write anyway.",
                    p.display(),
                    l.encoding
                ));
            }
            if o.backup {
                let mut bak = p.clone().into_os_string();
                bak.push(".bak");
                std::fs::copy(p, &bak).map_err(|e| format!("Couldn't write the backup: {e}"))?;
            }
            write_out(Some(p), &bytes)?;
            report(Some(p));
        }
    }
    Ok(0)
}

fn json_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

// ---------------------------------------------------------------- columns

/// Column `c`'s name: its cell in the last header row, or its number.
fn column_name(rows: &[Vec<String>], header_rows: usize, c: usize) -> String {
    let name = if header_rows > 0 {
        ops::cell(rows, header_rows - 1, c)
    } else {
        ""
    };
    if name.is_empty() {
        (c + 1).to_string()
    } else {
        name.to_string()
    }
}

/// Names for JSON keys: unique, never empty.
fn column_keys(rows: &[Vec<String>], header_rows: usize, cols: &[usize]) -> Vec<String> {
    let mut seen = std::collections::HashMap::<String, usize>::new();
    cols.iter()
        .map(|&c| {
            let base = column_name(rows, header_rows, c);
            let n = seen.entry(base.clone()).or_insert(0);
            *n += 1;
            if *n == 1 { base } else { format!("{base} ({n})") }
        })
        .collect()
}

/// Column letters (A, B, …, AA) to an index.
fn letters_to_col(s: &str) -> Option<usize> {
    if s.is_empty() || s.len() > 3 || !s.bytes().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    let mut n = 0usize;
    for b in s.bytes() {
        n = n * 26 + usize::from(b - b'A') + 1;
    }
    Some(n - 1)
}

/// A column given by number (from 1), header name, or letter.
fn resolve_col(rows: &[Vec<String>], header_rows: usize, s: &str) -> Result<usize, String> {
    let s = s.trim();
    if let Ok(n) = s.parse::<usize>() {
        return n.checked_sub(1).ok_or_else(|| "Columns are counted from 1".to_string());
    }
    if header_rows > 0
        && let Some(h) = rows.get(header_rows - 1)
    {
        if let Some(i) = h.iter().position(|x| x.trim() == s) {
            return Ok(i);
        }
        let lower = s.to_lowercase();
        if let Some(i) = h.iter().position(|x| x.trim().to_lowercase() == lower) {
            return Ok(i);
        }
    }
    if let Some(c) = letters_to_col(s) {
        return Ok(c);
    }
    let names: Vec<String> = (0..ops::width(rows).min(60))
        .map(|c| column_name(rows, header_rows, c))
        .collect();
    Err(format!("No column named {s:?}. Columns: {}", names.join(", ")))
}

fn resolve_cols(rows: &[Vec<String>], header_rows: usize, list: &str) -> Result<Vec<usize>, String> {
    list.split(',')
        .filter(|s| !s.trim().is_empty())
        .map(|s| resolve_col(rows, header_rows, s))
        .collect()
}

// ------------------------------------------------------------------- rows

/// A 1-based row number (or `end`, the last row) to an index.
fn row_number(s: &str, len: usize) -> Result<usize, String> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("end") || s.eq_ignore_ascii_case("last") {
        return Ok(len.max(1) - 1);
    }
    s.parse::<usize>()
        .ok()
        .and_then(|n| n.checked_sub(1))
        .ok_or_else(|| format!("Not a row number (rows are counted from 1): {s}"))
}

/// A RANGE (`5`, `10-40`, `100-`, `-20`, `2,7,9-12`) to sorted row
/// indexes within a table of `len` rows.
fn parse_range(spec: &str, len: usize) -> Result<Vec<usize>, String> {
    let mut out = Vec::new();
    for part in spec.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (
                if a.trim().is_empty() { 0 } else { row_number(a, len)? },
                if b.trim().is_empty() {
                    len.max(1) - 1
                } else {
                    row_number(b, len)?
                },
            ),
            None => {
                let r = row_number(part, len)?;
                (r, r)
            }
        };
        if a > b {
            return Err(format!("Range {part} runs backwards"));
        }
        if a < len {
            out.extend(a..=b.min(len - 1));
        }
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Op {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    Contains,
    NotContains,
    Matches,
    NotMatches,
}

const OPS: &[(&str, Op)] = &[
    ("!=~", Op::NotMatches),
    ("=~", Op::Matches),
    ("!~", Op::NotContains),
    ("!=", Op::Ne),
    (">=", Op::Ge),
    ("<=", Op::Le),
    ("==", Op::Eq),
    ("=", Op::Eq),
    ("~", Op::Contains),
    (">", Op::Gt),
    ("<", Op::Lt),
];

/// One `--where COLUMN OP VALUE` condition.
struct Cond {
    col: usize,
    op: Op,
    value: String,
    value_lower: String,
    num: Option<f64>,
    re: Option<Regex>,
    ignore_case: bool,
}

impl Cond {
    fn parse(expr: &str, rows: &[Vec<String>], header_rows: usize, ignore_case: bool) -> Result<Cond, String> {
        let found = expr.char_indices().find_map(|(i, _)| {
            OPS.iter()
                .find(|(t, _)| expr[i..].starts_with(t))
                .map(|(t, op)| (i, *t, *op))
        });
        let Some((i, tok, op)) = found else {
            return Err(format!(
                "--where {expr:?} has no operator; use COLUMN OP VALUE with OP = != > >= < <= ~ !~ =~ !=~"
            ));
        };
        let name = expr[..i].trim();
        if name.is_empty() {
            return Err(format!("--where {expr:?} has no column before {tok}"));
        }
        let col = resolve_col(rows, header_rows, name)?;
        let value = expr[i + tok.len()..].trim().to_string();
        let re = match op {
            Op::Matches | Op::NotMatches => Some(
                RegexBuilder::new(&value)
                    .case_insensitive(ignore_case)
                    .build()
                    .map_err(|e| format!("Bad regex in --where: {e}"))?,
            ),
            _ => None,
        };
        Ok(Cond {
            col,
            op,
            num: ops::number(&value),
            value_lower: value.to_lowercase(),
            value,
            re,
            ignore_case,
        })
    }

    fn test(&self, row: &[String]) -> bool {
        let cell = row.get(self.col).map_or("", String::as_str);
        let text_eq = || {
            if self.ignore_case {
                cell.to_lowercase() == self.value_lower
            } else {
                cell == self.value
            }
        };
        match self.op {
            Op::Eq | Op::Ne => {
                let eq = match (ops::number(cell), self.num) {
                    (Some(a), Some(b)) => a == b,
                    _ => text_eq(),
                };
                eq == (self.op == Op::Eq)
            }
            Op::Gt | Op::Ge | Op::Lt | Op::Le => {
                let ord = match (ops::number(cell), self.num) {
                    (Some(a), Some(b)) => a.partial_cmp(&b),
                    // A number comparison skips cells that aren't numbers.
                    (None, Some(_)) => None,
                    _ if cell.is_empty() => None,
                    _ if self.ignore_case => Some(cell.to_lowercase().cmp(&self.value_lower)),
                    _ => Some(cell.cmp(self.value.as_str())),
                };
                ord.is_some_and(|o| match self.op {
                    Op::Gt => o.is_gt(),
                    Op::Ge => o.is_ge(),
                    Op::Lt => o.is_lt(),
                    _ => o.is_le(),
                })
            }
            Op::Contains | Op::NotContains => {
                let has = if self.ignore_case {
                    cell.to_lowercase().contains(&self.value_lower)
                } else {
                    cell.contains(&self.value)
                };
                has == (self.op == Op::Contains)
            }
            Op::Matches | Op::NotMatches => {
                self.re.as_ref().is_some_and(|re| re.is_match(cell)) == (self.op == Op::Matches)
            }
        }
    }
}

fn conditions(o: &Opts, l: &Loaded) -> Result<Vec<Cond>, String> {
    let h = l.header_rows(o);
    o.wheres
        .iter()
        .map(|w| Cond::parse(w, &l.rows, h, o.ignore_case))
        .collect()
}

/// The data rows (never header rows) that pass every `--where`, within
/// `--rows` when given.
fn selected_rows(o: &Opts, l: &Loaded, range: Option<&str>) -> Result<Vec<usize>, String> {
    let h = l.header_rows(o);
    let conds = conditions(o, l)?;
    let base: Vec<usize> = match range {
        Some(spec) => parse_range(spec, l.rows.len())?,
        None => (h..l.rows.len()).collect(),
    };
    Ok(base
        .into_iter()
        .filter(|&r| r >= h && conds.iter().all(|c| c.test(&l.rows[r])))
        .collect())
}

/// Runs `args` (command first). Returns the exit code.
pub fn run(args: &[String]) -> i32 {
    let Some(name) = args.first() else {
        print!("{}", help());
        return 2;
    };
    if matches!(name.as_str(), "help" | "--help" | "-h") {
        match args.get(1).and_then(|n| COMMANDS.iter().find(|c| c.name == n)) {
            Some(c) => print!("{}", command_help(c)),
            None => print!("{}", help()),
        }
        return 0;
    }
    let Some(cmd) = COMMANDS.iter().find(|c| c.name == name) else {
        eprintln!("Unknown command: {name}\n\n{}", help());
        return 2;
    };
    if args[1..].iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", command_help(cmd));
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

#[cfg(test)]
mod tests;
