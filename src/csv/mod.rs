//! CSV reading and writing: dialects (delimiter, parsing standard, line
//! ending), text encodings, and delimiter detection. No UI code, so the CLI
//! uses it too.

mod detect;
mod encoding;
mod parse;
mod write;

pub use detect::detect_delimiter;
pub use encoding::{ENCODINGS, decode, encode};
pub use parse::parse;
pub use write::{NewlinePolicy, write};

use serde::{Deserialize, Serialize};

/// The rules for quoting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Standard {
    /// RFC 4180: cells containing the delimiter, a quote or a line break are
    /// quoted, and quotes inside them are doubled.
    #[default]
    Rfc4180,
    /// Like RFC 4180 when reading; every cell is quoted when saving.
    AllQuotes,
    /// Like RFC 4180 when reading; only cells that need it are quoted when
    /// saving, and an empty cell is always written as `""` so it stays
    /// distinct from a missing one.
    SparseQuotes,
    /// No quoting: the delimiter always separates cells and a line break
    /// always ends the row.
    DelimiterOnly,
    /// Quotes group text, and a backslash escapes the next character.
    Backslash,
    /// ASCII Separated Values: Unit Separator (0x1F) between cells, Record
    /// Separator (0x1E) between rows. The delimiter setting is ignored.
    Ascii,
}

impl Standard {
    pub const ALL: [Standard; 6] = [
        Standard::Rfc4180,
        Standard::AllQuotes,
        Standard::SparseQuotes,
        Standard::DelimiterOnly,
        Standard::Backslash,
        Standard::Ascii,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Standard::Rfc4180 => "RFC 4180",
            Standard::AllQuotes => "All Quotes",
            Standard::SparseQuotes => "Sparse Quotes",
            Standard::DelimiterOnly => "Delimiter Only",
            Standard::Backslash => "Backslash Escapes",
            Standard::Ascii => "ASCII Separated Values",
        }
    }

    pub fn from_name(s: &str) -> Option<Standard> {
        let k = s.to_ascii_lowercase().replace([' ', '-', '_'], "");
        Standard::ALL
            .into_iter()
            .find(|st| st.name().to_ascii_lowercase().replace([' ', '-', '_'], "") == k)
            .or(match k.as_str() {
                "rfc" | "csv" => Some(Standard::Rfc4180),
                "allquotes" | "quoted" => Some(Standard::AllQuotes),
                "sparse" => Some(Standard::SparseQuotes),
                "none" | "plain" | "delimiteronly" => Some(Standard::DelimiterOnly),
                "backslash" | "escape" => Some(Standard::Backslash),
                "ascii" | "asv" => Some(Standard::Ascii),
                _ => None,
            })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LineEnding {
    #[default]
    Lf,
    CrLf,
}

impl LineEnding {
    pub fn as_str(self) -> &'static str {
        match self {
            LineEnding::Lf => "\n",
            LineEnding::CrLf => "\r\n",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            LineEnding::Lf => "LF (Mac/Linux)",
            LineEnding::CrLf => "CRLF (Windows)",
        }
    }

    /// The ending the platform uses for new files.
    pub fn platform() -> LineEnding {
        if cfg!(windows) {
            LineEnding::CrLf
        } else {
            LineEnding::Lf
        }
    }

    /// The first line ending in `text`, if it has one.
    pub fn detect(text: &str) -> Option<LineEnding> {
        let i = text.find('\n')?;
        Some(if i > 0 && text.as_bytes()[i - 1] == b'\r' {
            LineEnding::CrLf
        } else {
            LineEnding::Lf
        })
    }
}

/// How a file is split into cells.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dialect {
    /// Any non-empty string; multi-character delimiters are allowed.
    pub delimiter: String,
    pub standard: Standard,
    pub line_ending: LineEnding,
    /// Pad every row with empty cells to the table width when saving (on by
    /// default); off drops trailing empty cells.
    pub trailing_delimiters: bool,
}

impl Default for Dialect {
    fn default() -> Self {
        Dialect {
            delimiter: ",".into(),
            standard: Standard::Rfc4180,
            line_ending: LineEnding::platform(),
            trailing_delimiters: true,
        }
    }
}

impl Dialect {
    /// The usual dialect for a file name's extension.
    pub fn for_path(path: &std::path::Path) -> Dialect {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let mut d = Dialect::default();
        match ext.as_str() {
            "tsv" | "tab" => d.delimiter = "\t".into(),
            "psv" => d.delimiter = "|".into(),
            // "dsv" (any delimiter) stays "," so opening detects it.
            "asv" | "usv" => d.standard = Standard::Ascii,
            _ => {}
        }
        d
    }

    /// The delimiter a file type implies when saving under that name:
    /// `.csv` comma, `.tsv`/`.tab` tab, `.psv` pipe. Other types (`.dsv`,
    /// `.txt`, ...) keep whatever delimiter the table has.
    pub fn delimiter_for_path(path: &std::path::Path) -> Option<&'static str> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "csv" => Some(","),
            "tsv" | "tab" => Some("\t"),
            "psv" => Some("|"),
            _ => None,
        }
    }

    /// The delimiter as shown to people (`\t` for tab).
    pub fn delimiter_label(&self) -> String {
        delimiter_label(&self.delimiter)
    }
}

pub fn delimiter_label(d: &str) -> String {
    match d {
        "\t" => "Tab".into(),
        " " => "Space".into(),
        _ => d.escape_default().to_string(),
    }
}

/// A delimiter's display name for the status bar and `info` ("comma (,)",
/// "tab", "Unit Separator", ...).
pub fn delimiter_name(d: &str) -> String {
    let name = match d {
        "" => "(none)",
        " " => "space",
        "\t" => "tab",
        "," => "comma (,)",
        ";" => "semi-colon (;)",
        ":" => "colon (:)",
        "|" => "pipe (|)",
        "." => "period (.)",
        "-" => "dash (-)",
        "/" => "forward slash (/)",
        "\\" => "back slash (\\)",
        "\u{1f}" => "Unit Separator",
        _ => return d.escape_default().to_string(),
    };
    name.to_string()
}

/// Reads `\t`, `tab`, `comma` etc. as typed in a field or on the command line.
pub fn parse_delimiter(s: &str) -> Option<String> {
    let d = match s.to_ascii_lowercase().as_str() {
        "" => return None,
        "\\t" | "tab" => "\t".into(),
        "comma" => ",".into(),
        "semicolon" => ";".into(),
        "pipe" => "|".into(),
        "space" => " ".into(),
        _ => s.replace("\\t", "\t"),
    };
    Some(d)
}

/// A table: rows of cells. Rows may have different lengths.
pub type Rows = Vec<Vec<String>>;
