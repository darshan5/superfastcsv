//! Every action as a `Cmd`, with its name (shown in menus and the command
//! launcher), its menu path, and its default keyboard shortcuts. The menu
//! bar and the launcher are both built from [`COMMANDS`]. On macOS, "Ctrl"
//! maps to ⌘.

use egui::{Key, KeyboardShortcut, Modifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cmd {
    // File
    NewFile,
    NewWindow,
    OpenFile,
    OpenFolder,
    AddFileFolder,
    SaveFile,
    SaveFileAs,
    SaveAsCsv,
    SaveAsTsv,
    SaveAsPsv,
    SaveAsDsv,
    SaveAll,
    ReloadFile,
    CloseFile,
    CloseAll,
    CopyFilePath,
    ShowInFileSystem,
    Preferences,
    Exit,
    // Edit
    Undo,
    Redo,
    Cut,
    Copy,
    CopyWithHeader,
    CopyMarkdown,
    CopyHtml,
    Paste,
    EditCell,
    ClearCells,
    // Data
    InsertRowsBefore,
    InsertRowsAfter,
    InsertColsBefore,
    InsertColsAfter,
    MoveRowsUp,
    MoveRowsDown,
    MoveColsLeft,
    MoveColsRight,
    DuplicateRows,
    DuplicateCols,
    RemoveRows,
    RemoveCols,
    RemoveDuplicateRows,
    RemoveDuplicateRowsBySelectedCols,
    RemoveEmptyRows,
    RemoveEmptyCols,
    SortColAsc,
    SortColDesc,
    SortRowAsc,
    SortRowDesc,
    TransposeTable,
    UpperCase,
    LowerCase,
    TitleCase,
    UpperCamelCase,
    LowerCamelCase,
    UpperSnakeCase,
    LowerSnakeCase,
    Acronym,
    TrimCells,
    FillSeries,
    FillUuid,
    CopyMainCellToSelection,
    FillSelected,
    FillNumberSeries,
    // Select
    SelectRows,
    SelectCols,
    SelectAll,
    // Find
    Find,
    Replace,
    FindNext,
    FindPrevious,
    ReplaceAll,
    // View
    SetHeaderRowsToSelected,
    FreezeRowsAsHeader,
    RemoveHeaderRows,
    ToggleFreezeHeader,
    ToggleColumnLetters,
    ToggleShadeRows,
    ToggleEditorPane,
    ToggleFileMetadata,
    ToggleFolders,
    ToggleTheme,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    NextTab,
    PreviousTab,
    // Tools
    CommandLauncher,
    GoToCell,
    Statistics,
    UniqueValues,
    // Help
    CheckForUpdates,
    ViewReleases,
    About,
}

/// A key with modifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: Key,
}

impl Shortcut {
    pub fn to_egui(self) -> KeyboardShortcut {
        let mut m = Modifiers::NONE;
        if self.ctrl {
            m |= Modifiers::COMMAND;
        }
        if self.alt {
            m |= Modifiers::ALT;
        }
        if self.shift {
            m |= Modifiers::SHIFT;
        }
        KeyboardShortcut::new(m, self.key)
    }

    pub fn label(self) -> String {
        let mac = cfg!(target_os = "macos");
        let mut s = String::new();
        if self.ctrl {
            s.push_str(if mac { "⌘" } else { "Ctrl+" });
        }
        if self.alt {
            s.push_str(if mac { "⌥" } else { "Alt+" });
        }
        if self.shift {
            s.push_str(if mac { "⇧" } else { "Shift+" });
        }
        s.push_str(self.key.name());
        s
    }

    /// More modifiers are matched first, so Ctrl+Shift+C isn't taken by Ctrl+C.
    pub fn specificity(self) -> u8 {
        u8::from(self.ctrl) + u8::from(self.alt) + u8::from(self.shift)
    }
}

/// A shortcut, or a two-step chord such as Ctrl+K, Ctrl+E.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys {
    pub first: Shortcut,
    pub then: Option<Shortcut>,
}

impl Keys {
    pub fn label(self) -> String {
        match self.then {
            Some(t) => format!("{}, {}", self.first.label(), t.label()),
            None => self.first.label(),
        }
    }
}

pub struct CommandInfo {
    pub cmd: Cmd,
    pub name: &'static str,
    /// "File", "Data/Sort", … Empty: launcher only.
    pub menu: &'static str,
    /// Default shortcuts, e.g. "Ctrl+Shift+K" or "Ctrl+K Ctrl+E" (a chord),
    /// several separated by `|`.
    pub keys: &'static str,
}

macro_rules! commands {
    ($($cmd:ident, $name:literal, $menu:literal, $keys:literal;)*) => {
        pub static COMMANDS: &[CommandInfo] = &[
            $(CommandInfo { cmd: Cmd::$cmd, name: $name, menu: $menu, keys: $keys },)*
        ];
    };
}

commands! {
    NewFile, "New File", "File", "Ctrl+N";
    NewWindow, "New Window", "File", "Ctrl+Shift+N";
    OpenFile, "Open File", "File", "Ctrl+O";
    OpenFolder, "Open Folder…", "File", "Ctrl+K Ctrl+O";
    AddFileFolder, "Add File's Folder to Folder View", "File", "";
    SaveFile, "Save File", "File", "Ctrl+S";
    SaveFileAs, "Save File As", "File", "Ctrl+Alt+S";
    SaveAsCsv, "CSV, Comma-Separated (.csv)…", "File/Save As Type", "";
    SaveAsTsv, "TSV, Tab-Separated (.tsv)…", "File/Save As Type", "";
    SaveAsPsv, "PSV, Pipe-Separated (.psv)…", "File/Save As Type", "";
    SaveAsDsv, "DSV, Any Delimiter (.dsv)…", "File/Save As Type", "";
    SaveAll, "Save All Files", "File", "Ctrl+Shift+S";
    ReloadFile, "Reload File", "File/Reload", "";
    CloseFile, "Close File", "File", "Ctrl+W";
    CloseAll, "Close All Files", "File", "";
    CopyFilePath, "Copy File Path to Clipboard", "File/File Location Information", "";
    ShowInFileSystem, "Show File in File System", "File", "";
    Preferences, "Preferences", "Preferences", "Ctrl+Comma";
    Exit, "Exit", "File", "";

    Undo, "Undo", "Edit", "Ctrl+Z";
    Redo, "Redo", "Edit", "Ctrl+Y|Ctrl+Shift+Z";
    Cut, "Cut Cell(s)", "Edit", "";
    Copy, "Copy Cell(s)", "Edit", "";
    CopyWithHeader, "Copy Cell(s) with Header", "Edit", "";
    CopyMarkdown, "Copy Cell(s) to Markdown", "Edit", "";
    CopyHtml, "Copy Cell(s) to HTML", "Edit", "";
    Paste, "Paste Cell(s)", "Edit", "";
    EditCell, "Edit Selected Cell", "Edit", "F2|Ctrl+E";
    ClearCells, "Clear Cell Contents", "Data/Delete", "Delete|Backspace";

    InsertRowsBefore, "Insert Row(s) Before", "Data/Insert", "Alt+R";
    InsertRowsAfter, "Insert Row(s) After", "Data/Insert", "Ctrl+Enter";
    InsertColsBefore, "Insert Column(s) Before", "Data/Insert", "Alt+C";
    InsertColsAfter, "Insert Column(s) After", "Data/Insert", "Ctrl+Shift+Enter";
    MoveRowsUp, "Move Row(s) Up", "Data/Move", "Alt+Shift+ArrowUp";
    MoveRowsDown, "Move Row(s) Down", "Data/Move", "Alt+Shift+ArrowDown";
    MoveColsLeft, "Move Column(s) Left", "Data/Move", "Alt+Shift+ArrowLeft";
    MoveColsRight, "Move Column(s) Right", "Data/Move", "Alt+Shift+ArrowRight";
    DuplicateRows, "Duplicate Row(s)", "Data/Duplicate", "Ctrl+Alt+R";
    DuplicateCols, "Duplicate Column(s)", "Data/Duplicate", "Ctrl+Alt+C";
    CopyMainCellToSelection, "Copy Main Cell Contents to All Selected Cells", "Data/Multi-cell", "";
    RemoveRows, "Remove Row(s)", "Data/Delete", "Ctrl+Shift+K";
    RemoveCols, "Remove Column(s)", "Data/Delete", "Ctrl+Shift+L";
    RemoveDuplicateRows, "Remove Duplicate Row(s)", "Data/Delete", "";
    RemoveDuplicateRowsBySelectedCols, "Remove Duplicate Rows (Based on Selected Columns Only)", "Data/Delete", "";
    RemoveEmptyRows, "Remove Empty Row(s)", "Data/Delete", "";
    RemoveEmptyCols, "Remove Empty Column(s)", "Data/Delete", "";
    SortColAsc, "Sort Selected Column - Ascending", "Data/Sort", "";
    SortColDesc, "Sort Selected Column - Descending", "Data/Sort", "";
    SortRowAsc, "Sort Selected Row - Ascending", "Data/Sort", "";
    SortRowDesc, "Sort Selected Row - Descending", "Data/Sort", "";
    TransposeTable, "Transpose Table", "Data/Transpose", "Ctrl+Alt+T";
    UpperCase, "Upper Case", "Data/Case", "Ctrl+K Ctrl+U";
    LowerCase, "Lower Case", "Data/Case", "Ctrl+K Ctrl+L";
    TitleCase, "Title Case", "Data/Case", "";
    UpperCamelCase, "Upper Camel Case", "Data/Case", "";
    LowerCamelCase, "Lower Camel Case", "Data/Case", "";
    UpperSnakeCase, "Upper Snake Case", "Data/Case", "";
    LowerSnakeCase, "Lower Snake Case", "Data/Case", "";
    Acronym, "Convert to Acronym", "Data/Case", "";
    TrimCells, "Trim Selected Cell(s)", "Data", "";
    FillSeries, "Fill Selected Cells with Series", "Data/Multi-cell", "Ctrl+Alt+N";
    FillSelected, "Fill Selected", "Data/Fill", "";
    FillNumberSeries, "Fill Series", "Data/Fill", "";
    FillUuid, "Fill with UUID/GUID", "Data/Fill", "";

    SelectRows, "Select Entire Row(s)", "Selection", "Ctrl+Shift+R";
    SelectCols, "Select Entire Column(s)", "Selection", "Ctrl+Shift+C";
    SelectAll, "Select Entire Table", "Selection", "Ctrl+A|Ctrl+Shift+T";

    Find, "Find", "Find", "Ctrl+F";
    Replace, "Replace", "Find", "Ctrl+H";
    FindNext, "Find Next Match", "Find", "F3";
    FindPrevious, "Find Previous Match", "Find", "Shift+F3";
    ReplaceAll, "Replace All Matches", "Find", "Ctrl+Alt+Enter";

    SetHeaderRowsToSelected, "Set Header Rows to Selected Row", "View/Headers", "";
    FreezeRowsAsHeader, "Freeze Rows Through Selection as Header", "View/Headers", "";
    RemoveHeaderRows, "Remove Header Rows", "View/Headers", "";
    ToggleFreezeHeader, "Toggle Freeze Header Rows", "View/Headers", "";
    ToggleColumnLetters, "Toggle Represent Columns as Letters", "View", "";
    ToggleShadeRows, "Toggle Shade Every Other Row", "View", "";
    ToggleEditorPane, "Toggle Show Editor Pane", "View", "Ctrl+K Ctrl+E";
    ToggleFileMetadata, "Toggle Show File Metadata", "View", "Ctrl+K Ctrl+D";
    ToggleFolders, "Toggle Show Folder View", "View", "Ctrl+B";
    ToggleTheme, "Toggle Dark Theme", "View", "";
    ZoomIn, "Zoom In", "View/Zoom", "Ctrl+Plus|Ctrl+Equals";
    ZoomOut, "Zoom Out", "View/Zoom", "Ctrl+Minus";
    ZoomReset, "Reset Zoom", "View/Zoom", "Ctrl+0";
    NextTab, "Switch to Tab on the Right", "Go To", "Ctrl+PageDown";
    PreviousTab, "Switch to Tab on the Left", "Go To", "Ctrl+PageUp";

    CommandLauncher, "Command Launcher", "Tools", "Ctrl+L|Ctrl+Shift+P";
    GoToCell, "Go to Cell", "Go To", "Ctrl+G";
    Statistics, "Statistics - Selected Columns", "Tools", "";
    UniqueValues, "Unique Values - Selected Column", "Tools", "";

    CheckForUpdates, "Check for Updates…", "Help", "";
    ViewReleases, "View Changelog", "Help", "";
    About, "About superfastcsv", "Help", "";
}

pub fn info(cmd: Cmd) -> &'static CommandInfo {
    COMMANDS
        .iter()
        .find(|c| c.cmd == cmd)
        .expect("every Cmd is in COMMANDS")
}

fn parse_shortcut(s: &str) -> Option<Shortcut> {
    let mut sc = Shortcut {
        ctrl: false,
        alt: false,
        shift: false,
        key: Key::A,
    };
    let mut key = None;
    for part in s.split('+') {
        match part {
            "Ctrl" => sc.ctrl = true,
            "Alt" => sc.alt = true,
            "Shift" => sc.shift = true,
            // "Ctrl+Plus": `+` is the separator, so the key is named.
            k => key = Key::from_name(k),
        }
    }
    sc.key = key?;
    Some(sc)
}

/// Parses "Ctrl+K Ctrl+E|F2" style key lists.
pub fn parse_keys(s: &str) -> Vec<Keys> {
    s.split('|')
        .filter(|p| !p.trim().is_empty())
        .filter_map(|p| {
            let mut steps = p.split_whitespace();
            let first = parse_shortcut(steps.next()?)?;
            let then = steps.next().and_then(parse_shortcut);
            Some(Keys { first, then })
        })
        .collect()
}

/// Every default binding, most specific first.
pub fn default_bindings() -> Vec<(Cmd, Keys)> {
    let mut v: Vec<(Cmd, Keys)> = COMMANDS
        .iter()
        .flat_map(|c| parse_keys(c.keys).into_iter().map(move |k| (c.cmd, k)))
        .collect();
    v.sort_by_key(|(_, k)| std::cmp::Reverse(k.first.specificity()));
    v
}

/// The first shortcut's label for menus.
pub fn shortcut_label(cmd: Cmd) -> String {
    parse_keys(info(cmd).keys)
        .first()
        .map(|k| k.label())
        .unwrap_or_default()
}

/// Commands matching a launcher query: every query word must appear in the
/// name (case-insensitive), or the query's letters in order (fuzzy).
pub fn search(query: &str) -> Vec<&'static CommandInfo> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return COMMANDS.iter().collect();
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    let mut scored: Vec<(u8, &CommandInfo)> = COMMANDS
        .iter()
        .filter_map(|c| {
            let name = c.name.to_lowercase();
            if name.starts_with(&q) {
                Some((0, c))
            } else if words.iter().all(|w| name.contains(w)) {
                Some((1, c))
            } else if subsequence(&q.replace(' ', ""), &name) {
                Some((2, c))
            } else {
                None
            }
        })
        .collect();
    scored.sort_by_key(|(s, _)| *s);
    scored.into_iter().map(|(_, c)| c).collect()
}

fn subsequence(needle: &str, hay: &str) -> bool {
    let mut it = hay.chars();
    needle.chars().all(|n| it.any(|h| h == n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_shortcut_parses() {
        for c in COMMANDS {
            let n = c.keys.split('|').filter(|p| !p.is_empty()).count();
            assert_eq!(parse_keys(c.keys).len(), n, "{}: {:?}", c.name, c.keys);
        }
    }

    #[test]
    fn no_duplicate_default_shortcuts() {
        let b = default_bindings();
        for (i, (c1, k1)) in b.iter().enumerate() {
            for (c2, k2) in &b[i + 1..] {
                assert!(k1 != k2, "{c1:?} and {c2:?} share {}", k1.label());
            }
        }
    }

    #[test]
    fn launcher_search() {
        assert_eq!(search("remove dup")[0].cmd, Cmd::RemoveDuplicateRows);
        assert!(search("trnsp").iter().any(|c| c.cmd == Cmd::TransposeTable));
        assert!(parse_keys("Ctrl+K Ctrl+E")[0].label().contains(", "));
    }
}
