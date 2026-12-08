# superfastcsv

A fast CSV editor written in pure Rust (Windows and macOS). It opens files with
millions of rows quickly, keeps every action one search away in the command
launcher, and comes with a console CLI for scripts and AI agents.

![superfastcsv with the folder view open, showing a 100,000-row CSV file](docs/screenshot.png)

## Download

Releases are published on the [Releases page](https://github.com/darshan5/superfastcsv/releases):

| File | What it is |
|---|---|
| `superfastcsv-vX-windows-x64-setup.exe` | Windows installer (per user, no admin needed) |
| `superfastcsv-vX-windows-x64.exe` | Standalone Windows app |
| `superfastcsv-cli-vX-windows-x64.exe` | Standalone console CLI |
| `superfastcsv-vX-macos-apple-silicon.dmg` | macOS app (contains the CLI) |

## Build

```sh
cargo build --release
# target/release/superfastcsv(.exe) and target/release/superfastcsv-cli(.exe)
cargo test
```

## Features

- **Reading and writing**: any delimiter, including multi-character and Unicode ones, detected automatically. Opens and saves `.csv` (comma), `.tsv` (tab), `.psv` (pipe) and `.dsv` (any delimiter): **Save As** sets the delimiter from the extension you pick, and **File → Save As Type → DSV** asks which delimiter to use. Six parsing standards: RFC 4180, All Quotes, Sparse Quotes, Delimiter Only, backslash escapes, and ASCII Separated Values. UTF-8/16 with BOM detection and legacy code pages. Line endings are kept. Saving is safe (temporary file, then rename). Any parameter can be changed and the file reloaded from the **File Metadata** pane.
- **Large files**: only the visible cells are drawn. A 1M-row, 51 MB file opens and shows its first screen in about 1.2 s. Files above a size you set open read-only.
- **Editing**: type over a cell (or a whole selection), F2 to edit in place, a multi-line editor pane, and unlimited undo and redo.
- **Table operations**: insert, remove, move and duplicate rows and columns (or drag a selected column's label to move it); transpose; number-aware natural sort (double-click a column label); remove duplicate or empty rows; 8 case conversions; trim; fill with a series or UUIDs.
- **Context menus**: right-click a column label to copy, clear, delete, sort or search in that column; right-click cells to cut, copy, clear, edit or insert and delete rows.
- **Folder view** (`Ctrl+B`): a tree of the folders you add on the left. Double-click a file to open it, or drop a folder on the window to add it.
- **Clipboard**: copy as TSV, Markdown or HTML, or with the header. Paste detects TSV, CSV or Markdown.
- **Find and replace**: case, regex, whole-cell and in-selection options.
- **Analysis**: column statistics, unique values with a histogram, and the sum and mean of the selection in the status bar.
- **Command launcher** (`Ctrl+L` or `Ctrl+Shift+P`): fuzzy search over every command, with its shortcut. Two-key chords such as `Ctrl+K, Ctrl+E` are supported.
- **Updates**: a monthly background check of GitHub releases. It can be turned off in Preferences, and a check sends only the app's name and version.

See [docs/ROADMAP.md](docs/ROADMAP.md) for what's next.

## Command line

`superfastcsv-cli` reads and edits CSV files without the app, for scripts and AI agents. It is a console program: the shell waits for it, pipes work, and the exit code is meaningful (0 done or found, 1 nothing found or nothing to change, 2 error). `superfastcsv <command>` runs the same commands.

```sh
# Read
superfastcsv-cli info data.csv --json
superfastcsv-cli headers data.csv                      # columns: number, name, type, sample
superfastcsv-cli rows data.csv 10-40                   # rows by number (the header is row 1)
superfastcsv-cli rows data.csv --where "city=Lima" --where "age>=30" --columns id,name --format json
superfastcsv-cli rows data.csv --where "status!=done" --count
superfastcsv-cli get data.csv --row 12 --column email
superfastcsv-cli search data.csv --regex "@example\.com$" --columns email
superfastcsv-cli stats data.csv --columns price --where "region=EU" --json
superfastcsv-cli unique data.csv --column city

# Edit in place (atomic; keeps delimiter, quoting, encoding and line endings)
superfastcsv-cli set data.csv --column status --value done --where "id=42" --dry-run
superfastcsv-cli insert-rows data.csv --object '{"id":43,"name":"Ann","status":"open"}'
superfastcsv-cli insert-rows data.csv --values '44,"Smith, J",open' --at 2
superfastcsv-cli delete-rows data.csv --where "status=cancelled"
superfastcsv-cli insert-column data.csv --name priority --value normal --at status
superfastcsv-cli rename-column data.csv --column priority --name prio
superfastcsv-cli move-column data.csv --column prio --to 1
superfastcsv-cli delete-columns data.csv --columns prio,notes
superfastcsv-cli replace data.csv --regex "^(\w+) (\w+)$" --with '$2, $1' --columns name
superfastcsv-cli create new.csv --header "id,name,status"

# Transform (to stdout or --out; --in-place to change the file)
superfastcsv-cli sort data.csv --column price --desc --out sorted.csv
superfastcsv-cli dedupe data.csv --columns email --in-place
superfastcsv-cli convert data.csv --out data.tsv --out-encoding UTF-8   # .tsv/.psv/.csv set the delimiter
superfastcsv-cli convert data.csv --out data.dsv --out-delimiter '^'
```

- **Columns** are named by header (case-insensitive), by number from 1, or by letter.
- **`--where COLUMN OP VALUE`** filters rows. The operators are `=` `!=` `>` `>=` `<` `<=` (numbers compare as numbers), `~` `!~` (contains), and `=~` `!=~` (regex). Repeat `--where` to require several conditions, and add `-i` to ignore case.
- **Edits** accept `--dry-run` to preview, `--out` to write elsewhere, `--stdout` to print the result, `--backup` to keep `FILE.bak`, and `--json` for a machine-readable summary. A file whose bytes don't decode cleanly isn't written back unless you pass `--force`.
- `superfastcsv-cli help` lists everything, and `superfastcsv-cli <command> --help` shows a command's options.

Input options shared by all commands: `--delimiter`, `--standard`, `--encoding`, `--header-rows`.

### For AI agents
Start with `headers FILE --json` to learn the columns. Then read with `rows ... --format json` (paged 50 at a time, with the next `--offset` on stderr) and preview each edit with `--dry-run`. On Windows, use `superfastcsv-cli`, not `superfastcsv`: the app is a GUI program, so a shell doesn't wait for it.

## Source layout

| Path | What it holds |
|---|---|
| `src/csv/` | Dialects, parsing, writing, delimiter detection, encodings. No UI code. |
| `src/ops.rs` | Table operations as pure functions: sort, dedupe, transpose, case, statistics, clipboard formats. |
| `src/doc.rs` | An open file: cells, parameters, undo and redo, safe save. |
| `src/commands.rs` | The command registry: names, menu paths and default shortcuts. Menus and the launcher are built from it. |
| `src/app.rs` | Application state and what each command does. |
| `src/grid.rs` | The virtualized table view, its context menus and column dragging. |
| `src/folders.rs` | The folder view. |
| `src/ui.rs` | Menus, panes, dialogs, launcher, shortcut dispatch. |
| `src/update.rs` | GitHub release check. |
| `src/config.rs` | Settings and recent files (JSON in the user config folder; `SUPERFASTCSV_CONFIG_DIR` overrides it). |
| `src/cli/`, `src/bin/superfastcsv-cli.rs` | Headless commands (read, edit, transform) and the console program. |
| `docs/ROADMAP.md` | What is done and what comes next. |

## Related projects

Other fast native Rust apps by the same author, built the same way for AI agents: each has a
console `-cli` program for Windows (in the installer and as its own `.exe`), headless commands
with `--json` output and exit codes, and the same notes for cmd and PowerShell.

- **[OpenViSQL](https://github.com/darshan5/openvisql)**: a desktop SQL client for MySQL, MariaDB,
  PostgreSQL and SQLite. `openvisql-cli` runs SQL against a saved connection and prints the
  results as a table, CSV, TSV, JSON or Markdown.
- **[superfastnotepad](https://github.com/darshan5/superfastnotepad)**: a text and source-code
  editor. `superfastnotepad-cli` searches, tails, converts, diffs and formats text files.
- **[SuperFastImageView](https://github.com/darshan5/superfastimageview)**: an image viewer that
  shows the first image in about 100 ms. `superfastimageview-cli` gets image `info` and can
  `convert`, `resize`, `rotate`, `strip` metadata and `compress`.

## License

MIT
