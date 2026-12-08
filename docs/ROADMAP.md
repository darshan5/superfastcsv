# Roadmap

✅ done · 🟡 partial · ⬜ not started. Size estimates: S < 1 day, M a few days, L a week or more.

## Done in 0.1
- ✅ Parsing standards: RFC 4180, All Quotes, Sparse Quotes, Delimiter Only (with the line-break prompt on save), backslash escapes, ASCII Separated Values
- ✅ Multi-character and Unicode delimiters, delimiter auto-detection, line-ending detection, encodings with BOM detection, saving in another encoding
- ✅ Safe save (temporary file, then rename), unsaved-changes prompts, reload, reload with different parameters from the File Metadata pane
- ✅ Reload when another program changes the file, if there are no unsaved edits
- ✅ Virtualized grid with sticky labels, frozen and highlighted header rows, column resizing, shaded rows, letter or number labels
- ✅ Editing: typing overwrites (across a multi-cell selection too), F2 to append, Enter/Tab/Esc, editor pane, undo and redo
- ✅ Clipboard: copy as TSV, with header, Markdown or HTML; paste TSV/CSV/Markdown with detection
- ✅ Insert, remove, move and duplicate rows and columns; transpose; 8 case conversions; trim; fill series; UUID v4; copy the main cell to the selection
- ✅ Remove duplicate rows (all columns or the selected ones), remove empty rows and columns
- ✅ Sort by column or row, number-aware and natural, header kept in place, double-click a label to sort
- ✅ Find, find next and previous, replace all, with case, regex, whole-cell and in-selection options
- ✅ Command launcher (Ctrl+L / Ctrl+Shift+P) and chord shortcuts such as Ctrl+K Ctrl+E
- ✅ Statistics, unique values with histogram, sum and mean of the selection in the status bar
- ✅ Update check (GitHub releases, monthly, off-thread), recent files, preferences, multiple tabs, drag and drop
- ✅ CLI for agents: read (`info`, `headers`, `rows`, `get`, `search`, `stats`, `unique`), edit in place (`create`, `set`, `insert-rows`, `delete-rows`, `insert-column`, `delete-columns`, `rename-column`, `move-column`, `replace`) and transform (`sort`, `dedupe`, `convert`), with column names, `--where` filters, `--dry-run` and `--json`
- ✅ Folder view (Ctrl+B), column and cell context menus, drag a column label to move columns, always-visible scroll bars
- ✅ Minimal quoting on save, "trailing delimiters" padding, `.dsv`/`.psv` defaults, case-sensitive sorting by default, read-only prompt at 100 MB
- ✅ Status bar with selection size, cell length, sum and mean, delimiter, standard, encoding, line ending and Editable. Startup update notice with "Don't alert me again about this version".

## Next
| Feature | Size |
|---|---|
| Large files: keep the file mapped plus a row-offset index, parse cells lazily, store edits as an overlay. Replaces `Vec<Vec<String>>`, which uses about 9× the file size. | L |
| Diff-based undo for structural edits instead of whole-table snapshots | M |
| Filters: add, edit, remove, regex, pick values from a list. Hide and show rows and columns. "Save Visible Data As". | L |
| Find all, highlight matches, preview replace, replace next and previous, add next match to selection (Ctrl+D) | M |
| Split and join cells, keep left/middle/right part, prepend and append, reshape | M |
| Number and date conversion: date/time format, number format, decimals, zero-fill, random numbers, timestamps | M |
| Middle-drag to increment or decrement, UUID v7, Add or Update ID Column | S |
| Editable keyboard shortcuts (a JSON file plus a Preferences tab, with conflict detection) | M |
| Per-extension default parameters (File Extension Options) | S |
| Go to File (Ctrl+P) and New Window shown in the tab list (the folder view is done) | M |
| Column Analysis tab and Pivot Table (sum, mean, median, count, variance, std dev) | L |
| Column Lookup (a VLOOKUP across tabs) | M |
| Import and export JSON or XML | M |
| Print and export to PDF | L |
| Themes beyond dark and light, font picker, auto-fit row and column sizes | M |
| Web actions: follow hyperlinks, e-mail, web search, map search | S |
| Selection extras: invert, select duplicates, select from the main cell to…, select by block | M |
| Preferences as a searchable list with a Default button on every setting; settings and shortcuts kept as editable files | M |
| Switch to Tab 1–10 (Alt+1…Alt+0), scroll and go-by-screen commands, Go to File | S |
| Settings for 0-based labels, auto-fit column width, snap to row after scrolling | S |
| App icon (`assets/windows/app.ico`, `assets/macos/AppIcon.icns`) | S |

## Design choices
- **Line endings**: a file keeps its own line ending when saved.
- **Sort order**: numbers, then text, with empty cells last in both directions.
