//! Text encodings: decoding with BOM detection, and encoding for save.

use encoding_rs::Encoding;

/// Encodings offered in the UI (any WHATWG label also works).
pub const ENCODINGS: &[&str] = &[
    "UTF-8",
    "UTF-8 BOM",
    "UTF-16LE",
    "UTF-16BE",
    "windows-1252",
    "ISO-8859-1",
    "ISO-8859-2",
    "ISO-8859-15",
    "windows-1250",
    "windows-1251",
    "KOI8-R",
    "Shift_JIS",
    "EUC-JP",
    "GBK",
    "gb18030",
    "Big5",
    "EUC-KR",
];

#[derive(Debug)]
pub struct Decoded {
    pub text: String,
    /// The encoding's name, as accepted by [`encode`] (`UTF-8 BOM` when the
    /// file started with one).
    pub encoding: String,
    /// Bytes that couldn't be decoded were replaced with U+FFFD.
    pub lossy: bool,
}

/// Decodes `bytes`. With no `forced` encoding: a BOM wins, then valid UTF-8,
/// then windows-1252 (which accepts any byte).
pub fn decode(bytes: &[u8], forced: Option<&str>) -> Decoded {
    if let Some(name) = forced
        && let Some(enc) = lookup(name)
    {
        // `decode` drops a matching BOM.
        let (text, _, lossy) = enc.decode(bytes);
        return Decoded {
            text: text.into_owned(),
            encoding: name.to_string(),
            lossy,
        };
    }
    if let Some((enc, len)) = Encoding::for_bom(bytes) {
        let (text, lossy) = enc.decode_without_bom_handling(&bytes[len..]);
        let name = if enc == encoding_rs::UTF_8 {
            "UTF-8 BOM".to_string()
        } else {
            enc.name().to_string()
        };
        return Decoded {
            text: text.into_owned(),
            encoding: name,
            lossy,
        };
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => Decoded {
            text: s.to_string(),
            encoding: "UTF-8".into(),
            lossy: false,
        },
        Err(_) => {
            let (text, _, lossy) = encoding_rs::WINDOWS_1252.decode(bytes);
            Decoded {
                text: text.into_owned(),
                encoding: "windows-1252".into(),
                lossy,
            }
        }
    }
}

fn lookup(name: &str) -> Option<&'static Encoding> {
    if name.eq_ignore_ascii_case("UTF-8 BOM") {
        return Some(encoding_rs::UTF_8);
    }
    Encoding::for_label(name.as_bytes())
}

/// Encodes `text` as `name`. UTF-16 is written by hand (encoding_rs only
/// decodes it) with a BOM, as readers expect. Errors name characters the
/// encoding can't hold.
pub fn encode(text: &str, name: &str) -> Result<Vec<u8>, String> {
    let lower = name.to_ascii_lowercase();
    if lower == "utf-8" || lower == "utf8" {
        return Ok(text.as_bytes().to_vec());
    }
    if lower == "utf-8 bom" {
        let mut v = vec![0xEF, 0xBB, 0xBF];
        v.extend_from_slice(text.as_bytes());
        return Ok(v);
    }
    if lower == "utf-16le" || lower == "utf-16" {
        let mut v = vec![0xFF, 0xFE];
        v.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        return Ok(v);
    }
    if lower == "utf-16be" {
        let mut v = vec![0xFE, 0xFF];
        v.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
        return Ok(v);
    }
    let enc = lookup(name).ok_or_else(|| format!("Unknown encoding: {name}"))?;
    let (bytes, _, unmappable) = enc.encode(text);
    if unmappable {
        let bad = text.chars().find(|c| enc.encode(&c.to_string()).2).unwrap_or('?');
        return Err(format!("{name} can't represent the character {bad:?}"));
    }
    Ok(bytes.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_boms_and_fallbacks() {
        assert_eq!(decode(b"\xEF\xBB\xBFa,b", None).encoding, "UTF-8 BOM");
        assert_eq!(decode(b"\xEF\xBB\xBFa,b", None).text, "a,b");
        let d = decode(b"\xFF\xFEa\x00,\x00", None);
        assert_eq!((d.text.as_str(), d.encoding.as_str()), ("a,", "UTF-16LE"));
        assert_eq!(decode("é".as_bytes(), None).encoding, "UTF-8");
        let d = decode(b"caf\xE9", None);
        assert_eq!((d.text.as_str(), d.encoding.as_str()), ("café", "windows-1252"));
    }

    #[test]
    fn encodes_round_trip() {
        for name in ["UTF-8", "UTF-8 BOM", "UTF-16LE", "UTF-16BE", "windows-1252"] {
            let bytes = encode("café,1", name).unwrap();
            assert_eq!(decode(&bytes, None).text, "café,1", "{name}");
        }
        assert!(encode("日本", "windows-1252").is_err());
    }
}
