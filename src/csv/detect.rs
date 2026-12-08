//! Guesses a file's delimiter from a sample of its text.

const CANDIDATES: [&str; 7] = [",", "\t", ";", "|", ":", "^", "~"];

/// The candidate delimiter that splits the first lines into the most
/// consistent number of fields (more than one). Quoted text is skipped, so
/// commas inside quotes don't count. Falls back to `,`.
pub fn detect_delimiter(sample: &str) -> String {
    let lines: Vec<&str> = sample.lines().filter(|l| !l.trim().is_empty()).take(50).collect();
    if lines.is_empty() {
        return ",".into();
    }
    let mut best = (",", 0.0f64);
    for cand in CANDIDATES {
        let counts: Vec<usize> = lines.iter().map(|l| count_outside_quotes(l, cand)).collect();
        let first = counts[0];
        if first == 0 {
            continue;
        }
        let consistent = counts.iter().filter(|&&c| c == first).count() as f64 / counts.len() as f64;
        // Prefer consistency, then more fields.
        let score = consistent * 1000.0 + first.min(999) as f64;
        if score > best.1 {
            best = (cand, score);
        }
    }
    best.0.to_string()
}

fn count_outside_quotes(line: &str, delim: &str) -> usize {
    let mut n = 0;
    let mut quoted = false;
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        if c == '"' {
            quoted = !quoted;
        } else if !quoted && rest.starts_with(delim) {
            n += 1;
            rest = &rest[delim.len()..];
            continue;
        }
        rest = &rest[c.len_utf8()..];
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_common_delimiters() {
        assert_eq!(detect_delimiter("a,b,c\n1,2,3\n"), ",");
        assert_eq!(detect_delimiter("a\tb\tc\n1\t2,5\t3\n"), "\t");
        assert_eq!(detect_delimiter("name;price\n\"x,y\";1,5\n"), ";");
        assert_eq!(detect_delimiter("a|b\nc|d\n"), "|");
        assert_eq!(detect_delimiter("a^b^c\n1^2^3\n"), "^");
        assert_eq!(detect_delimiter("a~b\n1~2\n"), "~");
        assert_eq!(detect_delimiter("single column\nvalues\n"), ",");
    }
}
