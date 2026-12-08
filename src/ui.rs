//! The window: menus (built from the command registry), tabs, panes,
//! dialogs, the command launcher, and keyboard shortcut dispatch.

use egui::{Key, Ui};

use crate::app::{Analysis, App, FindState, PromptKind};
use crate::commands::{self, COMMANDS, Cmd};
use crate::csv::{self, LineEnding, NewlinePolicy, Standard};
use crate::ops;
use crate::update;

pub const APP_NAME: &str = "superfastcsv";

impl App {
    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.apply_visuals(&ctx);
        self.poll_updates(&ctx);
        self.handle_close(&ctx);
        self.check_external_changes(&ctx);

        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            self.open_path(f.path());
        }

        let mut cmds = Vec::new();
        let modal = self.prompt.is_some() || self.launcher.is_some();
        let text_focused = ctx.memory(|m| m.focused().is_some());
        if !modal {
            self.dispatch_shortcuts(&ctx, text_focused, &mut cmds);
        }

        egui::Panel::top("menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| self.menu_bar(ui, &mut cmds));
        });
        egui::Panel::top("tabs").show(ui, |ui| self.tab_bar(ui));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        if self.find.is_some() {
            egui::Panel::bottom("find").show(ui, |ui| self.find_bar(ui));
        }
        if self.settings.show_editor_pane {
            egui::Panel::bottom("editor_pane")
                .resizable(true)
                .default_size(90.0)
                .show(ui, |ui| self.editor_pane(ui));
        }
        if self.settings.show_file_metadata {
            egui::Panel::right("metadata")
                .resizable(true)
                .default_size(280.0)
                .max_size(520.0)
                .show(ui, |ui| self.metadata_pane(ui));
        }
        if self.settings.show_folders {
            egui::Panel::left("folders")
                .resizable(true)
                .default_size(230.0)
                .show(ui, |ui| self.folder_pane(ui));
        }
        self.grid(ui);

        // The table has the keyboard unless a text field does.
        let text_focused = ctx.memory(|m| m.focused().is_some());
        if !modal && !text_focused && self.editing.is_none() {
            self.grid_keys(&ctx);
        }
        self.editing_keys(&ctx);

        self.dialogs(&ctx, &mut cmds);
        for c in cmds {
            self.run(&ctx, c);
        }
        let t = self.tab();
        let title = format!("{}{} - {APP_NAME}", if t.doc.dirty { "• " } else { "" }, t.doc.title());
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        self.frames += 1;
        screenshot_hook(&ctx, self.frames);
        if self.settings != self.settings_saved {
            self.settings.save();
            self.settings_saved = self.settings.clone();
        }
    }

    fn apply_visuals(&mut self, ctx: &egui::Context) {
        let want = (self.settings.dark_theme, self.settings.text_size);
        if self.applied_visuals != Some(want) {
            ctx.set_visuals(if want.0 {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            });
            // Scroll bars take their own space and are always drawn, rather
            // than floating over the table only while hovered.
            ctx.all_styles_mut(|s| s.spacing.scroll = egui::style::ScrollStyle::solid());
            self.applied_visuals = Some(want);
        }
    }

    fn handle_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && self.any_unsaved() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.prompt = Some(crate::app::Prompt {
                kind: PromptKind::ExitUnsaved,
                input: String::new(),
                focus: false,
            });
        }
    }

    fn dispatch_shortcuts(&mut self, ctx: &egui::Context, text_focused: bool, cmds: &mut Vec<Cmd>) {
        // While a text field has focus only commands with Ctrl/Alt that
        // text fields don't use themselves are taken.
        let usable = |cmd: Cmd, k: commands::Shortcut| {
            !text_focused
                || (k.ctrl || k.alt || matches!(k.key, Key::F3))
                    && !matches!(
                        cmd,
                        Cmd::Undo | Cmd::Redo | Cmd::SelectAll | Cmd::ClearCells | Cmd::EditCell
                    )
        };
        if let Some(first) = self.pending_chord {
            let mut hit = None;
            for (cmd, keys) in &self.bindings {
                if keys.first == first
                    && let Some(then) = keys.then
                    && ctx.input_mut(|i| i.consume_shortcut(&then.to_egui()))
                {
                    hit = Some(*cmd);
                    break;
                }
            }
            if let Some(c) = hit {
                cmds.push(c);
                self.pending_chord = None;
            } else if ctx.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
            }) {
                self.pending_chord = None;
                self.status = "Unknown key combination".into();
            }
            return;
        }
        for (cmd, keys) in self.bindings.clone() {
            if !usable(cmd, keys.first) {
                continue;
            }
            if keys.then.is_some() {
                if ctx.input_mut(|i| i.consume_shortcut(&keys.first.to_egui())) {
                    self.pending_chord = Some(keys.first);
                    self.status = format!("{} was pressed. Waiting for the second key…", keys.first.label());
                    return;
                }
            } else if ctx.input_mut(|i| i.consume_shortcut(&keys.first.to_egui())) {
                cmds.push(cmd);
            }
        }
    }

    fn editing_keys(&mut self, ctx: &egui::Context) {
        if self.editing.is_none() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::F2))
            && let Some(e) = &mut self.editing
        {
            e.arrows_move = !e.arrows_move;
        }
        let arrows_move = self.editing.as_ref().is_some_and(|e| e.arrows_move);
        // Taken before the text field sees them, so they don't move its cursor.
        let arrow = if arrows_move {
            ctx.input_mut(|i| {
                [
                    (Key::ArrowUp, (-1, 0)),
                    (Key::ArrowDown, (1, 0)),
                    (Key::ArrowLeft, (0, -1)),
                    (Key::ArrowRight, (0, 1)),
                ]
                .into_iter()
                .find(|&(k, _)| i.consume_key(egui::Modifiers::NONE, k))
                .map(|(_, d)| d)
            })
        } else {
            None
        };
        let (enter, tab, esc, shift) = ctx.input(|i| {
            (
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::Tab),
                i.key_pressed(Key::Escape),
                i.modifiers.shift,
            )
        });
        if esc {
            self.editing = None;
        } else if enter || tab || arrow.is_some() {
            self.commit_edit();
            let s = &mut self.tab_mut().sel;
            let (r, c) = s.cursor;
            let (dr, dc): (isize, isize) = match (arrow, enter, shift) {
                (Some(d), ..) => d,
                (None, true, false) => (1, 0),
                (None, true, true) => (-1, 0),
                (None, false, false) => (0, 1),
                (None, false, true) => (0, -1),
            };
            let next = (r.saturating_add_signed(dr), c.saturating_add_signed(dc));
            *s = crate::app::Selection::at(next.0, next.1);
            self.scroll_to_cursor = true;
            ctx.memory_mut(|m| m.surrender_focus(egui::Id::NULL));
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
    }

    // ------------------------------------------------------------- menus

    fn menu_bar(&mut self, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
        for top in [
            "File",
            "Edit",
            "Data",
            "Selection",
            "Find",
            "View",
            "Tools",
            "Go To",
            "Preferences",
            "Help",
        ] {
            ui.menu_button(top, |ui| {
                if top == "File"
                    && let Some((v, url)) = self.persisted.update_available.clone()
                {
                    if update::is_newer(&v, update::current_version())
                        && ui.button(format!("Update Available (v{v})…")).clicked()
                    {
                        update::open_page(&url);
                        ui.close();
                    }
                    ui.separator();
                }
                self.menu_level(ui, top, cmds);
                if top == "File" {
                    self.recent_menu(ui);
                }
            });
        }
    }

    /// Items whose menu path is exactly `path`, then submenus under it, in
    /// registry order.
    fn menu_level(&mut self, ui: &mut Ui, path: &str, cmds: &mut Vec<Cmd>) {
        let mut subs: Vec<&str> = Vec::new();
        for c in COMMANDS {
            if c.menu == path {
                let checked = self.is_checked(c.cmd);
                let label = match checked {
                    Some(true) => format!("✔ {}", c.name),
                    Some(false) => format!("    {}", c.name),
                    None => c.name.to_string(),
                };
                let sc = match c.cmd {
                    Cmd::Copy => "Ctrl+C".to_string(),
                    Cmd::Cut => "Ctrl+X".to_string(),
                    Cmd::Paste => "Ctrl+V".to_string(),
                    _ => commands::shortcut_label(c.cmd),
                };
                if ui.add(egui::Button::new(label).shortcut_text(sc)).clicked() {
                    cmds.push(c.cmd);
                    ui.close();
                }
            } else if let Some(rest) = c.menu.strip_prefix(path).and_then(|r| r.strip_prefix('/')) {
                let name = rest.split('/').next().unwrap_or(rest);
                let full = &c.menu[..path.len() + 1 + name.len()];
                if !subs.contains(&full) {
                    subs.push(full);
                }
            }
        }
        for sub in subs {
            let name = sub.rsplit('/').next().unwrap_or(sub);
            ui.menu_button(name, |ui| self.menu_level(ui, sub, cmds));
        }
    }

    fn is_checked(&self, cmd: Cmd) -> Option<bool> {
        let s = &self.settings;
        Some(match cmd {
            Cmd::ToggleFreezeHeader => s.freeze_header,
            Cmd::ToggleColumnLetters => s.columns_as_letters,
            Cmd::ToggleShadeRows => s.shade_alternate_rows,
            Cmd::ToggleEditorPane => s.show_editor_pane,
            Cmd::ToggleFileMetadata => s.show_file_metadata,
            Cmd::ToggleFolders => s.show_folders,
            Cmd::ToggleTheme => s.dark_theme,
            _ => return None,
        })
    }

    fn recent_menu(&mut self, ui: &mut Ui) {
        ui.separator();
        ui.menu_button("Open Recent File", |ui| {
            if self.persisted.recent_files.is_empty() {
                ui.label("No recent files");
            }
            let mut open = None;
            for (i, f) in self.persisted.recent_files.iter().enumerate() {
                if ui.button(format!("{}: {f}", i + 1)).clicked() {
                    open = Some(f.clone());
                    ui.close();
                }
            }
            if !self.persisted.recent_files.is_empty() {
                ui.separator();
                if ui.button("Clear Recent Files").clicked() {
                    self.persisted.recent_files.clear();
                    self.persisted.save();
                    ui.close();
                }
            }
            if let Some(f) = open {
                self.open_path(std::path::Path::new(&f));
            }
        });
    }

    // ------------------------------------------------------------- panes

    fn tab_bar(&mut self, ui: &mut Ui) {
        let mut close = None;
        ui.horizontal(|ui| {
            if folder_toggle(ui, self.settings.show_folders).clicked() {
                self.settings.show_folders ^= true;
            }
            ui.separator();
            self.tab_list(ui, &mut close);
        });
        if let Some(i) = close {
            self.close_tab(i, false);
        }
    }

    fn tab_list(&mut self, ui: &mut Ui, close: &mut Option<usize>) {
        egui::ScrollArea::horizontal().show(ui, |ui| {
            ui.horizontal(|ui| {
                for (i, t) in self.tabs.iter().enumerate() {
                    let label = format!("{}{}", if t.doc.dirty { "• " } else { "" }, t.doc.title());
                    let r = ui.selectable_label(i == self.active, label);
                    let r = match &t.doc.path {
                        Some(p) => r.on_hover_text(p.display().to_string()),
                        None => r,
                    };
                    if r.clicked() {
                        self.active = i;
                        self.editing = None;
                    }
                    if r.middle_clicked() {
                        *close = Some(i);
                    }
                    if ui.small_button("×").clicked() {
                        *close = Some(i);
                    }
                    ui.separator();
                }
            });
        });
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        // File parameters are laid out first (on the right) so a long status
        // message truncates into the space that's left instead of overlapping.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let t = self.tab();
            ui.label(if t.doc.read_only { "Read-only" } else { "Editable" });
            ui.separator();
            ui.label(match t.doc.dialect.line_ending {
                LineEnding::CrLf => "CRLF",
                LineEnding::Lf => "LF",
            });
            ui.separator();
            ui.label(&t.doc.encoding);
            ui.separator();
            ui.label(t.doc.dialect.standard.name());
            ui.separator();
            ui.label(format!("Delimiter: {}", csv::delimiter_name(&t.doc.dialect.delimiter)));
            ui.separator();
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                self.status_left(ui)
            });
        });
    }

    fn status_left(&self, ui: &mut Ui) {
        {
            let t = self.tab();
            let (r, c) = t.sel.cursor;
            let cell = if self.settings.columns_as_letters {
                format!("{}{}", ops::column_letters(c), r + 1)
            } else {
                format!("R{} C{}", r + 1, c + 1)
            };
            ui.label(cell);
            ui.separator();
            ui.label(format!("{} rows × {} cols", t.doc.rows.len(), t.doc.width()));
            ui.separator();
            // Selection size, the main cell's length, and the
            // sum and mean of the selected numbers.
            let n = t.sel.row_count() * t.sel.col_count();
            ui.label(if n == 1 {
                "Selected: 1 cell".to_string()
            } else {
                format!("Selected: {n} cells")
            });
            ui.label(format!("Cell length: {}", t.doc.cell(r, c).chars().count()));
            if n > 1 {
                let mut vals = Vec::new();
                for rr in t.sel.rows().take(100_000) {
                    for cc in t.sel.cols() {
                        vals.push(t.doc.cell(rr, cc));
                    }
                }
                let s = ops::stats(vals.into_iter());
                if s.numeric > 0 {
                    ui.label(format!("Sum: {}  Mean: {}", ops::fmt_num(s.sum), ops::fmt_num(s.mean)));
                }
            }
            if !self.status.is_empty() {
                ui.separator();
                ui.add(egui::Label::new(&self.status).truncate());
            }
        }
    }

    fn find_bar(&mut self, ui: &mut Ui) {
        let mut close = false;
        let mut action = None;
        if let Some(f) = &mut self.find {
            ui.horizontal(|ui| {
                ui.label("Find");
                let r = ui.add(egui::TextEdit::singleline(&mut f.query).desired_width(220.0));
                if std::mem::take(&mut f.focus) {
                    r.request_focus();
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    action = Some(if ui.input(|i| i.modifiers.shift) { 2 } else { 1 });
                    r.request_focus();
                }
                if ui.button("Next").clicked() {
                    action = Some(1);
                }
                if ui.button("Previous").clicked() {
                    action = Some(2);
                }
                ui.checkbox(&mut f.case_sensitive, "Aa").on_hover_text("Case sensitive");
                ui.checkbox(&mut f.regex, ".*").on_hover_text("Regular expression");
                ui.checkbox(&mut f.whole_cell, "Whole cell");
                ui.checkbox(&mut f.in_selection, "In selection");
                ui.checkbox(&mut f.show_replace, "Replace");
                ui.label(&f.message);
                if ui.button("×").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    close = true;
                }
            });
            if f.show_replace {
                ui.horizontal(|ui| {
                    ui.label("With");
                    ui.add(egui::TextEdit::singleline(&mut f.replace).desired_width(220.0));
                    if ui.button("Replace All").clicked() {
                        action = Some(3);
                    }
                });
            }
        }
        match action {
            Some(1) => self.find_step(true),
            Some(2) => self.find_step(false),
            Some(3) => self.replace_all(),
            _ => {}
        }
        if close {
            self.find = None;
        }
    }

    fn editor_pane(&mut self, ui: &mut Ui) {
        let (r, c) = self.tab().sel.cursor;
        let mut text = self.tab().doc.cell(r, c).to_string();
        ui.label(format!("Cell R{} C{}", r + 1, c + 1));
        let resp = ui.add_sized(
            ui.available_size(),
            egui::TextEdit::multiline(&mut text).font(egui::TextStyle::Monospace),
        );
        if resp.changed() {
            self.set_cells(vec![(r, c, text)]);
        }
    }

    fn metadata_pane(&mut self, ui: &mut Ui) {
        ui.heading("File Metadata");
        let t = &self.tabs[self.active];
        let path = t.doc.path.clone();
        ui.add(egui::Label::new(path.as_ref().map_or("(not saved)".into(), |p| p.display().to_string())).wrap());
        egui::Grid::new("meta").num_columns(2).show(ui, |ui| {
            if let Some(p) = &path {
                ui.label("Size");
                ui.label(std::fs::metadata(p).map_or("?".into(), |m| fmt_bytes(m.len())));
                ui.end_row();
            }
            ui.label("Rows × columns");
            ui.label(format!("{} × {}", t.doc.rows.len(), t.doc.width()));
            ui.end_row();
        });
        ui.separator();
        ui.strong("Parameters (load and save)");
        let id = ui.scope_id().with(("meta_delim", self.active));
        let mut delim: String = ui
            .memory(|m| m.data.get_temp(id))
            .unwrap_or_else(|| self.tab().doc.dialect.delimiter_label());
        let tab = &mut self.tabs[self.active];
        let mut reload = false;
        egui::Grid::new("params").num_columns(2).show(ui, |ui| {
            ui.label("Delimiter");
            if ui
                .add(egui::TextEdit::singleline(&mut delim).desired_width(80.0))
                .changed()
                && let Some(d) = csv::parse_delimiter(&delim)
                && !d.is_empty()
            {
                tab.doc.dialect.delimiter = d;
            }
            ui.end_row();
            ui.label("Standard");
            egui::ComboBox::from_id_salt("std")
                .selected_text(tab.doc.dialect.standard.name())
                .show_ui(ui, |ui| {
                    for s in Standard::ALL {
                        ui.selectable_value(&mut tab.doc.dialect.standard, s, s.name());
                    }
                });
            ui.end_row();
            ui.label("Encoding");
            egui::ComboBox::from_id_salt("enc")
                .selected_text(tab.doc.encoding.clone())
                .show_ui(ui, |ui| {
                    for e in csv::ENCODINGS {
                        ui.selectable_value(&mut tab.doc.encoding, e.to_string(), *e);
                    }
                });
            ui.end_row();
            ui.label("Line ending");
            egui::ComboBox::from_id_salt("le")
                .selected_text(tab.doc.dialect.line_ending.name())
                .show_ui(ui, |ui| {
                    for l in [LineEnding::CrLf, LineEnding::Lf] {
                        ui.selectable_value(&mut tab.doc.dialect.line_ending, l, l.name());
                    }
                });
            ui.end_row();
            ui.label("Header rows");
            ui.add(egui::DragValue::new(&mut tab.doc.header_rows).range(0..=1000));
            ui.end_row();
        });
        ui.checkbox(
            &mut tab.doc.dialect.trailing_delimiters,
            "Save with trailing delimiters",
        );
        ui.checkbox(&mut tab.doc.read_only, "Read-only");
        ui.horizontal(|ui| {
            if ui
                .add_enabled(path.is_some(), egui::Button::new("Reload File"))
                .on_hover_text("Read the file again with these parameters")
                .clicked()
            {
                reload = true;
            }
        });
        ui.memory_mut(|m| m.data.insert_temp(id, delim));
        if reload {
            let p = (self.tab().doc.dialect.clone(), self.tab().doc.encoding.clone());
            self.reload(Some(p));
        }
    }

    // ----------------------------------------------------------- dialogs

    fn dialogs(&mut self, ctx: &egui::Context, cmds: &mut Vec<Cmd>) {
        self.launcher_dialog(ctx, cmds);
        self.prompt_dialog(ctx);
        self.update_notice(ctx);

        if self.show_settings {
            let mut open = true;
            egui::Window::new("Preferences")
                .open(&mut open)
                .resizable(true)
                .show(ctx, |ui| self.settings_ui(ui));
            self.show_settings = open;
        }
        if self.show_about {
            let mut open = true;
            egui::Window::new("About superfastcsv")
                .open(&mut open)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.heading(format!("superfastcsv {}", update::current_version()));
                    ui.label("A fast CSV editor written in pure Rust.");
                    ui.hyperlink_to("Source and releases", format!("https://github.com/{}", update::REPO));
                    ui.label("MIT License");
                });
            self.show_about = open;
        }
        if let Some(a) = &self.analysis {
            let mut open = true;
            let title = match a {
                Analysis::Statistics(_) => "Statistics",
                Analysis::Unique { .. } => "Unique Values",
            };
            egui::Window::new(title)
                .open(&mut open)
                .resizable(true)
                .default_width(520.0)
                .show(ctx, |ui| match a {
                    Analysis::Statistics(cols) => {
                        egui::ScrollArea::both().show(ui, |ui| {
                            egui::Grid::new("stats").striped(true).show(ui, |ui| {
                                for h in [
                                    "Column",
                                    "Count",
                                    "Numbers",
                                    "Empty",
                                    "Sum",
                                    "Mean",
                                    "Median",
                                    "Std dev",
                                    "Min",
                                    "Max",
                                    "Len min–max",
                                ] {
                                    ui.strong(h);
                                }
                                ui.end_row();
                                for (name, s) in cols {
                                    ui.label(name);
                                    ui.label(s.count.to_string());
                                    ui.label(s.numeric.to_string());
                                    ui.label(s.empty.to_string());
                                    for v in [s.sum, s.mean, s.median, s.std_dev, s.min, s.max] {
                                        ui.label(if s.numeric > 0 { ops::fmt_num(v) } else { "–".into() });
                                    }
                                    ui.label(format!("{}–{}", s.min_len, s.max_len));
                                    ui.end_row();
                                }
                            });
                        });
                    }
                    Analysis::Unique { column, values, total } => {
                        ui.label(format!("{column}: {} distinct values in {total} rows", values.len()));
                        let row_h = ui.text_style_height(&egui::TextStyle::Body) + 4.0;
                        egui::ScrollArea::vertical().show_rows(ui, row_h, values.len(), |ui, range| {
                            egui::Grid::new("uniq").num_columns(4).striped(true).show(ui, |ui| {
                                for (v, n) in &values[range] {
                                    let pct = *n as f64 * 100.0 / (*total).max(1) as f64;
                                    ui.label(if v.is_empty() { "(empty)" } else { v.as_str() });
                                    ui.label(n.to_string());
                                    ui.label(format!("{pct:.1}%"));
                                    ui.label("█".repeat(((pct / 5.0).ceil() as usize).min(20)));
                                    ui.end_row();
                                }
                            });
                        });
                    }
                });
            if !open {
                self.analysis = None;
            }
        }
    }

    /// Announces a newer release once per session, until the user ticks
    /// "Don't alert me again" for that version.
    fn update_notice(&mut self, ctx: &egui::Context) {
        if self.update_notice_closed || self.prompt.is_some() {
            return;
        }
        let Some((v, url)) = self.persisted.update_available.clone() else {
            return;
        };
        if !update::is_newer(&v, update::current_version())
            || self.persisted.dismissed_update.as_deref() == Some(v.as_str())
        {
            return;
        }
        let mut close = false;
        egui::Window::new("Update Available")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(format!(
                    "superfastcsv {v} is available (you have {}).",
                    update::current_version()
                ));
                ui.checkbox(
                    &mut self.update_notice_dismiss,
                    "Don't alert me again at startup about this version",
                );
                ui.horizontal(|ui| {
                    if ui.button("Download").clicked() {
                        update::open_page(&url);
                        close = true;
                    }
                    if ui.button("OK").clicked() {
                        close = true;
                    }
                });
            });
        if close {
            self.update_notice_closed = true;
            if self.update_notice_dismiss {
                self.persisted.dismissed_update = Some(v);
                self.persisted.save();
            }
        }
    }

    fn settings_ui(&mut self, ui: &mut Ui) {
        let s = &mut self.settings;
        ui.heading("Appearance");
        ui.checkbox(&mut s.dark_theme, "Dark theme");
        ui.add(egui::Slider::new(&mut s.text_size, 8.0..=32.0).text("Text size"));
        ui.add(egui::Slider::new(&mut s.default_column_width, 40.0..=400.0).text("Default column width"));
        ui.checkbox(&mut s.shade_alternate_rows, "Shade every other row");
        ui.checkbox(&mut s.columns_as_letters, "Represent columns as letters");
        ui.separator();
        ui.heading("Files");
        ui.add(
            egui::DragValue::new(&mut s.header_rows)
                .range(0..=100)
                .prefix("Header rows for new files: "),
        );
        ui.checkbox(&mut s.freeze_header, "Freeze header rows");
        ui.checkbox(&mut s.case_sensitive_sort, "Case-sensitive sorting");
        ui.add(
            egui::DragValue::new(&mut s.read_only_prompt_mb)
                .range(0..=100_000)
                .prefix("Open read-only above (MB, 0 = never): "),
        );
        ui.add(
            egui::DragValue::new(&mut s.recent_max)
                .range(0..=30)
                .prefix("Recent files: "),
        );
        ui.separator();
        ui.heading("Updates");
        ui.label(format!("This is version {}.", update::current_version()));
        ui.checkbox(&mut s.check_for_updates, "Check for updates once a month");
        ui.horizontal(|ui| {
            let busy = self.update.job.is_some();
            if ui.add_enabled(!busy, egui::Button::new("Check Now")).clicked() {
                self.update.start(ui.ctx(), true);
            }
            if busy {
                ui.spinner();
            }
            if let Some(st) = &self.update.status {
                ui.label(st);
            }
        });
        if let Some((v, url)) = &self.persisted.update_available
            && update::is_newer(v, update::current_version())
            && ui.link(format!("Download version {v}")).clicked()
        {
            update::open_page(url);
        }
        ui.small("A check asks GitHub which release is the latest, sending only the app's name and version.");
    }

    fn launcher_dialog(&mut self, ctx: &egui::Context, cmds: &mut Vec<Cmd>) {
        let Some(l) = &mut self.launcher else { return };
        let mut close = false;
        egui::Modal::new(egui::Id::unique("launcher")).show(ctx, |ui| {
            ui.set_width(460.0);
            let r = ui.add(
                egui::TextEdit::singleline(&mut l.query)
                    .hint_text("Type a command…")
                    .desired_width(f32::INFINITY),
            );
            if std::mem::take(&mut l.focus) {
                r.request_focus();
            }
            if r.changed() {
                l.selected = 0;
            }
            let hits = commands::search(&l.query);
            let (down, up, enter, esc) = ui.input(|i| {
                (
                    i.key_pressed(Key::ArrowDown),
                    i.key_pressed(Key::ArrowUp),
                    i.key_pressed(Key::Enter),
                    i.key_pressed(Key::Escape),
                )
            });
            if down {
                l.selected = (l.selected + 1).min(hits.len().saturating_sub(1));
            }
            if up {
                l.selected = l.selected.saturating_sub(1);
            }
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                for (i, c) in hits.iter().enumerate() {
                    let sel = i == l.selected;
                    let text = format!("{}    {}", c.name, commands::shortcut_label(c.cmd));
                    let resp = ui.selectable_label(sel, text);
                    if sel && (down || up) {
                        resp.scroll_to_me(None);
                    }
                    if resp.clicked() {
                        cmds.push(c.cmd);
                        close = true;
                    }
                }
            });
            if enter {
                if let Some(c) = hits.get(l.selected) {
                    cmds.push(c.cmd);
                }
                close = true;
            }
            if esc {
                close = true;
            }
        });
        if close {
            self.launcher = None;
        }
    }

    fn prompt_dialog(&mut self, ctx: &egui::Context) {
        let Some(p) = &mut self.prompt else { return };
        enum Out {
            Keep,
            Cancel,
            Series(String),
            GoTo(String),
            SaveWith(usize, std::path::PathBuf, NewlinePolicy),
            ChangeStandardAndSave(usize, std::path::PathBuf),
            SaveThenClose(usize),
            Close(usize),
            SaveAllThenExit,
            Exit,
            SaveDsv(usize, String),
        }
        let mut out = Out::Keep;
        egui::Modal::new(egui::Id::unique("prompt")).show(ctx, |ui| {
            ui.set_max_width(460.0);
            let esc = ui.input(|i| i.key_pressed(Key::Escape));
            let mut text_prompt = |ui: &mut Ui, label: &str, hint: &str| -> bool {
                ui.label(label);
                let r = ui.add(egui::TextEdit::singleline(&mut p.input).hint_text(hint).desired_width(f32::INFINITY));
                if std::mem::take(&mut p.focus) {
                    r.request_focus();
                }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let mut ok = false;
                ui.horizontal(|ui| {
                    ok = ui.button("OK").clicked();
                    if ui.button("Cancel").clicked() {
                        out = Out::Cancel;
                    }
                });
                ok || enter
            };
            match &p.kind {
                PromptKind::FillSeries => {
                    if text_prompt(
                        ui,
                        "Fill the selected cells with a series: start and step, e.g. \"1 1\", \"5 3\", \"0.5 0.25\" or \"ID-001\".",
                        "start step",
                    ) {
                        out = Out::Series(p.input.clone());
                    }
                }
                PromptKind::GoToCell => {
                    if text_prompt(ui, "Go to a cell: \"B12\", a row number, or \"row, column\".", "B12") {
                        out = Out::GoTo(p.input.clone());
                    }
                }
                PromptKind::SaveNewlines { tab, path, message } => {
                    ui.label(format!("Can't save as Delimiter Only: {message}."));
                    ui.label("How should these cells be saved?");
                    ui.horizontal(|ui| {
                        if ui.button("Change to RFC 4180").clicked() {
                            out = Out::ChangeStandardAndSave(*tab, path.clone());
                        }
                        if ui.button("Replace line breaks with spaces").clicked() {
                            out = Out::SaveWith(*tab, path.clone(), NewlinePolicy::Replace);
                        }
                        if ui.button("Remove line breaks").clicked() {
                            out = Out::SaveWith(*tab, path.clone(), NewlinePolicy::Remove);
                        }
                        if ui.button("Cancel").clicked() {
                            out = Out::Cancel;
                        }
                    });
                }
                PromptKind::CloseUnsaved { tab } => {
                    ui.label(format!("Save changes to {}?", self.tabs[*tab].doc.title()));
                    ui.horizontal(|ui| {
                        if ui.button("Save").clicked() {
                            out = Out::SaveThenClose(*tab);
                        }
                        if ui.button("Don't Save").clicked() {
                            out = Out::Close(*tab);
                        }
                        if ui.button("Cancel").clicked() {
                            out = Out::Cancel;
                        }
                    });
                }
                PromptKind::SaveDsv { tab } => {
                    if text_prompt(
                        ui,
                        "Save as DSV with which delimiter? Any text works: ; : ^ ~ or several characters. Use \\t or Tab for a tab.",
                        ";",
                    ) {
                        match csv::parse_delimiter(&p.input) {
                            Some(d) => out = Out::SaveDsv(*tab, d),
                            None => p.focus = true,
                        }
                    }
                }
                PromptKind::ExitUnsaved => {
                    let n = self.tabs.iter().filter(|t| t.doc.dirty).count();
                    ui.label(format!("{n} file(s) have unsaved changes."));
                    ui.horizontal(|ui| {
                        if ui.button("Save All and Exit").clicked() {
                            out = Out::SaveAllThenExit;
                        }
                        if ui.button("Exit Without Saving").clicked() {
                            out = Out::Exit;
                        }
                        if ui.button("Cancel").clicked() {
                            out = Out::Cancel;
                        }
                    });
                }
            }
            if esc {
                out = Out::Cancel;
            }
        });
        match out {
            Out::Keep => return,
            Out::Cancel => {}
            Out::Series(s) => self.fill_series(&s),
            Out::SaveDsv(i, d) => {
                self.prompt = None;
                let old = std::mem::replace(&mut self.tabs[i].doc.dialect.delimiter, d);
                if !self.save_tab_typed(i, true, Some("dsv")) && self.prompt.is_none() {
                    // Cancelled: the table keeps its delimiter.
                    self.tabs[i].doc.dialect.delimiter = old;
                }
                return;
            }
            Out::GoTo(s) => self.go_to(&s),
            Out::SaveWith(i, path, pol) => {
                self.prompt = None;
                self.save_tab_to(i, &path, pol);
                return;
            }
            Out::ChangeStandardAndSave(i, path) => {
                self.prompt = None;
                self.tabs[i].doc.dialect.standard = Standard::Rfc4180;
                self.save_tab_to(i, &path, NewlinePolicy::Refuse);
                return;
            }
            Out::SaveThenClose(i) => {
                self.prompt = None;
                if self.save_tab(i, false) {
                    self.close_tab(i, true);
                }
                return;
            }
            Out::Close(i) => {
                self.prompt = None;
                self.close_tab(i, true);
                return;
            }
            Out::SaveAllThenExit => {
                self.prompt = None;
                for i in 0..self.tabs.len() {
                    if self.tabs[i].doc.dirty && !self.save_tab(i, false) {
                        return;
                    }
                }
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            Out::Exit => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        self.prompt = None;
    }
}

/// The show/hide folder view button: a window outline whose left side bar
/// is filled while the folder view is shown. Drawn rather than a glyph, as
/// system fonts may lack an icon character.
fn folder_toggle(ui: &mut Ui, shown: bool) -> egui::Response {
    let size = egui::vec2(26.0, 22.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let v = ui.style().interact_selectable(&resp, shown);
    if resp.hovered() || shown {
        ui.painter().rect_filled(rect, 4.0, v.weak_bg_fill);
    }
    let icon = egui::Rect::from_center_size(rect.center(), egui::vec2(15.0, 12.0));
    let stroke = egui::Stroke::new(1.3, v.fg_stroke.color);
    ui.painter().rect_stroke(icon, 2.0, stroke, egui::StrokeKind::Inside);
    let bar = egui::Rect::from_min_max(icon.min, egui::pos2(icon.min.x + 5.0, icon.max.y));
    if shown {
        ui.painter().rect_filled(
            bar,
            egui::CornerRadius {
                nw: 2,
                sw: 2,
                ne: 0,
                se: 0,
            },
            v.fg_stroke.color,
        );
    } else {
        ui.painter().line_segment([bar.right_top(), bar.right_bottom()], stroke);
    }
    let tip = if shown {
        "Hide folder view (Ctrl+B)"
    } else {
        "Show folder view (Ctrl+B)"
    };
    resp.on_hover_text(if cfg!(target_os = "macos") {
        tip.replace("Ctrl+", "⌘")
    } else {
        tip.to_string()
    })
}

fn fmt_bytes(n: u64) -> String {
    match n {
        0..1024 => format!("{n} B"),
        1024..1_048_576 => format!("{:.1} KB", n as f64 / 1024.0),
        1_048_576..1_073_741_824 => format!("{:.1} MB", n as f64 / 1_048_576.0),
        _ => format!("{:.2} GB", n as f64 / 1_073_741_824.0),
    }
}

impl Default for FindState {
    fn default() -> Self {
        FindState {
            query: String::new(),
            replace: String::new(),
            show_replace: false,
            case_sensitive: false,
            regex: false,
            whole_cell: false,
            in_selection: false,
            focus: true,
            message: String::new(),
        }
    }
}

/// Development aid: with `SUPERFASTCSV_SCREENSHOT=out.bmp` set, the app
/// captures its own window once the file has been drawn, saves it, and exits.
/// (OpenGL windows can't be captured from outside reliably.)
pub fn screenshot_hook(ctx: &egui::Context, frame_no: u64) {
    let Ok(path) = std::env::var("SUPERFASTCSV_SCREENSHOT") else {
        return;
    };
    ctx.request_repaint();
    if frame_no == 15 {
        let cb = egui::ScreenshotCallback::new(move |img: std::sync::Arc<egui::ColorImage>| {
            let _ = write_bmp(std::path::Path::new(&path), &img);
            std::process::exit(0);
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(cb));
    }
}

fn write_bmp(path: &std::path::Path, img: &egui::ColorImage) -> std::io::Result<()> {
    let [w, h] = img.size;
    let mut out = Vec::with_capacity(54 + w * h * 4);
    let size = (54 + w * h * 4) as u32;
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(-(h as i32)).to_le_bytes()); // top-down rows
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    for p in &img.pixels {
        out.extend_from_slice(&[p.b(), p.g(), p.r(), 255]);
    }
    std::fs::write(path, out)
}
