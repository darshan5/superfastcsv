//! An open file: its cells, how it was read, and its undo history.

use std::path::{Path, PathBuf};

use crate::csv::{self, Dialect, NewlinePolicy};
use crate::ops::{self, Rows};

/// One undoable change.
enum Undo {
    /// Cells' previous values (row, column, value).
    Cells(Vec<(usize, usize, String)>),
    /// The whole table before a structural change.
    Table(Rows),
}

pub struct Document {
    pub rows: Rows,
    pub path: Option<PathBuf>,
    pub dialect: Dialect,
    pub encoding: String,
    pub header_rows: usize,
    pub header_cols: usize,
    pub dirty: bool,
    pub read_only: bool,
    /// Column widths in points; missing ones use the default.
    pub col_widths: Vec<f32>,
    /// When the file on disk was last read or written.
    pub disk_mtime: Option<std::time::SystemTime>,
    /// Some bytes couldn't be decoded with the encoding (shown as U+FFFD).
    pub lossy: bool,
    undo: Vec<Undo>,
    redo: Vec<Undo>,
}

impl Document {
    pub fn new(header_rows: usize) -> Document {
        Document {
            rows: vec![Vec::new(); 1],
            path: None,
            dialect: Dialect::default(),
            encoding: "UTF-8".into(),
            header_rows,
            header_cols: 0,
            dirty: false,
            read_only: false,
            col_widths: Vec::new(),
            disk_mtime: None,
            lossy: false,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// Reads a file. `dialect` and `encoding` override detection.
    pub fn open(
        path: &Path,
        dialect: Option<Dialect>,
        encoding: Option<&str>,
        header_rows: usize,
    ) -> Result<Document, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("Couldn't read {}: {e}", path.display()))?;
        let decoded = csv::decode(&bytes, encoding);
        let dialect = dialect.unwrap_or_else(|| {
            let mut d = Dialect::for_path(path);
            if d.standard != csv::Standard::Ascii && d.delimiter == "," {
                let sample: String = decoded.text.chars().take(64 * 1024).collect();
                d.delimiter = csv::detect_delimiter(&sample);
            }
            d.line_ending = csv::LineEnding::detect(&decoded.text).unwrap_or(d.line_ending);
            d
        });
        let rows = csv::parse(&decoded.text, &dialect);
        let mut doc = Document::new(header_rows);
        doc.rows = if rows.is_empty() { vec![Vec::new()] } else { rows };
        doc.path = Some(path.to_path_buf());
        doc.dialect = dialect;
        doc.encoding = decoded.encoding;
        doc.lossy = decoded.lossy;
        doc.disk_mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        Ok(doc)
    }

    pub fn title(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or_else(|| "Untitled".into(), |n| n.to_string_lossy().into_owned())
    }

    pub fn width(&self) -> usize {
        ops::width(&self.rows)
    }

    pub fn cell(&self, r: usize, c: usize) -> &str {
        ops::cell(&self.rows, r, c)
    }

    /// The file's text as it would be saved.
    pub fn serialize(&self, newlines: NewlinePolicy) -> Result<Vec<u8>, String> {
        let text = csv::write(&self.rows, &self.dialect, newlines).map_err(|e| e.to_string())?;
        csv::encode(&text, &self.encoding)
    }

    /// Saves to `path` by writing a temporary file next to it and renaming it
    /// over the original, so a failed save never leaves a half-written file.
    pub fn save_to(&mut self, path: &Path, newlines: NewlinePolicy) -> Result<(), String> {
        let bytes = self.serialize(newlines)?;
        crate::fsio::write_atomic(path, &bytes)?;
        self.path = Some(path.to_path_buf());
        self.dirty = false;
        self.disk_mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        Ok(())
    }

    /// Has the file changed on disk since it was read or saved?
    pub fn changed_on_disk(&self) -> bool {
        let Some(path) = &self.path else { return false };
        let now = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        now.is_some() && self.disk_mtime.is_some() && now != self.disk_mtime
    }

    // ------------------------------------------------------------ editing

    fn push_undo(&mut self, u: Undo) {
        self.undo.push(u);
        self.redo.clear();
        self.dirty = true;
        // Whole-table snapshots are large; keep the history bounded.
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
    }

    /// Sets cells, recording one undo step. Returns false when read-only.
    pub fn set_cells(&mut self, changes: Vec<(usize, usize, String)>) -> bool {
        if self.read_only || changes.is_empty() {
            return false;
        }
        let mut old = Vec::with_capacity(changes.len());
        for (r, c, v) in changes {
            let prev = self.cell(r, c).to_string();
            if prev != v {
                old.push((r, c, prev));
                ops::set_cell(&mut self.rows, r, c, v);
            }
        }
        if old.is_empty() {
            return false;
        }
        self.push_undo(Undo::Cells(old));
        true
    }

    /// Runs a structural change on the whole table, recording one undo step.
    pub fn change<T>(&mut self, f: impl FnOnce(&mut Rows) -> T) -> Option<T> {
        if self.read_only {
            return None;
        }
        let before = self.rows.clone();
        let out = f(&mut self.rows);
        if self.rows.is_empty() {
            self.rows.push(Vec::new());
        }
        if self.rows != before {
            self.push_undo(Undo::Table(before));
        }
        Some(out)
    }

    fn apply(&mut self, u: Undo) -> Undo {
        match u {
            Undo::Cells(cells) => {
                let mut inverse = Vec::with_capacity(cells.len());
                for (r, c, v) in cells.into_iter().rev() {
                    inverse.push((r, c, self.cell(r, c).to_string()));
                    ops::set_cell(&mut self.rows, r, c, v);
                }
                Undo::Cells(inverse)
            }
            Undo::Table(rows) => Undo::Table(std::mem::replace(&mut self.rows, rows)),
        }
    }

    pub fn undo(&mut self) -> bool {
        let Some(u) = self.undo.pop() else { return false };
        let inv = self.apply(u);
        self.redo.push(inv);
        self.dirty = true;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(u) = self.redo.pop() else { return false };
        let inv = self.apply(u);
        self.undo.push(inv);
        self.dirty = true;
        true
    }

    pub fn clear_history(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_cells_and_structure() {
        let mut d = Document::new(1);
        d.set_cells(vec![(0, 0, "a".into()), (2, 1, "b".into())]);
        assert_eq!(d.rows.len(), 3);
        d.change(|r| ops::insert_rows(r, 1, 2));
        assert_eq!(d.rows.len(), 5);
        assert!(d.undo());
        assert_eq!(d.rows.len(), 3);
        assert!(d.undo());
        assert_eq!(d.cell(2, 1), "");
        assert_eq!(d.cell(0, 0), "");
        assert!(d.redo());
        assert_eq!(d.cell(2, 1), "b");
    }

    #[test]
    fn open_detects_and_saves_round_trip() {
        let dir = std::env::temp_dir().join(format!("sfcsv-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.csv");
        std::fs::write(&p, "a;b\r\n1;\"x;y\"\r\n").unwrap();
        let mut d = Document::open(&p, None, None, 1).unwrap();
        assert_eq!(d.dialect.delimiter, ";");
        assert_eq!(d.cell(1, 1), "x;y");
        d.set_cells(vec![(1, 0, "2".into())]);
        d.save_to(&p, NewlinePolicy::Refuse).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "a;b\r\n2;\"x;y\"\r\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
