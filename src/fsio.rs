//! Safe file writing.

use std::path::Path;

/// Writes `bytes` to a temporary file beside `path`, then renames it over
/// `path`, so a failed save never leaves a half-written file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let name = path
        .file_name()
        .map_or_else(|| "file".into(), |n| n.to_string_lossy().into_owned());
    let tmp = path.with_file_name(format!(".{name}.superfastcsv-tmp"));
    std::fs::write(&tmp, bytes).map_err(|e| format!("The file could not be written: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("The saved file could not replace the original: {e}")
    })
}
