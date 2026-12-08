//! Application state and what each command does.

use std::path::{Path, PathBuf};

use crate::commands::{self, Cmd, Keys, Shortcut};
use crate::config::{Persisted, Settings};
use crate::csv::{NewlinePolicy, Standard};
use crate::doc::Document;
use crate::ops::{self, CaseOp};
use crate::update::{self, UpdateState};

/// A rectangular selection between an anchor cell and the cursor (the
/// "main" cell).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: (usize, usize),
    pub cursor: (usize, usize),
}

impl Selection {
    pub fn at(r: usize, c: usize) -> Selection {
        Selection {
            anchor: (r, c),
            cursor: (r, c),
        }
    }
    pub fn rows(&self) -> std::ops::RangeInclusive<usize> {
        self.anchor.0.min(self.cursor.0)..=self.anchor.0.max(self.cursor.0)
    }
    pub fn cols(&self) -> std::ops::RangeInclusive<usize> {
        self.anchor.1.min(self.cursor.1)..=self.anchor.1.max(self.cursor.1)
    }
    pub fn contains(&self, r: usize, c: usize) -> bool {
        self.rows().contains(&r) && self.cols().contains(&c)
    }
    pub fn row_count(&self) -> usize {
        self.rows().count()
    }
    pub fn col_count(&self) -> usize {
        self.cols().count()
    }
}

/// Does a cell match the find query?
type Matcher = Box<dyn Fn(&str) -> bool>;

pub struct Tab {
    pub doc: Document,
    pub sel: Selection,
    /// Last column sorted by double-clicking its label, and whether it was
    /// ascending, so a second double-click reverses it.
    pub last_sort: Option<(usize, bool)>,
}

pub struct Editing {
    pub r: usize,
    pub c: usize,
    pub text: String,
    /// Focus the text field (and place the cursor at the end) on the next frame.
    pub focus: bool,
    /// Arrow keys save the cell and move to the next one, as after typing
    /// over a cell or a double-click. Off after F2 or a click in the editor:
    /// arrows then move the text cursor. F2 switches between the two.
    pub arrows_move: bool,
    /// The mouse has been up since the editor opened, so a click in it is
    /// a new click.
    pub armed: bool,
}

pub struct FindState {
    pub query: String,
    pub replace: String,
    pub show_replace: bool,
    pub case_sensitive: bool,
    pub regex: bool,
    pub whole_cell: bool,
    pub in_selection: bool,
    pub focus: bool,
    pub message: String,
}

pub enum PromptKind {
    FillSeries,
    GoToCell,
    /// Delimiter Only can't hold line breaks; the user picks a fix.
    SaveNewlines {
        tab: usize,
        path: PathBuf,
        message: String,
    },
    CloseUnsaved {
        tab: usize,
    },
    ExitUnsaved,
    /// Saving as .dsv: which delimiter?
    SaveDsv {
        tab: usize,
    },
}

/// The file types Save As offers, by name and extensions.
const SAVE_TYPES: &[(&str, &[&str])] = &[
    ("CSV, comma-separated", &["csv"]),
    ("TSV, tab-separated", &["tsv", "tab"]),
    ("PSV, pipe-separated", &["psv"]),
    ("DSV, any delimiter", &["dsv"]),
    ("Text", &["txt", "dat"]),
];

pub struct Prompt {
    pub kind: PromptKind,
    pub input: String,
    pub focus: bool,
}

pub struct Launcher {
    pub query: String,
    pub selected: usize,
    pub focus: bool,
}

pub enum Analysis {
    Statistics(Vec<(String, ops::Stats)>),
    Unique {
        column: String,
        values: Vec<(String, usize)>,
        total: usize,
    },
}

pub struct App {
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub settings: Settings,
    pub settings_saved: Settings,
    pub persisted: Persisted,
    pub bindings: Vec<(Cmd, Keys)>,
    pub pending_chord: Option<Shortcut>,
    pub update: UpdateState,
    pub status: String,
    pub editing: Option<Editing>,
    pub find: Option<FindState>,
    pub prompt: Option<Prompt>,
    pub launcher: Option<Launcher>,
    pub analysis: Option<Analysis>,
    pub show_settings: bool,
    pub show_about: bool,
    /// Scroll so the cursor is visible on the next frame.
    pub scroll_to_cursor: bool,
    /// Closing was confirmed (or nothing was unsaved).
    pub allow_close: bool,
    pub applied_visuals: Option<(bool, f32)>,
    pub window_focused: bool,
    pub frames: u64,
    /// The startup update notice: closed for this session, and whether its
    /// "don't alert me again" box is ticked.
    pub update_notice_closed: bool,
    pub update_notice_dismiss: bool,
    /// What the open table context menu is for.
    pub grid_menu: Option<crate::grid::GridMenu>,
    /// What this app last put on the clipboard, as text and as cells. When
    /// the clipboard still holds that text, pasting uses the cells as they
    /// were, so a column of "Smith, John" isn't split at its commas.
    pub clip: Option<(String, ops::Rows)>,
}

impl App {
    pub fn new(files: Vec<PathBuf>) -> App {
        let settings = Settings::load();
        let mut app = App {
            tabs: Vec::new(),
            active: 0,
            settings_saved: settings.clone(),
            settings,
            persisted: Persisted::load(),
            bindings: commands::default_bindings(),
            pending_chord: None,
            update: UpdateState::default(),
            status: String::new(),
            editing: None,
            find: None,
            prompt: None,
            launcher: None,
            analysis: None,
            show_settings: false,
            show_about: false,
            scroll_to_cursor: false,
            allow_close: false,
            applied_visuals: None,
            window_focused: true,
            frames: 0,
            update_notice_closed: false,
            update_notice_dismiss: true,
            grid_menu: None,
            clip: None,
        };
        for f in files {
            app.open_path(&f);
        }
        if app.tabs.is_empty() {
            app.new_file();
        }
        app
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    pub fn new_file(&mut self) {
        self.tabs.push(Tab {
            doc: Document::new(self.settings.header_rows),
            sel: Selection::default(),
            last_sort: None,
        });
        self.active = self.tabs.len() - 1;
    }

    pub fn open_path(&mut self, path: &Path) {
        if path.is_dir() {
            self.add_folder(path);
            return;
        }
        if let Some(i) = self.tabs.iter().position(|t| t.doc.path.as_deref() == Some(path)) {
            self.active = i;
            return;
        }
        match Document::open(path, None, None, self.settings.header_rows) {
            Ok(mut doc) => {
                let mb = std::fs::metadata(path).map_or(0, |m| m.len()) / (1024 * 1024);
                if self.settings.read_only_prompt_mb > 0 && mb >= self.settings.read_only_prompt_mb {
                    doc.read_only = true;
                    self.status = format!("Opened read-only ({mb} MB). Toggle it in File Metadata to edit.");
                } else {
                    self.status = format!("Opened {} ({} rows)", doc.title(), doc.rows.len());
                }
                if doc.lossy {
                    self.status = format!(
                        "Some bytes aren't valid {}. Pick the right encoding in File Metadata and reload.",
                        doc.encoding
                    );
                }
                // Replace a single untouched empty tab.
                if self.tabs.len() == 1 && self.tabs[0].doc.path.is_none() && !self.tabs[0].doc.dirty {
                    self.tabs.clear();
                }
                self.tabs.push(Tab {
                    doc,
                    sel: Selection::default(),
                    last_sort: None,
                });
                self.active = self.tabs.len() - 1;
                self.persisted.add_recent(path, self.settings.recent_max);
                self.persisted.save();
            }
            Err(e) => self.status = e,
        }
    }

    /// Adds a folder to the folder view and shows it.
    pub fn add_folder(&mut self, dir: &Path) {
        let s = dir.display().to_string();
        if !self.settings.folders.contains(&s) {
            self.settings.folders.push(s);
        }
        self.settings.show_folders = true;
    }

    /// Moves columns `c0..c0 + nc` to before column `gap`, with their
    /// widths, and keeps them selected.
    pub fn move_columns(&mut self, c0: usize, nc: usize, gap: usize) {
        if nc == 0 || (gap >= c0 && gap <= c0 + nc) {
            return;
        }
        let Some(Some(to)) = self.change(|r| ops::move_columns(r, c0, nc, gap)) else {
            return;
        };
        let default_w = self.settings.default_column_width;
        let tab = self.tab_mut();
        let w = &mut tab.doc.col_widths;
        let need = (c0 + nc).max(gap);
        if w.len() < need {
            w.resize(need, default_w);
        }
        if gap > c0 {
            w[c0..gap].rotate_left(nc);
        } else {
            w[gap..c0 + nc].rotate_right(nc);
        }
        let rows = tab.sel.rows();
        tab.sel = Selection {
            anchor: (*rows.start(), to),
            cursor: (*rows.end(), to + nc - 1),
        };
        self.status = format!("Moved {nc} column(s)");
    }

    fn open_dialog(&mut self) {
        let files = rfd::FileDialog::new()
            .add_filter("Delimited files", &["csv", "tsv", "tab", "psv", "dsv", "txt", "dat"])
            .add_filter("CSV, comma-separated", &["csv"])
            .add_filter("TSV, tab-separated", &["tsv", "tab"])
            .add_filter("PSV, pipe-separated", &["psv"])
            .add_filter("DSV, any delimiter", &["dsv"])
            .add_filter("All files", &["*"])
            .pick_files();
        for f in files.unwrap_or_default() {
            self.open_path(&f);
        }
    }

    /// Saves tab `i`, asking for a path when it has none (or `save_as`).
    pub fn save_tab(&mut self, i: usize, save_as: bool) -> bool {
        self.save_tab_typed(i, save_as, None)
    }

    /// Like [`Self::save_tab`], with the dialog set to file type `ext`
    /// (csv, tsv, psv, dsv). A name ending in .csv, .tsv or .psv sets the
    /// delimiter to match.
    pub fn save_tab_typed(&mut self, i: usize, save_as: bool, ext: Option<&str>) -> bool {
        let path = match (&self.tabs[i].doc.path, save_as) {
            (Some(p), false) => p.clone(),
            _ => {
                let doc = &self.tabs[i].doc;
                let ext = ext.map_or_else(
                    || {
                        doc.path
                            .as_deref()
                            .and_then(|p| p.extension())
                            .map_or("csv".to_string(), |e| e.to_string_lossy().to_string())
                    },
                    str::to_string,
                );
                let stem = doc
                    .path
                    .as_deref()
                    .and_then(|p| p.file_stem())
                    .map_or_else(|| "Untitled".to_string(), |s| s.to_string_lossy().to_string());
                let mut dialog = rfd::FileDialog::new().set_file_name(format!("{stem}.{ext}"));
                if let Some(dir) = doc.path.as_deref().and_then(Path::parent) {
                    dialog = dialog.set_directory(dir);
                }
                for (name, exts) in SAVE_TYPES {
                    if exts.contains(&ext.to_ascii_lowercase().as_str()) {
                        dialog = dialog.add_filter(*name, exts);
                    }
                }
                for (name, exts) in SAVE_TYPES {
                    if !exts.contains(&ext.to_ascii_lowercase().as_str()) {
                        dialog = dialog.add_filter(*name, exts);
                    }
                }
                match dialog.add_filter("All files", &["*"]).save_file() {
                    Some(p) => p,
                    None => return false,
                }
            }
        };
        if save_as && let Some(d) = crate::csv::Dialect::delimiter_for_path(&path) {
            self.tabs[i].doc.dialect.delimiter = d.to_string();
        }
        self.save_tab_to(i, &path, NewlinePolicy::Refuse)
    }

    /// Save As for .dsv: asks for the delimiter first.
    pub fn save_as_dsv(&mut self, i: usize) {
        self.prompt = Some(Prompt {
            kind: PromptKind::SaveDsv { tab: i },
            input: self.tabs[i].doc.dialect.delimiter_label(),
            focus: true,
        });
    }

    pub fn save_tab_to(&mut self, i: usize, path: &Path, newlines: NewlinePolicy) -> bool {
        let doc = &mut self.tabs[i].doc;
        match doc.save_to(path, newlines) {
            Ok(()) => {
                self.status = format!("Saved {}", path.display());
                self.persisted.add_recent(path, self.settings.recent_max);
                self.persisted.save();
                true
            }
            Err(e) if doc.dialect.standard == Standard::DelimiterOnly && newlines == NewlinePolicy::Refuse => {
                self.prompt = Some(Prompt {
                    kind: PromptKind::SaveNewlines {
                        tab: i,
                        path: path.to_path_buf(),
                        message: e,
                    },
                    input: String::new(),
                    focus: false,
                });
                false
            }
            Err(e) => {
                self.status = format!("Save failed: {e}");
                false
            }
        }
    }

    pub fn close_tab(&mut self, i: usize, force: bool) {
        if !force && self.tabs[i].doc.dirty {
            self.active = i;
            self.prompt = Some(Prompt {
                kind: PromptKind::CloseUnsaved { tab: i },
                input: String::new(),
                focus: false,
            });
            return;
        }
        self.tabs.remove(i);
        self.editing = None;
        if self.tabs.is_empty() {
            self.new_file();
        }
        self.active = self.active.min(self.tabs.len() - 1);
    }

    pub fn any_unsaved(&self) -> bool {
        self.tabs.iter().any(|t| t.doc.dirty)
    }

    // ---------------------------------------------------------- selection

    /// The selected cells' text as rows.
    pub fn selected_rows(&self, with_header: bool) -> Vec<Vec<String>> {
        let t = self.tab();
        let mut out = Vec::new();
        if with_header && t.doc.header_rows > 0 && *t.sel.rows().start() >= t.doc.header_rows {
            for r in 0..t.doc.header_rows {
                out.push(t.sel.cols().map(|c| t.doc.cell(r, c).to_string()).collect());
            }
        }
        for r in t.sel.rows() {
            out.push(t.sel.cols().map(|c| t.doc.cell(r, c).to_string()).collect());
        }
        out
    }

    /// Applies `f` to every selected cell.
    fn map_selection(&mut self, f: impl Fn(&str) -> String) {
        let t = self.tab();
        let mut changes = Vec::new();
        for r in t.sel.rows() {
            for c in t.sel.cols() {
                let old = t.doc.cell(r, c);
                let new = f(old);
                if new != old {
                    changes.push((r, c, new));
                }
            }
        }
        self.set_cells(changes);
    }

    pub fn set_cells(&mut self, changes: Vec<(usize, usize, String)>) {
        if self.tab().doc.read_only {
            self.status = "This file is read-only.".into();
            return;
        }
        self.tab_mut().doc.set_cells(changes);
    }

    /// Runs a structural change on the active table.
    fn change<T>(&mut self, f: impl FnOnce(&mut ops::Rows) -> T) -> Option<T> {
        let out = self.tab_mut().doc.change(f);
        if out.is_none() {
            self.status = "This file is read-only.".into();
        }
        out
    }

    /// The cell a fill starts from and the opposite corner it runs to: the
    /// cell the selection was started from, unless that one is empty and
    /// the outlined cell (its other end) passes `ok`.
    fn fill_source(&self, ok: impl Fn(&str) -> bool) -> ((usize, usize), (usize, usize)) {
        let t = self.tab();
        let (mut a, c) = (t.sel.anchor, t.sel.cursor);
        // A whole column selected from its label starts on the header:
        // fill the data below it instead.
        let h = t.doc.header_rows;
        if a.0 < h && c.0 >= h {
            a.0 = h;
        }
        if t.doc.cell(a.0, a.1).is_empty() && ok(t.doc.cell(c.0, c.1)) {
            (c, a)
        } else {
            (a, c)
        }
    }

    pub fn paste_text(&mut self, text: &str) {
        let data = match &self.clip {
            Some((t, rows)) if t == text => rows.clone(),
            _ => ops::parse_clipboard(text),
        };
        if data.is_empty() {
            return;
        }
        let sel = self.tab().sel;
        let (r0, c0) = (*sel.rows().start(), *sel.cols().start());
        let mut changes = Vec::new();
        // One copied cell fills the whole selection.
        if data.len() == 1 && data[0].len() == 1 && (sel.row_count() > 1 || sel.col_count() > 1) {
            for r in sel.rows() {
                for c in sel.cols() {
                    changes.push((r, c, data[0][0].clone()));
                }
            }
        } else {
            for (i, row) in data.iter().enumerate() {
                for (j, v) in row.iter().enumerate() {
                    changes.push((r0 + i, c0 + j, v.clone()));
                }
            }
            let w = data.iter().map(Vec::len).max().unwrap_or(1);
            self.tab_mut().sel = Selection {
                anchor: (r0, c0),
                cursor: (r0 + data.len() - 1, c0 + w.max(1) - 1),
            };
        }
        self.set_cells(changes);
    }

    fn copy(&mut self, ctx: &egui::Context, cmd: Cmd) {
        let rows = self.selected_rows(cmd == Cmd::CopyWithHeader);
        let text = match cmd {
            Cmd::CopyMarkdown => ops::to_markdown(&rows),
            Cmd::CopyHtml => ops::to_html(&rows),
            _ => ops::to_tsv(&rows),
        };
        ctx.copy_text(text.clone());
        let n = rows.iter().map(Vec::len).sum::<usize>();
        self.clip = Some((text, rows));
        self.status = format!("Copied {n} cell(s)");
    }

    // -------------------------------------------------------------- find

    fn matcher(&self) -> Option<Matcher> {
        let f = self.find.as_ref()?;
        if f.query.is_empty() {
            return None;
        }
        if f.regex {
            let mut pat = if f.whole_cell {
                format!("^(?:{})$", f.query)
            } else {
                f.query.clone()
            };
            if !f.case_sensitive {
                pat = format!("(?i){pat}");
            }
            let re = regex::Regex::new(&pat).ok()?;
            return Some(Box::new(move |s: &str| re.is_match(s)));
        }
        let (q, cs, whole) = (f.query.clone(), f.case_sensitive, f.whole_cell);
        let ql = q.to_lowercase();
        Some(Box::new(move |s: &str| match (cs, whole) {
            (true, true) => s == q,
            (true, false) => s.contains(&q),
            (false, true) => s.to_lowercase() == ql,
            (false, false) => s.to_lowercase().contains(&ql),
        }))
    }

    /// Moves the cursor to the next (or previous) matching cell, row by row.
    pub fn find_step(&mut self, forward: bool) {
        let Some(m) = self.matcher() else { return };
        let in_sel = self.find.as_ref().is_some_and(|f| f.in_selection);
        let t = self.tab();
        let (h, w) = (t.doc.rows.len(), t.doc.width().max(1));
        let total = h * w;
        let start = t.sel.cursor.0 * w + t.sel.cursor.1;
        let sel = t.sel;
        for k in 1..=total {
            let i = if forward {
                (start + k) % total
            } else {
                (start + total * 2 - k) % total
            };
            let (r, c) = (i / w, i % w);
            if in_sel && !sel.contains(r, c) {
                continue;
            }
            if m(t.doc.cell(r, c)) {
                let keep_sel = in_sel;
                let tab = self.tab_mut();
                if keep_sel {
                    tab.sel.cursor = (r, c);
                    tab.sel.anchor = sel.anchor;
                } else {
                    tab.sel = Selection::at(r, c);
                }
                self.scroll_to_cursor = true;
                if let Some(f) = &mut self.find {
                    f.message.clear();
                }
                return;
            }
        }
        if let Some(f) = &mut self.find {
            f.message = "No matches".into();
        }
    }

    pub fn replace_all(&mut self) {
        let Some(f) = &self.find else { return };
        if f.query.is_empty() {
            return;
        }
        let pat = if f.regex {
            f.query.clone()
        } else {
            regex::escape(&f.query)
        };
        let pat = if f.whole_cell { format!("^(?:{pat})$") } else { pat };
        let pat = if f.case_sensitive { pat } else { format!("(?i){pat}") };
        let re = match regex::Regex::new(&pat) {
            Ok(r) => r,
            Err(e) => {
                if let Some(f) = &mut self.find {
                    f.message = format!("Invalid regular expression: {e}");
                }
                return;
            }
        };
        let rep = if f.regex {
            f.replace.clone()
        } else {
            f.replace.replace('$', "$$")
        };
        let in_sel = f.in_selection;
        let t = self.tab();
        let mut changes = Vec::new();
        for (r, row) in t.doc.rows.iter().enumerate() {
            for (c, v) in row.iter().enumerate() {
                if in_sel && !t.sel.contains(r, c) {
                    continue;
                }
                let new = re.replace_all(v, rep.as_str());
                if new != *v {
                    changes.push((r, c, new.into_owned()));
                }
            }
        }
        let n = changes.len();
        self.set_cells(changes);
        if let Some(f) = &mut self.find {
            f.message = format!("Replaced in {n} cell(s)");
        }
    }

    // ----------------------------------------------------------- commands

    pub fn run(&mut self, ctx: &egui::Context, cmd: Cmd) {
        if self.editing.is_some() && !matches!(cmd, Cmd::CommandLauncher) {
            self.commit_edit();
        }
        let header = self.tab().doc.header_rows;
        let sel = self.tab().sel;
        let (r0, c0) = (*sel.rows().start(), *sel.cols().start());
        let (nr, nc) = (sel.row_count(), sel.col_count());
        match cmd {
            Cmd::NewFile => self.new_file(),
            Cmd::NewWindow => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).spawn();
                }
            }
            Cmd::OpenFile => self.open_dialog(),
            Cmd::SaveFile => {
                self.save_tab(self.active, false);
            }
            Cmd::SaveFileAs => {
                self.save_tab(self.active, true);
            }
            Cmd::SaveAsCsv | Cmd::SaveAsTsv | Cmd::SaveAsPsv => {
                let ext = match cmd {
                    Cmd::SaveAsCsv => "csv",
                    Cmd::SaveAsTsv => "tsv",
                    _ => "psv",
                };
                self.save_tab_typed(self.active, true, Some(ext));
            }
            Cmd::SaveAsDsv => self.save_as_dsv(self.active),
            Cmd::SaveAll => {
                for i in 0..self.tabs.len() {
                    if self.tabs[i].doc.dirty && !self.save_tab(i, false) {
                        break;
                    }
                }
            }
            Cmd::ReloadFile => self.reload(None),
            Cmd::CloseFile => self.close_tab(self.active, false),
            Cmd::CloseAll => {
                while self.tabs.iter().any(|t| !t.doc.dirty) && self.tabs.len() > 1 {
                    let i = self.tabs.iter().position(|t| !t.doc.dirty).unwrap_or(0);
                    self.close_tab(i, false);
                }
                if let Some(i) = self.tabs.iter().position(|t| t.doc.dirty) {
                    self.close_tab(i, false);
                } else if self.tabs.len() == 1 {
                    self.close_tab(0, false);
                }
            }
            Cmd::CopyFilePath => {
                if let Some(p) = &self.tab().doc.path {
                    ctx.copy_text(p.display().to_string());
                }
            }
            Cmd::ShowInFileSystem => {
                if let Some(p) = self.tab().doc.path.clone() {
                    reveal(&p);
                }
            }
            Cmd::Preferences => self.show_settings = true,
            Cmd::Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),

            Cmd::Undo => {
                if !self.tab_mut().doc.undo() {
                    self.status = "Nothing to undo".into();
                }
            }
            Cmd::Redo => {
                if !self.tab_mut().doc.redo() {
                    self.status = "Nothing to redo".into();
                }
            }
            Cmd::Copy | Cmd::CopyWithHeader | Cmd::CopyMarkdown | Cmd::CopyHtml => self.copy(ctx, cmd),
            Cmd::Cut => {
                self.copy(ctx, Cmd::Copy);
                self.map_selection(|_| String::new());
            }
            // Asks the window for the clipboard; it arrives as a paste
            // event next frame, the same as Ctrl+V.
            Cmd::Paste => ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste),
            Cmd::EditCell => self.start_edit(None),
            Cmd::ClearCells => self.map_selection(|_| String::new()),

            // Inserting keeps the selection on the same data: after an
            // insert before it, the selection moves along with the data.
            Cmd::InsertRowsBefore => {
                if self.change(|r| ops::insert_rows(r, r0, nr)).is_some() {
                    self.shift_selection(nr as isize, 0);
                }
            }
            Cmd::InsertRowsAfter => {
                self.change(|r| ops::insert_rows(r, r0 + nr, nr));
            }
            Cmd::InsertColsBefore => {
                if self.change(|r| ops::insert_columns(r, c0, nc)).is_some() {
                    self.shift_selection(0, nc as isize);
                    self.shift_col_widths(c0, nc);
                }
            }
            Cmd::InsertColsAfter => {
                if self.change(|r| ops::insert_columns(r, c0 + nc, nc)).is_some() {
                    self.shift_col_widths(c0 + nc, nc);
                }
            }
            Cmd::MoveRowsUp if r0 > 0 => {
                self.change(|r| {
                    let end = (r0 + nr).min(r.len());
                    if r0 - 1 < end {
                        r[r0 - 1..end].rotate_left(1);
                    }
                });
                self.shift_selection(-1, 0);
            }
            Cmd::MoveRowsDown => {
                let len = self.tab().doc.rows.len();
                if r0 + nr < len {
                    self.change(|r| r[r0..=r0 + nr].rotate_right(1));
                    self.shift_selection(1, 0);
                }
            }
            Cmd::MoveColsLeft if c0 > 0 => {
                self.change(|rows| {
                    for row in rows.iter_mut() {
                        if row.len() < c0 + nc {
                            row.resize(c0 + nc, String::new());
                        }
                        row[c0 - 1..c0 + nc].rotate_left(1);
                    }
                });
                self.shift_selection(0, -1);
            }
            Cmd::MoveColsRight => {
                self.change(|rows| {
                    for row in rows.iter_mut() {
                        if row.len() < c0 + nc + 1 {
                            row.resize(c0 + nc + 1, String::new());
                        }
                        row[c0..=c0 + nc].rotate_right(1);
                    }
                });
                self.shift_selection(0, 1);
            }
            Cmd::MoveRowsUp | Cmd::MoveColsLeft => {}
            Cmd::DuplicateRows => {
                self.change(|rows| {
                    let end = (r0 + nr).min(rows.len());
                    let copy: Vec<Vec<String>> = rows[r0.min(end)..end].to_vec();
                    rows.splice(end..end, copy);
                });
            }
            Cmd::DuplicateCols => {
                self.change(|rows| {
                    for row in rows.iter_mut() {
                        if row.len() > c0 {
                            let end = (c0 + nc).min(row.len());
                            let copy: Vec<String> = row[c0..end].to_vec();
                            let pad = nc - copy.len();
                            row.splice(
                                end..end,
                                copy.into_iter().chain(std::iter::repeat_n(String::new(), pad)),
                            );
                        }
                    }
                });
            }
            // The cell the selection started from (or, if that one is empty,
            // the outlined cell) fills every other selected cell.
            Cmd::FillSelected => {
                let (from, to) = self.fill_source(|v| !v.is_empty());
                let v = self.tab().doc.cell(from.0, from.1).to_string();
                let changes: Vec<_> = ops::cells_from(from, to)
                    .into_iter()
                    .skip(1)
                    .map(|(r, c)| (r, c, v.clone()))
                    .collect();
                self.status = format!("Filled {} cell(s)", changes.len());
                self.set_cells(changes);
            }
            // Counts up by one from the starting cell's whole number.
            Cmd::FillNumberSeries => {
                let (from, to) = self.fill_source(|v| ops::whole_number(v).is_some());
                match ops::whole_number(self.tab().doc.cell(from.0, from.1)) {
                    Some(n) => {
                        let changes: Vec<_> = ops::cells_from(from, to)
                            .into_iter()
                            .zip(n..)
                            .skip(1)
                            .map(|((r, c), v)| (r, c, v.to_string()))
                            .collect();
                        self.status = format!("Filled {} cell(s) counting from {n}", changes.len());
                        self.set_cells(changes);
                    }
                    None => self.status = "Fill Series needs a whole number in the first selected cell.".into(),
                }
            }
            Cmd::CopyMainCellToSelection => {
                let v = self.tab().doc.cell(sel.cursor.0, sel.cursor.1).to_string();
                self.map_selection(|_| v.clone());
            }
            Cmd::RemoveRows => {
                self.change(|r| ops::remove_rows(r, r0, nr));
                self.tab_mut().sel = Selection::at(r0, sel.cursor.1);
            }
            Cmd::RemoveCols => {
                self.change(|r| ops::remove_columns(r, c0, nc));
                self.tab_mut().sel = Selection::at(sel.cursor.0, c0);
            }
            Cmd::RemoveDuplicateRows => {
                let n = self.change(|r| ops::remove_duplicate_rows(r, header, None));
                self.status = format!("Removed {} duplicate row(s)", n.unwrap_or(0));
            }
            Cmd::RemoveDuplicateRowsBySelectedCols => {
                let cols: Vec<usize> = sel.cols().collect();
                let n = self.change(|r| ops::remove_duplicate_rows(r, header, Some(&cols)));
                self.status = format!("Removed {} duplicate row(s)", n.unwrap_or(0));
            }
            Cmd::RemoveEmptyRows => {
                let n = self.change(|r| ops::remove_empty_rows(r, header));
                self.status = format!("Removed {} empty row(s)", n.unwrap_or(0));
            }
            Cmd::RemoveEmptyCols => {
                let n = self.change(ops::remove_empty_columns);
                self.status = format!("Removed {} empty column(s)", n.unwrap_or(0));
            }
            Cmd::SortColAsc | Cmd::SortColDesc => self.sort_column(sel.cursor.1, cmd == Cmd::SortColDesc),
            Cmd::SortRowAsc | Cmd::SortRowDesc => {
                let (row, cs, hc) = (
                    sel.cursor.0,
                    self.settings.case_sensitive_sort,
                    self.tab().doc.header_cols,
                );
                self.change(|r| ops::sort_by_row(r, row, cmd == Cmd::SortRowDesc, hc, cs));
            }
            Cmd::TransposeTable => {
                self.change(|r| *r = ops::transpose(r));
                self.tab_mut().sel = Selection::at(sel.cursor.1, sel.cursor.0);
            }
            Cmd::UpperCase => self.map_selection(|s| ops::apply_case(s, CaseOp::Upper)),
            Cmd::LowerCase => self.map_selection(|s| ops::apply_case(s, CaseOp::Lower)),
            Cmd::TitleCase => self.map_selection(|s| ops::apply_case(s, CaseOp::Title)),
            Cmd::UpperCamelCase => self.map_selection(|s| ops::apply_case(s, CaseOp::UpperCamel)),
            Cmd::LowerCamelCase => self.map_selection(|s| ops::apply_case(s, CaseOp::LowerCamel)),
            Cmd::UpperSnakeCase => self.map_selection(|s| ops::apply_case(s, CaseOp::UpperSnake)),
            Cmd::LowerSnakeCase => self.map_selection(|s| ops::apply_case(s, CaseOp::LowerSnake)),
            Cmd::Acronym => self.map_selection(|s| ops::apply_case(s, CaseOp::Acronym)),
            Cmd::TrimCells => self.map_selection(|s| s.trim().to_string()),
            Cmd::FillSeries => {
                self.prompt = Some(Prompt {
                    kind: PromptKind::FillSeries,
                    input: "1 1".into(),
                    focus: true,
                });
            }
            Cmd::FillUuid => {
                let t = self.tab();
                let changes = t
                    .sel
                    .rows()
                    .flat_map(|r| t.sel.cols().map(move |c| (r, c, ops::uuid_v4())))
                    .collect();
                self.set_cells(changes);
            }

            Cmd::SelectRows => {
                let w = self.tab().doc.width().max(1);
                self.tab_mut().sel = Selection {
                    anchor: (sel.anchor.0, 0),
                    cursor: (sel.cursor.0, w - 1),
                };
            }
            Cmd::SelectCols => {
                let h = self.tab().doc.rows.len().max(1);
                self.tab_mut().sel = Selection {
                    anchor: (0, sel.anchor.1),
                    cursor: (h - 1, sel.cursor.1),
                };
            }
            Cmd::SelectAll => {
                let (h, w) = (self.tab().doc.rows.len().max(1), self.tab().doc.width().max(1));
                self.tab_mut().sel = Selection {
                    anchor: (0, 0),
                    cursor: (h - 1, w - 1),
                };
            }

            Cmd::Find | Cmd::Replace => {
                let f = self.find.get_or_insert_with(FindState::default);
                f.show_replace = cmd == Cmd::Replace;
                f.focus = true;
                // Several selected cells: search within them.
                f.in_selection = nr * nc > 1;
            }
            Cmd::FindNext => self.find_step(true),
            Cmd::FindPrevious => self.find_step(false),
            Cmd::ReplaceAll => self.replace_all(),

            Cmd::SetHeaderRowsToSelected => self.tab_mut().doc.header_rows = *sel.rows().end() + 1,
            // Every row from the top through the selection becomes a header
            // row and stays in view while scrolling.
            Cmd::FreezeRowsAsHeader => {
                let n = *sel.rows().end() + 1;
                self.tab_mut().doc.header_rows = n;
                self.settings.freeze_header = true;
                self.status = format!("Froze {n} row(s) as header");
            }
            Cmd::RemoveHeaderRows => self.tab_mut().doc.header_rows = 0,
            Cmd::ToggleFreezeHeader => self.settings.freeze_header ^= true,
            Cmd::ToggleColumnLetters => self.settings.columns_as_letters ^= true,
            Cmd::ToggleShadeRows => self.settings.shade_alternate_rows ^= true,
            Cmd::ToggleEditorPane => self.settings.show_editor_pane ^= true,
            Cmd::ToggleFileMetadata => self.settings.show_file_metadata ^= true,
            Cmd::ToggleFolders => self.settings.show_folders ^= true,
            Cmd::OpenFolder => {
                if let Some(d) = rfd::FileDialog::new().pick_folder() {
                    self.add_folder(&d);
                }
            }
            Cmd::AddFileFolder => {
                if let Some(d) = self
                    .tab()
                    .doc
                    .path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(Path::to_path_buf)
                {
                    self.add_folder(&d);
                } else {
                    self.status = "Save the file first.".into();
                }
            }
            Cmd::ToggleTheme => self.settings.dark_theme ^= true,
            Cmd::ZoomIn => self.settings.text_size = (self.settings.text_size + 1.0).min(40.0),
            Cmd::ZoomOut => self.settings.text_size = (self.settings.text_size - 1.0).max(8.0),
            Cmd::ZoomReset => self.settings.text_size = Settings::default().text_size,
            Cmd::NextTab => self.active = (self.active + 1) % self.tabs.len(),
            Cmd::PreviousTab => self.active = (self.active + self.tabs.len() - 1) % self.tabs.len(),

            Cmd::CommandLauncher => {
                self.launcher = Some(Launcher {
                    query: String::new(),
                    selected: 0,
                    focus: true,
                })
            }
            Cmd::GoToCell => {
                self.prompt = Some(Prompt {
                    kind: PromptKind::GoToCell,
                    input: String::new(),
                    focus: true,
                });
            }
            Cmd::Statistics => {
                let t = self.tab();
                let h = t.doc.header_rows;
                let cols = t
                    .sel
                    .cols()
                    .map(|c| {
                        let name = if h > 0 {
                            t.doc.cell(h - 1, c).to_string()
                        } else {
                            ops::column_letters(c)
                        };
                        let s = ops::stats(t.doc.rows.iter().skip(h).map(|r| r.get(c).map_or("", String::as_str)));
                        (name, s)
                    })
                    .collect();
                self.analysis = Some(Analysis::Statistics(cols));
            }
            Cmd::UniqueValues => {
                let t = self.tab();
                let (h, c) = (t.doc.header_rows, sel.cursor.1);
                let column = if h > 0 {
                    t.doc.cell(h - 1, c).to_string()
                } else {
                    ops::column_letters(c)
                };
                let values = ops::unique_values(t.doc.rows.iter().skip(h).map(|r| r.get(c).map_or("", String::as_str)));
                let total = t.doc.rows.len().saturating_sub(h);
                self.analysis = Some(Analysis::Unique { column, values, total });
            }

            Cmd::CheckForUpdates => {
                self.show_settings = true;
                self.update.start(ctx, true);
            }
            Cmd::ViewReleases => update::open_page(&format!("https://github.com/{}/releases", update::REPO)),
            Cmd::About => self.show_about = true,
        }
        if !matches!(cmd, Cmd::CommandLauncher | Cmd::Find | Cmd::Replace) {
            self.scroll_to_cursor = true;
        }
    }

    /// Inserting `n` columns at `at` moves the widths of the columns after
    /// it along with them; the new columns get the default width.
    fn shift_col_widths(&mut self, at: usize, n: usize) {
        let default_w = self.settings.default_column_width;
        let w = &mut self.tab_mut().doc.col_widths;
        if w.len() > at {
            w.splice(at..at, std::iter::repeat_n(default_w, n));
        }
    }

    fn shift_selection(&mut self, dr: isize, dc: isize) {
        let s = &mut self.tab_mut().sel;
        let mv = |(r, c): (usize, usize)| (r.saturating_add_signed(dr), c.saturating_add_signed(dc));
        s.anchor = mv(s.anchor);
        s.cursor = mv(s.cursor);
    }

    pub fn sort_column(&mut self, col: usize, descending: bool) {
        let (h, cs) = (self.tab().doc.header_rows, self.settings.case_sensitive_sort);
        self.change(|r| ops::sort_by_column(r, col, descending, h, cs));
        self.tab_mut().last_sort = Some((col, !descending));
    }

    pub fn reload(&mut self, params: Option<(crate::csv::Dialect, String)>) {
        let t = self.tab();
        let Some(path) = t.doc.path.clone() else { return };
        let (dialect, enc) = match params {
            Some((d, e)) => (Some(d), Some(e)),
            None => (Some(t.doc.dialect.clone()), Some(t.doc.encoding.clone())),
        };
        match Document::open(&path, dialect, enc.as_deref(), t.doc.header_rows) {
            Ok(mut doc) => {
                doc.col_widths = std::mem::take(&mut self.tab_mut().doc.col_widths);
                self.tab_mut().doc = doc;
                self.status = format!("Reloaded {}", path.display());
            }
            Err(e) => self.status = e,
        }
    }

    // ----------------------------------------------------------- editing

    /// Starts editing the cursor cell, with `initial` replacing its text
    /// (typing over a cell) or keeping it (F2).
    pub fn start_edit(&mut self, initial: Option<String>) {
        if self.tab().doc.read_only {
            self.status = "This file is read-only.".into();
            return;
        }
        let (r, c) = self.tab().sel.cursor;
        let arrows_move = initial.is_some();
        let text = initial.unwrap_or_else(|| self.tab().doc.cell(r, c).to_string());
        self.editing = Some(Editing {
            r,
            c,
            text,
            focus: true,
            arrows_move,
            armed: false,
        });
    }

    pub fn commit_edit(&mut self) {
        if let Some(e) = self.editing.take() {
            let t = self.tab();
            let sel = t.sel;
            // Typing into a multi-cell selection fills all of it.
            let changes = if sel.contains(e.r, e.c) && sel.row_count() * sel.col_count() > 1 && sel.cursor == (e.r, e.c)
            {
                sel.rows()
                    .flat_map(|r| sel.cols().map(move |c| (r, c)))
                    .map(|(r, c)| (r, c, e.text.clone()))
                    .collect()
            } else {
                vec![(e.r, e.c, e.text)]
            };
            self.set_cells(changes);
        }
    }

    pub fn fill_series(&mut self, spec: &str) {
        let sel = self.tab().sel;
        let cells: Vec<(usize, usize)> = if sel.col_count() == 1 || sel.row_count() > 1 {
            sel.cols().flat_map(|c| sel.rows().map(move |r| (r, c))).collect()
        } else {
            sel.rows().flat_map(|r| sel.cols().map(move |c| (r, c))).collect()
        };
        let per = if sel.row_count() > 1 {
            sel.row_count()
        } else {
            cells.len()
        };
        let values = ops::series(spec, per);
        let changes = cells
            .iter()
            .enumerate()
            .map(|(i, &(r, c))| (r, c, values[i % per].clone()))
            .collect();
        self.set_cells(changes);
    }

    /// Parses "B12", "12", "12,3" or "12 B" into a cell.
    pub fn go_to(&mut self, text: &str) {
        let t = text.trim().to_ascii_uppercase();
        let letters: String = t.chars().take_while(char::is_ascii_alphabetic).collect();
        let parsed = if !letters.is_empty() {
            let col = letters.bytes().fold(0usize, |a, b| a * 26 + (b - b'A' + 1) as usize) - 1;
            t[letters.len()..]
                .trim()
                .parse::<usize>()
                .ok()
                .map(|r| (r.saturating_sub(1), col))
        } else {
            let nums: Vec<usize> = t
                .split(|c: char| !c.is_ascii_digit())
                .filter_map(|p| p.parse().ok())
                .collect();
            match nums[..] {
                [r] => Some((r.saturating_sub(1), self.tab().sel.cursor.1)),
                [r, c, ..] => Some((r.saturating_sub(1), c.saturating_sub(1))),
                _ => None,
            }
        };
        match parsed {
            Some((r, c)) => {
                self.tab_mut().sel = Selection::at(r, c);
                self.scroll_to_cursor = true;
            }
            None => self.status = format!("Not a cell: {text}"),
        }
    }

    /// When the window regains focus: reloads files changed by another
    /// program, unless they have unsaved edits (then it says so).
    pub fn check_external_changes(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.focused);
        let regained = focused && !self.window_focused;
        self.window_focused = focused;
        if !regained {
            return;
        }
        for i in 0..self.tabs.len() {
            if !self.tabs[i].doc.changed_on_disk() {
                continue;
            }
            let t = &mut self.tabs[i];
            if t.doc.dirty {
                self.status = format!(
                    "{} changed on disk. Save to overwrite it, or use Reload File to discard your edits.",
                    t.doc.title()
                );
                t.doc.disk_mtime = t
                    .doc
                    .path
                    .as_ref()
                    .and_then(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
            } else {
                let active = self.active;
                self.active = i;
                self.reload(None);
                self.tabs[i].doc.clear_history();
                self.active = active;
            }
        }
    }

    // ------------------------------------------------------------ updates

    pub fn poll_updates(&mut self, ctx: &egui::Context) {
        if self.settings.check_for_updates && !cfg!(test) {
            self.update.start_if_due(ctx, self.persisted.last_update_check);
        }
        if let Some(result) = self.update.poll()
            && let Ok(v) = result
        {
            self.persisted.last_update_check = update::now_secs();
            self.persisted.update_available =
                update::is_newer(&v, update::current_version()).then(|| (v.clone(), update::release_page(&v)));
            self.persisted.save();
        }
    }
}

/// Opens the file manager with `path` selected.
pub fn reveal(path: &Path) {
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer")
        .arg(format!("/select,{}", path.display()))
        .spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    if let Some(dir) = path.parent() {
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_a_whole_column_and_pastes_it_into_another() {
        let mut app = App::new(Vec::new());
        let cells = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        app.tab_mut().doc.rows = vec![
            cells(&["name", "id", "x"]),
            cells(&["Smith, John", "1", ""]),
            cells(&["Doe\tJane", "2", ""]),
        ];
        let ctx = egui::Context::default();
        app.tab_mut().sel = Selection {
            anchor: (0, 0),
            cursor: (2, 0),
        };
        app.copy(&ctx, Cmd::Copy);
        let text = app.clip.as_ref().unwrap().0.clone();
        app.tab_mut().sel = Selection {
            anchor: (0, 2),
            cursor: (2, 2),
        };
        app.paste_text(&text);
        let col: Vec<_> = app.tab().doc.rows.iter().map(|r| r[2].clone()).collect();
        assert_eq!(col, ["name", "Smith, John", "Doe\tJane"]);
    }

    #[test]
    fn freezes_the_rows_through_the_selection_as_header() {
        let mut app = App::new(Vec::new());
        app.tab_mut().doc.rows = (0..10).map(|i| vec![i.to_string()]).collect();
        app.settings.freeze_header = false;
        // Selected upwards from row 3 to row 2: rows 0..=2 become headers.
        app.tab_mut().sel = Selection {
            anchor: (2, 0),
            cursor: (1, 0),
        };
        app.run(&egui::Context::default(), Cmd::FreezeRowsAsHeader);
        assert_eq!(app.tab().doc.header_rows, 3);
        assert!(app.settings.freeze_header);
        app.run(&egui::Context::default(), Cmd::RemoveHeaderRows);
        assert_eq!(app.tab().doc.header_rows, 0);
    }

    #[test]
    fn fills_selected_cells_and_number_series() {
        let mut app = App::new(Vec::new());
        app.tab_mut().doc.header_rows = 1;
        app.tab_mut().doc.rows = vec![vec!["n".into()], vec!["7".into()], vec![], vec![], vec![]];
        let ctx = egui::Context::default();
        // Started on 7 and dragged down: 7, 8, 9, 10.
        app.tab_mut().sel = Selection {
            anchor: (1, 0),
            cursor: (4, 0),
        };
        app.run(&ctx, Cmd::FillNumberSeries);
        let col = |app: &App| app.tab().doc.rows.iter().map(|r| r[0].clone()).collect::<Vec<_>>();
        assert_eq!(col(&app), ["n", "7", "8", "9", "10"]);
        // The whole column (from its label) skips the header.
        app.tab_mut().sel = Selection {
            anchor: (0, 0),
            cursor: (4, 0),
        };
        app.run(&ctx, Cmd::FillSelected);
        assert_eq!(col(&app), ["n", "7", "7", "7", "7"]);
        // Not a whole number: nothing changes.
        app.tab_mut().doc.rows[1][0] = "x1".into();
        app.tab_mut().sel = Selection {
            anchor: (1, 0),
            cursor: (2, 0),
        };
        app.run(&ctx, Cmd::FillNumberSeries);
        assert_eq!(col(&app), ["n", "x1", "7", "7", "7"]);
    }
}
