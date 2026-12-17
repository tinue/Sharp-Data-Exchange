//! ASCII BASIC listing decode / normalization.

/// Decode a `.bas` file's bytes to text: strict UTF-8 first, else CP437. Then normalize
/// line endings (CRLF / CR -> LF) and strip any trailing `0x1A` (SUB / DOS EOF) markers.
pub fn decode_bas_listing(raw: &[u8]) -> String {
    let decoded = match std::str::from_utf8(raw) {
        Ok(s) => s.to_string(),
        Err(_) => crate::cp437::decode(raw),
    };
    normalize(&decoded)
}

fn normalize(s: &str) -> String {
    normalize_newlines(s)
        .trim_end_matches('\u{001A}')
        .to_string()
}

/// CRLF / CR -> LF.
pub(crate) fn normalize_newlines(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

/// `bytes` up to the first `1A` (SUB / DOS end-of-file), which ends a device text file.
pub(crate) fn before_eof(bytes: &[u8]) -> &[u8] {
    bytes.split(|&b| b == 0x1A).next().unwrap_or(bytes)
}

/// First character with a code point `> 0x7F`, as `(line, col, ch)` with 1-based line and
/// column. Used to reject non-7-bit input when targeting the PC-1500. `None` if all ASCII.
pub fn first_non_ascii_for_pc1500(text: &str) -> Option<(usize, usize, char)> {
    let mut line = 1usize;
    let mut col = 1usize;
    for ch in text.chars() {
        if ch == '\n' {
            line += 1;
            col = 1;
            continue;
        }
        if ch as u32 > 0x7F {
            return Some((line, col, ch));
        }
        col += 1;
    }
    None
}

/// Reject `text` if targeting the PC-1500 and it contains a character outside 7-bit ASCII.
pub fn require_ascii_for_pc1500(text: &str, device: crate::registry::Device) -> anyhow::Result<()> {
    if device == crate::registry::Device::Pc1500 {
        if let Some((line, col, ch)) = first_non_ascii_for_pc1500(text) {
            anyhow::bail!(
                "PC-1500 BASIC is 7-bit ASCII: line {line}, column {col} has U+{:04X} '{ch}'",
                ch as u32
            );
        }
    }
    Ok(())
}

/// Which of the two forms a text file is in (manual, "Text files"): on your computer
/// UTF-8 with its own line ends and no end byte; on a floppy side, a host drive or the
/// pocket computer the Sharp set with CR LF and a final `1A`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextForm {
    /// Your computer's form: valid UTF-8, no `1A`.
    Host,
    /// The Sharp form: ends with `1A`, or is CP437 that isn't UTF-8.
    Sharp,
    /// Could be text in the Sharp set or bytes without a header: printable bytes and line
    /// ends, not UTF-8, no `1A`.
    Either,
    /// Not text: control bytes other than TAB, LF, CR and `1A`.
    NotText,
}

/// The form of a text file; see [`TextForm`].
pub fn text_form(data: &[u8]) -> TextForm {
    let body = before_eof(data);
    let has_eof = body.len() < data.len();
    if body.iter().all(|b| b.is_ascii_whitespace())
        || body
            .iter()
            .any(|&b| b < 0x20 && !matches!(b, 0x09 | 0x0A | 0x0D))
    {
        return TextForm::NotText;
    }
    if has_eof {
        return TextForm::Sharp;
    }
    if crate::detect::looks_like_text(data) {
        return TextForm::Host;
    }
    if body.contains(&b'\n') || body.contains(&b'\r') {
        TextForm::Either
    } else {
        TextForm::NotText
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_text_forms() {
        assert_eq!(text_form(b" 0.\r\n 1.\r\n\x1A"), TextForm::Sharp);
        assert_eq!(text_form("Grüße\n".as_bytes()), TextForm::Host);
        assert_eq!(text_form(b"A=1\r\nB=2\r\n"), TextForm::Host);
        assert_eq!(text_form(b"A\x84\r\nB\r\n"), TextForm::Either);
        assert_eq!(text_form(b"\x84\x85\x86"), TextForm::NotText);
        assert_eq!(text_form(&[0x00, 0x0A, 0x01, 0x0D]), TextForm::NotText);
        assert_eq!(text_form(b"\x1A"), TextForm::NotText);
    }

    #[test]
    fn crlf_and_eof_marker() {
        assert_eq!(
            decode_bas_listing(b"10 PRINT\r\n20 END\r\n\x1a"),
            "10 PRINT\n20 END\n"
        );
        assert_eq!(decode_bas_listing(b"10 A\r20 B"), "10 A\n20 B");
    }

    #[test]
    fn cp437_fallback() {
        // 0x9A is 'Ü' in CP437 and not valid UTF-8 on its own.
        assert_eq!(decode_bas_listing(&[b'1', b'0', b' ', 0x9A]), "10 Ü");
    }

    #[test]
    fn seven_bit_check() {
        assert_eq!(first_non_ascii_for_pc1500("10 PRINT\n20 END\n"), None);
        assert_eq!(
            first_non_ascii_for_pc1500("10 A\n20 \u{00dc}"),
            Some((2, 4, 'Ü'))
        );
    }
}
