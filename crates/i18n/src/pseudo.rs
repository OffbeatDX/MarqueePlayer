//! The pseudo-locale (bench and debug builds only, docs/testing.md): every message accented,
//! about a third longer and in brackets, "[Fávóúrîtéś ~~~]", so text that was never routed
//! through a catalog stands out (it stays plain), and so do places with no room for a longer
//! language (the closing bracket is cut off). Placeholders and line breaks are kept.
//!
//! Standard library only: crates/ui's build script includes this file to write the
//! pseudo-locale's catalog for the UI's strings; the Rust strings use it at run time.

/// The pseudo-locale's version of `s`.
pub fn transform(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2 + 8);
    out.push('[');
    let mut letters = 0usize;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            // Placeholders (`{}`, `{0}`, `{n}`) and escaped braces stay as they are.
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.push_str("{{");
            }
            '{' => {
                out.push('{');
                for c in chars.by_ref() {
                    out.push(c);
                    if c == '}' {
                        break;
                    }
                }
            }
            c => {
                if c.is_alphanumeric() {
                    letters += 1;
                }
                out.push(accent(c));
            }
        }
    }
    // A third longer than the text, counting the brackets.
    let extra = (letters * 35).div_ceil(100).saturating_sub(2);
    if extra > 0 {
        out.push(' ');
        out.extend(std::iter::repeat_n('~', extra));
    }
    out.push(']');
    out
}

fn accent(c: char) -> char {
    match c {
        'a' => 'á',
        'e' => 'é',
        'i' => 'î',
        'o' => 'ó',
        'u' => 'ú',
        'y' => 'ý',
        'c' => 'ç',
        'n' => 'ñ',
        's' => 'ś',
        'z' => 'ž',
        'A' => 'Å',
        'E' => 'É',
        'I' => 'Î',
        'O' => 'Ö',
        'U' => 'Ü',
        'Y' => 'Ý',
        'C' => 'Ç',
        'N' => 'Ñ',
        'S' => 'Š',
        'Z' => 'Ž',
        c => c,
    }
}
