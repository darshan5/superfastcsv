//! The table view: paints only the visible cells (so files with millions of
//! rows scroll smoothly), with sticky row/column labels, frozen header rows,
//! mouse selection, column resizing, and in-place editing.

use egui::{Align2, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};

use crate::app::{App, Selection};
use crate::commands::Cmd;
use crate::ops;

/// What a right-click in the table was on, for its context menu.
#[derive(Clone, Copy)]
pub enum GridMenu {
    Column,
    Row,
    Cells,
}

/// Empty rows and columns shown past the data, so there's room to type.
const BUFFER_ROWS: usize = 50;
const BUFFER_COLS: usize = 10;
const MIN_ROWS: usize = 100;
const MIN_COLS: usize = 26;
const ROW_LABEL_MIN: f32 = 48.0;

struct Layout {
    row_h: f32,
    /// Left edge of each column (content coordinates), plus the right edge.
    col_x: Vec<f32>,
    frozen_rows: usize,
}

impl Layout {
    fn col_at(&self, x: f32) -> Option<usize> {
        if x < self.col_x[0] {
            return None;
        }
        let i = self.col_x.partition_point(|&e| e <= x);
        (i > 0 && i < self.col_x.len()).then(|| i - 1)
    }
    fn row_y(&self, r: usize) -> f32 {
        self.row_h * (r as f32 + 1.0)
    }
}

impl App {
    pub fn grid(&mut self, ui: &mut Ui) {
        let font = FontId::monospace(self.settings.text_size);
        let row_h = (self.settings.text_size * 1.7).round();
        let default_w = self.settings.default_column_width;
        let letters = self.settings.columns_as_letters;
        let shade = self.settings.shade_alternate_rows;
        let freeze = self.settings.freeze_header;
        let header_rows = self.tab().doc.header_rows;
        let dark = ui.visuals().dark_mode;
        let editing_cell = self.editing.as_ref().map(|e| (e.r, e.c));

        let tab = &mut self.tabs[self.active];
        let n_rows = (tab.doc.rows.len() + BUFFER_ROWS).max(MIN_ROWS);
        let n_cols = (tab.doc.width() + BUFFER_COLS).max(MIN_COLS);
        let digits = n_rows.to_string().len() as f32;
        let label_w = (digits * self.settings.text_size * 0.62 + 16.0).max(ROW_LABEL_MIN);
        let mut col_x = Vec::with_capacity(n_cols + 1);
        let mut x = label_w;
        for c in 0..n_cols {
            col_x.push(x);
            x += tab.doc.col_widths.get(c).copied().unwrap_or(default_w);
        }
        col_x.push(x);
        let lay = Layout {
            row_h,
            col_x,
            frozen_rows: if freeze { tab.doc.header_rows } else { 0 },
        };
        let content = vec2(x, lay.row_y(n_rows));

        let colors = Colors::new(dark);
        let scroll_to = std::mem::take(&mut self.scroll_to_cursor).then_some(tab.sel.cursor);
        let mut start_edit = false;
        let mut sort_request = None;
        let mut new_sel = None;
        let mut resize: Option<(usize, f32)> = None;
        // A finished column drag: (first column, count, gap to drop before).
        let mut col_move: Option<(usize, usize, usize)> = None;
        let mut menu_cmd: Option<Cmd> = None;
        let grid_menu = &mut self.grid_menu;

        // The table's own background: rows without a shade, the space past
        // the last column, and the scroll bar tracks. Nothing else paints
        // here, so without it the window's clear color (black) shows.
        ui.painter()
            .rect_filled(ui.available_rect_before_wrap(), 0.0, colors.bg);

        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .show_viewport(ui, |ui, viewport| {
                ui.set_min_size(content);
                let origin = ui.min_rect().min;
                let screen = viewport.translate(origin.to_vec2());
                let painter = ui.painter_at(screen);
                let frozen_h = lay.frozen_rows as f32 * row_h;
                let top = viewport.min.y; // content y of the visible top
                let left = viewport.min.x;

                // Where each row is drawn (screen y), and which rows are visible.
                let first = (((top + row_h + frozen_h) / row_h).floor() as usize)
                    .saturating_sub(1)
                    .max(lay.frozen_rows);
                let last = (((viewport.max.y) / row_h).ceil() as usize).min(n_rows);
                let c_first = lay.col_at(left + label_w).unwrap_or(0);
                let c_last = lay.col_at(viewport.max.x).map_or(n_cols, |c| c + 1);
                let sy = |r: usize| -> f32 {
                    if r < lay.frozen_rows {
                        screen.min.y + lay.row_y(r)
                    } else {
                        origin.y + lay.row_y(r)
                    }
                };
                let sx = |c: usize| origin.x + lay.col_x[c];

                // Cells.
                let sel = tab.sel;
                let draw_row = |r: usize, painter: &egui::Painter| {
                    let y = sy(r);
                    let is_header = r < tab.doc.header_rows;
                    let bg = if is_header {
                        Some(colors.header)
                    } else if shade && r % 2 == 1 {
                        Some(colors.shade)
                    } else {
                        None
                    };
                    if let Some(bg) = bg {
                        painter.rect_filled(
                            Rect::from_min_max(pos2(screen.min.x, y), pos2(screen.max.x, y + row_h)),
                            0.0,
                            bg,
                        );
                    }
                    for c in c_first..c_last {
                        let rect = Rect::from_min_max(pos2(sx(c), y), pos2(sx(c + 1), y + row_h));
                        if sel.contains(r, c) {
                            painter.rect_filled(rect, 0.0, colors.selected);
                        }
                        if editing_cell == Some((r, c)) {
                            continue;
                        }
                        let text = ops::cell(&tab.doc.rows, r, c);
                        if !text.is_empty() {
                            let shown: String = match text.find(['\n', '\r']) {
                                Some(i) => format!("{}⏎", &text[..i]),
                                None => text.chars().take(400).collect(),
                            };
                            let clip = painter.with_clip_rect(rect.shrink(1.0).intersect(screen));
                            let align = if ops::number(text).is_some() {
                                Align2::RIGHT_CENTER
                            } else {
                                Align2::LEFT_CENTER
                            };
                            let pos = if align == Align2::RIGHT_CENTER {
                                rect.right_center() - vec2(5.0, 0.0)
                            } else {
                                rect.left_center() + vec2(5.0, 0.0)
                            };
                            let color = if is_header { colors.header_text } else { colors.text };
                            clip.text(pos, align, shown, font.clone(), color);
                        }
                        painter.line_segment([rect.right_top(), rect.right_bottom()], Stroke::new(1.0, colors.grid));
                    }
                    painter.line_segment(
                        [pos2(screen.min.x, y + row_h), pos2(screen.max.x, y + row_h)],
                        Stroke::new(1.0, colors.grid),
                    );
                };
                {
                    let body = painter.with_clip_rect(Rect::from_min_max(
                        pos2(screen.min.x, screen.min.y + row_h + frozen_h),
                        screen.max,
                    ));
                    for r in first..last {
                        draw_row(r, &body);
                    }
                    for r in 0..lay.frozen_rows.min(n_rows) {
                        draw_row(r, &painter);
                    }
                }

                // Main cell outline.
                let (cr, cc) = sel.cursor;
                if cc < n_cols && cr < n_rows {
                    let rect = Rect::from_min_max(pos2(sx(cc), sy(cr)), pos2(sx(cc + 1), sy(cr) + row_h));
                    painter.rect_stroke(rect, 0.0, Stroke::new(2.0, colors.cursor), StrokeKind::Inside);
                }

                // Column labels (sticky at the top).
                let label_rect = Rect::from_min_max(screen.min, pos2(screen.max.x, screen.min.y + row_h));
                painter.rect_filled(label_rect, 0.0, colors.label_bg);
                for c in c_first..c_last {
                    let rect = Rect::from_min_max(pos2(sx(c), screen.min.y), pos2(sx(c + 1), screen.min.y + row_h));
                    if sel.cols().contains(&c) {
                        painter.rect_filled(rect, 0.0, colors.label_sel);
                    }
                    let name = if letters {
                        ops::column_letters(c)
                    } else {
                        (c + 1).to_string()
                    };
                    painter.with_clip_rect(rect).text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        name,
                        font.clone(),
                        colors.label_text,
                    );
                    painter.line_segment([rect.right_top(), rect.right_bottom()], Stroke::new(1.0, colors.grid));
                }
                // Row labels (sticky at the left).
                let rows_rect = Rect::from_min_max(
                    pos2(screen.min.x, screen.min.y + row_h),
                    pos2(screen.min.x + label_w, screen.max.y),
                );
                painter.rect_filled(rows_rect, 0.0, colors.label_bg);
                let row_label = |r: usize, p: &egui::Painter| {
                    let rect =
                        Rect::from_min_max(pos2(screen.min.x, sy(r)), pos2(screen.min.x + label_w, sy(r) + row_h));
                    if sel.rows().contains(&r) {
                        p.rect_filled(rect, 0.0, colors.label_sel);
                    }
                    p.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        (r + 1).to_string(),
                        font.clone(),
                        colors.label_text,
                    );
                    p.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, colors.grid));
                };
                let body = painter.with_clip_rect(Rect::from_min_max(
                    pos2(screen.min.x, screen.min.y + row_h + frozen_h),
                    screen.max,
                ));
                for r in first..last {
                    row_label(r, &body);
                }
                for r in 0..lay.frozen_rows.min(n_rows) {
                    row_label(r, &painter);
                }
                painter.rect_filled(
                    Rect::from_min_size(screen.min, vec2(label_w, row_h)),
                    0.0,
                    colors.label_bg,
                );
                if frozen_h > 0.0 {
                    let y = screen.min.y + row_h + frozen_h;
                    painter.line_segment(
                        [pos2(screen.min.x, y), pos2(screen.max.x, y)],
                        Stroke::new(2.0, colors.grid_strong),
                    );
                }

                // ---------------------------------------------------- input
                let resp = ui.interact(screen, ui.scope_id().with("grid"), Sense::click_and_drag());
                let hit = |p: Pos2| -> Hit {
                    let local = p - screen.min;
                    let cx = p.x - origin.x;
                    let col = if local.x < label_w { None } else { lay.col_at(cx) };
                    if local.y < row_h {
                        // Near a column's right edge: resize handle.
                        if let Some(c) = lay.col_at(cx) {
                            if (origin.x + lay.col_x[c + 1] - p.x).abs() < 5.0 {
                                return Hit::ResizeCol(c);
                            }
                            if c > 0 && (p.x - (origin.x + lay.col_x[c])).abs() < 5.0 && local.x >= label_w {
                                return Hit::ResizeCol(c - 1);
                            }
                        }
                        return col.map_or(Hit::Corner, Hit::ColLabel);
                    }
                    let row = if local.y < row_h + frozen_h {
                        ((local.y - row_h) / row_h) as usize
                    } else {
                        ((p.y - origin.y) / row_h) as usize - 1
                    }
                    .min(n_rows - 1);
                    match col {
                        None => Hit::RowLabel(row),
                        Some(c) => Hit::Cell(row, c),
                    }
                };
                if let Some(p) = resp.hover_pos()
                    && matches!(hit(p), Hit::ResizeCol(_))
                {
                    ui.ctx().set_cursor_icon(CursorIcon::ResizeColumn);
                }
                let shift = ui.input(|i| i.modifiers.shift);
                let w = tab.doc.width().max(1);
                let h = tab.doc.rows.len().max(1);
                let moving_id = ui.scope_id().with("moving_cols");
                let whole_cols = *sel.rows().start() == 0 && *sel.rows().end() + 1 >= h;
                let whole_rows = *sel.cols().start() == 0 && *sel.cols().end() + 1 >= w;
                // The gap between columns nearest the pointer.
                let gap_at = |x: f32| -> usize {
                    let cx = x - origin.x;
                    match lay.col_at(cx) {
                        Some(c) if cx > (lay.col_x[c] + lay.col_x[c + 1]) / 2.0 => c + 1,
                        Some(c) => c,
                        None if cx < label_w => 0,
                        None => n_cols,
                    }
                };
                // Dragging a column label moves that column, or all the
                // selected columns when it is one of them. Shift+drag still
                // extends the selection.
                if resp.drag_started_by(egui::PointerButton::Primary)
                    && !shift
                    && let Some(p) = ui.input(|i| i.pointer.press_origin())
                    && let Hit::ColLabel(c) = hit(p)
                {
                    let (c0, nc) = if whole_cols && sel.cols().contains(&c) {
                        (*sel.cols().start(), sel.col_count())
                    } else {
                        (c, 1)
                    };
                    new_sel = Some(Selection {
                        anchor: (0, c0),
                        cursor: (h - 1, c0 + nc - 1),
                    });
                    ui.memory_mut(|m| m.data.insert_temp(moving_id, (c0, nc, c0)));
                }
                let moving: Option<(usize, usize, usize)> = ui.memory(|m| m.data.get_temp(moving_id));
                if let Some((c0, nc, last_gap)) = moving {
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                    let pos = ui.input(|i| i.pointer.latest_pos());
                    let gap = pos.map_or(last_gap, |p| gap_at(p.x));
                    let released = resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down());
                    if released {
                        col_move = Some((c0, nc, gap));
                        ui.memory_mut(|m| m.data.remove::<(usize, usize, usize)>(moving_id));
                    } else {
                        ui.memory_mut(|m| m.data.insert_temp(moving_id, (c0, nc, gap)));
                        // Where it will land, and a ghost of the dragged labels.
                        let x = sx(gap);
                        painter.line_segment(
                            [pos2(x, screen.min.y), pos2(x, screen.max.y)],
                            Stroke::new(3.0, colors.cursor),
                        );
                        if let Some(p) = pos {
                            let ghost = Rect::from_min_size(
                                pos2(p.x - 20.0, screen.min.y + 2.0),
                                vec2((sx(c0 + nc) - sx(c0)).min(400.0), row_h - 4.0),
                            );
                            painter.rect_filled(ghost, 3.0, colors.label_sel.gamma_multiply(0.9));
                            let name = if nc > 1 {
                                format!("{nc} columns")
                            } else if letters {
                                ops::column_letters(c0)
                            } else {
                                (c0 + 1).to_string()
                            };
                            painter.text(
                                ghost.center(),
                                Align2::CENTER_CENTER,
                                name,
                                font.clone(),
                                colors.label_text,
                            );
                            if p.x > screen.max.x - 30.0 || p.x < screen.min.x + label_w + 30.0 {
                                ui.scroll_to_rect(Rect::from_center_size(p, Vec2::splat(row_h)), None);
                            }
                        }
                    }
                }
                // Right-click: select what's under the pointer unless it is
                // already selected, then show a menu for it.
                if resp.secondary_clicked()
                    && let Some(p) = resp.interact_pointer_pos()
                {
                    match hit(p) {
                        Hit::ColLabel(c) => {
                            if !(whole_cols && sel.cols().contains(&c)) {
                                new_sel = Some(Selection {
                                    anchor: (0, c),
                                    cursor: (h - 1, c),
                                });
                            }
                            *grid_menu = Some(GridMenu::Column);
                        }
                        Hit::RowLabel(r) => {
                            if !(whole_rows && sel.rows().contains(&r)) {
                                new_sel = Some(Selection {
                                    anchor: (r, 0),
                                    cursor: (r, w - 1),
                                });
                            }
                            *grid_menu = Some(GridMenu::Row);
                        }
                        // Inside a selected whole column or row: that menu.
                        Hit::Cell(r, c) if sel.contains(r, c) && whole_cols && !whole_rows => {
                            *grid_menu = Some(GridMenu::Column);
                        }
                        Hit::Cell(r, c) if sel.contains(r, c) && whole_rows && !whole_cols => {
                            *grid_menu = Some(GridMenu::Row);
                        }
                        Hit::Cell(r, c) => {
                            if !sel.contains(r, c) {
                                new_sel = Some(Selection::at(r, c));
                            }
                            *grid_menu = Some(GridMenu::Cells);
                        }
                        _ => *grid_menu = None,
                    }
                }
                if grid_menu.is_some() {
                    resp.context_menu(|ui| {
                        let item = |ui: &mut Ui, label: &str, cmd: Cmd, out: &mut Option<Cmd>| {
                            if ui.button(label).clicked() {
                                *out = Some(cmd);
                                ui.close();
                            }
                        };
                        match *grid_menu {
                            Some(GridMenu::Column) => {
                                item(ui, "Cut", Cmd::Cut, &mut menu_cmd);
                                item(ui, "Copy", Cmd::Copy, &mut menu_cmd);
                                item(ui, "Copy with Header", Cmd::CopyWithHeader, &mut menu_cmd);
                                item(ui, "Paste", Cmd::Paste, &mut menu_cmd);
                                item(ui, "Clear", Cmd::ClearCells, &mut menu_cmd);
                                ui.menu_button("Fill", |ui| {
                                    item(ui, "Fill Selected", Cmd::FillSelected, &mut menu_cmd);
                                    item(ui, "Fill Series", Cmd::FillNumberSeries, &mut menu_cmd);
                                    item(ui, "Fill with UUID/GUID", Cmd::FillUuid, &mut menu_cmd);
                                });
                                item(ui, "Delete Column(s)", Cmd::RemoveCols, &mut menu_cmd);
                                ui.separator();
                                item(ui, "Insert Column Before", Cmd::InsertColsBefore, &mut menu_cmd);
                                item(ui, "Insert Column After", Cmd::InsertColsAfter, &mut menu_cmd);
                                item(ui, "Duplicate Column(s)", Cmd::DuplicateCols, &mut menu_cmd);
                                ui.separator();
                                item(ui, "Search in Column…", Cmd::Find, &mut menu_cmd);
                                item(ui, "Sort Ascending", Cmd::SortColAsc, &mut menu_cmd);
                                item(ui, "Sort Descending", Cmd::SortColDesc, &mut menu_cmd);
                            }
                            Some(GridMenu::Row) => {
                                item(ui, "Cut", Cmd::Cut, &mut menu_cmd);
                                item(ui, "Copy", Cmd::Copy, &mut menu_cmd);
                                item(ui, "Paste", Cmd::Paste, &mut menu_cmd);
                                item(ui, "Clear", Cmd::ClearCells, &mut menu_cmd);
                                item(ui, "Delete Row(s)", Cmd::RemoveRows, &mut menu_cmd);
                                ui.separator();
                                item(ui, "Insert Row Before", Cmd::InsertRowsBefore, &mut menu_cmd);
                                item(ui, "Insert Row After", Cmd::InsertRowsAfter, &mut menu_cmd);
                                item(ui, "Duplicate Row(s)", Cmd::DuplicateRows, &mut menu_cmd);
                                ui.separator();
                                item(ui, "Search in Row…", Cmd::Find, &mut menu_cmd);
                                ui.separator();
                                let n = *sel.rows().end() + 1;
                                let label = if n == 1 {
                                    "Freeze Top Row as Header".to_string()
                                } else {
                                    format!("Freeze Top {n} Rows as Header")
                                };
                                item(ui, &label, Cmd::FreezeRowsAsHeader, &mut menu_cmd);
                                if header_rows > 0 {
                                    item(ui, "Remove Header Rows", Cmd::RemoveHeaderRows, &mut menu_cmd);
                                }
                            }
                            Some(GridMenu::Cells) => {
                                item(ui, "Cut", Cmd::Cut, &mut menu_cmd);
                                item(ui, "Copy", Cmd::Copy, &mut menu_cmd);
                                item(ui, "Paste", Cmd::Paste, &mut menu_cmd);
                                item(ui, "Clear", Cmd::ClearCells, &mut menu_cmd);
                                ui.menu_button("Fill", |ui| {
                                    item(ui, "Fill Selected", Cmd::FillSelected, &mut menu_cmd);
                                    item(ui, "Fill Series", Cmd::FillNumberSeries, &mut menu_cmd);
                                    item(ui, "Fill with UUID/GUID", Cmd::FillUuid, &mut menu_cmd);
                                });
                                ui.separator();
                                item(ui, "Edit Cell", Cmd::EditCell, &mut menu_cmd);
                            }
                            None => {}
                        }
                    });
                }
                if moving.is_none()
                    && (resp.drag_started_by(egui::PointerButton::Primary) || resp.clicked())
                    && let Some(p) = resp.interact_pointer_pos()
                {
                    let anchor = if shift { sel.anchor } else { (usize::MAX, usize::MAX) };
                    let keep = |a: (usize, usize), d: (usize, usize)| if a.0 == usize::MAX { d } else { a };
                    match hit(p) {
                        Hit::Cell(r, c) => {
                            new_sel = Some(Selection {
                                anchor: keep(anchor, (r, c)),
                                cursor: (r, c),
                            })
                        }
                        Hit::RowLabel(r) => {
                            new_sel = Some(Selection {
                                anchor: keep(anchor, (r, 0)),
                                cursor: (r, w - 1),
                            })
                        }
                        Hit::ColLabel(c) => {
                            new_sel = Some(Selection {
                                anchor: keep(anchor, (0, c)),
                                cursor: (h - 1, c),
                            })
                        }
                        Hit::Corner => {
                            new_sel = Some(Selection {
                                anchor: (0, 0),
                                cursor: (h - 1, w - 1),
                            })
                        }
                        Hit::ResizeCol(c) => ui.memory_mut(|m| {
                            m.data.insert_temp(ui.scope_id().with("resizing"), c);
                        }),
                    }
                }
                if resp.dragged_by(egui::PointerButton::Primary) && moving.is_none() {
                    let resizing: Option<usize> = ui.memory(|m| m.data.get_temp(ui.scope_id().with("resizing")));
                    if let Some(c) = resizing {
                        let wnow = lay.col_x[c + 1] - lay.col_x[c];
                        resize = Some((c, (wnow + resp.drag_delta().x).max(24.0)));
                    } else if let Some(p) = resp.interact_pointer_pos() {
                        let mut s = new_sel.unwrap_or(tab.sel);
                        match hit(p) {
                            Hit::Cell(r, c) => s.cursor = (r, c),
                            Hit::RowLabel(r) => s.cursor = (r, w - 1),
                            Hit::ColLabel(c) => s.cursor = (h - 1, c),
                            _ => {}
                        }
                        new_sel = Some(s);
                        // Scroll while dragging past the edge.
                        if !screen.shrink(row_h).contains(p) {
                            ui.scroll_to_rect(Rect::from_center_size(p, Vec2::splat(row_h)), None);
                        }
                    }
                }
                if resp.drag_stopped() {
                    ui.memory_mut(|m| m.data.remove::<usize>(ui.scope_id().with("resizing")));
                }
                if resp.double_clicked()
                    && let Some(p) = resp.interact_pointer_pos()
                {
                    match hit(p) {
                        Hit::Cell(..) => start_edit = true,
                        Hit::ColLabel(c) => sort_request = Some(c),
                        _ => {}
                    }
                }

                // Keep the cursor visible.
                // A whole selected column doesn't scroll up or down (its
                // main cell is in the last row), nor a whole row sideways.
                if let Some((r, c)) = scroll_to {
                    let r = r.min(n_rows - 1);
                    let c = c.min(n_cols - 1);
                    let (cur_cols, cur_rows) = (
                        *tab.sel.rows().start() == 0 && *tab.sel.rows().end() + 1 >= h,
                        *tab.sel.cols().start() == 0 && *tab.sel.cols().end() + 1 >= w,
                    );
                    let mut rect = Rect::from_min_max(
                        pos2(sx(c) - label_w, origin.y + lay.row_y(r) - row_h - frozen_h),
                        pos2(sx(c + 1), origin.y + lay.row_y(r) + row_h),
                    );
                    if cur_cols || r < lay.frozen_rows {
                        rect.min.y = screen.center().y;
                        rect.max.y = screen.center().y;
                    }
                    if cur_rows {
                        rect.min.x = screen.center().x;
                        rect.max.x = screen.center().x;
                    }
                    ui.scroll_to_rect(rect, None);
                }

                // In-place editor.
                if let Some(e) = &mut self.editing
                    && e.c < n_cols
                    && e.r < n_rows
                {
                    // Exactly the cell: the text scrolls inside it rather
                    // than spilling over the neighbours.
                    let rect = Rect::from_min_max(pos2(sx(e.c), sy(e.r)), pos2(sx(e.c + 1), sy(e.r) + row_h));
                    let id = ui.scope_id().with("cell_editor");
                    let te = egui::TextEdit::singleline(&mut e.text)
                        .id(id)
                        .font(font.clone())
                        .frame(egui::Frame::NONE)
                        .margin(vec2(5.0, 0.0))
                        .desired_width(rect.width() - 10.0)
                        .min_size(rect.size())
                        .align(egui::Align2::LEFT_CENTER);
                    painter.rect_filled(rect, 0.0, colors.editor_bg);
                    let r = ui
                        .scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                            ui.set_clip_rect(rect.intersect(screen));
                            ui.put(rect, te)
                        })
                        .inner;
                    // Clicking into the text means editing it: arrows now
                    // move the text cursor.
                    // The release of the double-click that opened the
                    // editor doesn't count.
                    if r.clicked() && e.armed {
                        e.arrows_move = false;
                    }
                    if !ui.input(|i| i.pointer.any_down()) {
                        e.armed = true;
                    }
                    if e.focus {
                        r.request_focus();
                        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
                            let end = egui::text::CCursor::new(e.text.chars().count());
                            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
                            state.store(ui.ctx(), id);
                        }
                        e.focus = false;
                    }
                }
            });

        if let Some(s) = new_sel {
            tab.sel = s;
            if self.editing.is_some() {
                self.commit_edit();
            }
        }
        if let Some((c, wnew)) = resize {
            let tab = &mut self.tabs[self.active];
            if tab.doc.col_widths.len() <= c {
                tab.doc.col_widths.resize(c + 1, default_w);
            }
            tab.doc.col_widths[c] = wnew;
        }
        if let Some((c0, nc, gap)) = col_move {
            self.move_columns(c0, nc, gap);
        }
        if let Some(cmd) = menu_cmd {
            self.run(ui.ctx(), cmd);
        }
        if let Some(c) = sort_request {
            let tab = &self.tabs[self.active];
            let desc = tab.last_sort == Some((c, true));
            self.sort_column(c, desc);
        }
        if start_edit {
            // A double-click edits like typing: arrows save and move.
            self.start_edit(None);
            if let Some(e) = &mut self.editing {
                e.arrows_move = true;
            }
        }
    }

    /// Arrow keys, Enter, Tab, typing over cells, and clipboard events when
    /// the table has focus. Returns true when the selection moved.
    pub fn grid_keys(&mut self, ctx: &egui::Context) {
        use egui::{Event, Key};
        let events = ctx.input(|i| i.events.clone());
        let (h, w) = {
            let d = &self.tab().doc;
            (d.rows.len().max(1), d.width().max(1))
        };
        let page = 30;
        for ev in events {
            match ev {
                Event::Copy => self.run(ctx, crate::commands::Cmd::Copy),
                Event::Cut => self.run(ctx, crate::commands::Cmd::Cut),
                Event::Paste(text) => self.paste_text(&text),
                Event::Text(t) if !t.chars().all(char::is_control) => {
                    let alt = ctx.input(|i| i.modifiers.alt || i.modifiers.command);
                    if !alt {
                        self.start_edit(Some(t));
                    }
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers: m,
                    ..
                } => {
                    let tab = self.tab_mut();
                    let (r, c) = tab.sel.cursor;
                    let block = m.command;
                    let target = match key {
                        Key::ArrowUp if !m.alt => Some((if block { 0 } else { r.saturating_sub(1) }, c)),
                        Key::ArrowDown if !m.alt => Some((if block { h - 1 } else { r + 1 }, c)),
                        Key::ArrowLeft if !m.alt => Some((r, if block { 0 } else { c.saturating_sub(1) })),
                        Key::ArrowRight if !m.alt => Some((r, if block { w - 1 } else { c + 1 })),
                        Key::I if m.alt && !m.shift => Some((r.saturating_sub(1), c)),
                        Key::K if m.alt && !m.shift => Some((r + 1, c)),
                        Key::J if m.alt && !m.shift => Some((r, c.saturating_sub(1))),
                        Key::L if m.alt && !m.shift => Some((r, c + 1)),
                        Key::PageUp if !m.command => Some((r.saturating_sub(page), c)),
                        Key::PageDown if !m.command => Some((r + page, c)),
                        Key::Home => Some(if m.command { (0, 0) } else { (r, 0) }),
                        Key::End => Some(if m.command { (h - 1, w - 1) } else { (r, w - 1) }),
                        Key::Enter if !m.command && !m.alt => {
                            Some(if m.shift { (r.saturating_sub(1), c) } else { (r + 1, c) })
                        }
                        Key::Tab => Some(if m.shift { (r, c.saturating_sub(1)) } else { (r, c + 1) }),
                        Key::Escape => {
                            tab.sel = Selection::at(r, c);
                            None
                        }
                        _ => None,
                    };
                    if let Some(t) = target {
                        let extend = m.shift && !matches!(key, Key::Enter | Key::Tab);
                        if extend {
                            tab.sel.cursor = t;
                        } else {
                            tab.sel = Selection::at(t.0, t.1);
                        }
                        self.scroll_to_cursor = true;
                    }
                }
                _ => {}
            }
        }
    }
}

enum Hit {
    Cell(usize, usize),
    RowLabel(usize),
    ColLabel(usize),
    Corner,
    ResizeCol(usize),
}

struct Colors {
    bg: Color32,
    text: Color32,
    header: Color32,
    header_text: Color32,
    shade: Color32,
    selected: Color32,
    cursor: Color32,
    grid: Color32,
    grid_strong: Color32,
    label_bg: Color32,
    label_sel: Color32,
    label_text: Color32,
    editor_bg: Color32,
}

impl Colors {
    fn new(dark: bool) -> Colors {
        if dark {
            Colors {
                bg: Color32::from_gray(24),
                text: Color32::from_gray(225),
                header: Color32::from_rgb(38, 48, 62),
                header_text: Color32::from_rgb(150, 200, 255),
                shade: Color32::from_gray(32),
                selected: Color32::from_rgba_unmultiplied(70, 130, 220, 70),
                cursor: Color32::from_rgb(90, 160, 255),
                grid: Color32::from_gray(52),
                grid_strong: Color32::from_gray(110),
                label_bg: Color32::from_gray(36),
                label_sel: Color32::from_rgb(45, 70, 105),
                label_text: Color32::from_gray(160),
                editor_bg: Color32::from_gray(20),
            }
        } else {
            Colors {
                bg: Color32::WHITE,
                text: Color32::from_gray(20),
                header: Color32::from_rgb(222, 233, 247),
                header_text: Color32::from_rgb(20, 60, 120),
                shade: Color32::from_gray(246),
                selected: Color32::from_rgba_unmultiplied(60, 120, 230, 50),
                cursor: Color32::from_rgb(30, 100, 230),
                grid: Color32::from_gray(222),
                grid_strong: Color32::from_gray(140),
                label_bg: Color32::from_gray(238),
                label_sel: Color32::from_rgb(200, 218, 245),
                label_text: Color32::from_gray(90),
                editor_bg: Color32::WHITE,
            }
        }
    }
}
