//! Content-type detection. `convert` chooses its direction from this, never from the
//! file name.

use crate::message::{Message, msg};
use crate::header::{self, FileType};
use crate::registry::Device;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Content {
    /// A plain-text BASIC listing (`<digits><space>...` lines).
    AsciiBasic,
    /// Tokenized BASIC behind a CE-158 header (PC-1500 family).
    Ce158Basic,
    /// Tokenized BASIC behind a PC-1600 header.
    Pc1600Basic,
    /// Machine language behind a CE-158 header (PC-1500 family). `convert` strips the
    /// header; `get`/`put` transfer it.
    Ce158Machine,
    /// Machine language behind a PC-1600 header. `convert` strips the header;
    /// `get`/`put` transfer it.
    Pc1600Machine,
    /// Reserve Area (key-assignment layers), binary behind a CE-158 header or
    /// headerless SDAR ASCII text. PC-1500/1500A only; not handled by `convert`.
    Ce158Reserve,
    /// Variables, binary behind a CE-158 header or headerless SDAV ASCII text.
    /// PC-1500/1500A only; not handled by `convert`.
    Ce158Variables,
    /// Tokenized BASIC in a PC-1403 tape image (`.tap`: tape ID 70 or 71).
    Pc1403Basic,
    /// SC61860 machine code in a PC-1403 tape image (`CSAVE M`, tape ID 76). `convert`
    /// strips the header.
    Pc1403Machine,
    /// Variables saved by `PRINT#` in a PC-1403 tape image (tape ID 74). `info` shows the
    /// blocks; `convert` has nothing to turn them into.
    Pc1403Data,
    /// Tokenized BASIC in a PC-1360 tape image (`.tap`: tape ID 72 or 73) or disk file.
    Pc1360Basic,
    /// SC61860 machine code in a PC-1360 disk file (`SAVE M`). A `CSAVE M` tape image is
    /// [`Content::Pc1403Machine`]: the two machines write the same.
    Pc1360Machine,
    /// Tokenized BASIC in a PC-1245 or PC-125x tape image (`.tap`: tape ID 20 or 21).
    Pc1250Basic,
    /// SC61860 machine code in such a tape image (`CSAVE M`, tape ID 26).
    Pc1250Machine,
    /// Variables saved by `PRINT#` in such a tape image (tape ID 24).
    Pc1250Data,
    /// Plain UTF-8 text that is not a BASIC listing or marker format (assembler
    /// source, config files, …). Every character maps to the Sharp (CP437) set.
    Text,
    /// Anything else: binary data, or text with characters outside the Sharp set.
    Unknown,
}

impl Content {
    /// Tokenized BASIC behind a header or in a tape or disk file.
    pub fn is_basic(self) -> bool {
        matches!(
            self,
            Content::Ce158Basic
                | Content::Pc1600Basic
                | Content::Pc1403Basic
                | Content::Pc1360Basic
                | Content::Pc1250Basic
        )
    }

    /// Machine code behind a header or in a tape or disk file.
    pub fn is_machine(self) -> bool {
        matches!(
            self,
            Content::Ce158Machine
                | Content::Pc1600Machine
                | Content::Pc1403Machine
                | Content::Pc1360Machine
                | Content::Pc1250Machine
        )
    }

    /// Variables of `PRINT#` in a tape image.
    pub fn is_tape_data(self) -> bool {
        matches!(self, Content::Pc1403Data | Content::Pc1250Data)
    }

    /// The series of an SC61860 computer's tape or disk file, else `None`.
    pub fn tape_series(self) -> Option<crate::pc1403::tape::Series> {
        use crate::pc1403::tape::Series;
        match self {
            Content::Pc1403Basic | Content::Pc1403Machine | Content::Pc1403Data => Some(Series::New),
            Content::Pc1360Basic | Content::Pc1360Machine => Some(Series::Pc1360),
            Content::Pc1250Basic | Content::Pc1250Machine | Content::Pc1250Data => Some(Series::Old),
            _ => None,
        }
    }

    /// What it is, as a message.
    pub fn term(self) -> Message {
        match self {
            Content::AsciiBasic => msg::content_listing(),
            Content::Ce158Basic => msg::content_basic_ce158(),
            Content::Pc1600Basic => msg::content_basic_pc1600(),
            Content::Ce158Machine => msg::content_machine_ce158(),
            Content::Pc1600Machine => msg::content_machine_pc1600(),
            Content::Ce158Reserve => msg::content_reserve(),
            Content::Ce158Variables => msg::content_variables(),
            Content::Pc1403Basic => msg::content_basic_pc1403(),
            Content::Pc1403Machine => msg::content_machine_pc1403(),
            Content::Pc1403Data => msg::content_data_pc1403(),
            Content::Pc1360Basic => msg::content_basic_pc1360(),
            Content::Pc1360Machine => msg::content_machine_pc1360(),
            Content::Pc1250Basic => msg::content_basic_pc1250(),
            Content::Pc1250Machine => msg::content_machine_pc1250(),
            Content::Pc1250Data => msg::content_data_pc1250(),
            Content::Text => msg::content_text(),
            Content::Unknown => msg::content_unknown(),
        }
    }
}

pub fn detect(data: &[u8]) -> Content {
    detect_from_header(header::find(data).as_ref(), data)
}

/// Same as [`detect`], but for a caller that has already located the header (or knows
/// there isn't one) and wants to avoid re-scanning `data` for the header magic.
pub fn detect_from_header(header: Option<&header::ParsedHeader>, data: &[u8]) -> Content {
    if let Some(h) = header {
        return match h.device {
            Device::Pc1500 => match h.file_type {
                FileType::Basic => Content::Ce158Basic,
                FileType::Machine => Content::Ce158Machine,
                FileType::Reserve => Content::Ce158Reserve,
                FileType::Variables => Content::Ce158Variables,
            },
            Device::Pc1600 => match h.file_type {
                FileType::Basic => Content::Pc1600Basic,
                FileType::Machine => Content::Pc1600Machine,
                // No PC-1600 header ever decodes to these -- header::pc1600_file_type
                // never maps a type byte to them.
                FileType::Reserve | FileType::Variables => {
                    unreachable!("PC-1600 headers never decode to Reserve/Variables")
                }
            },
            _ => unreachable!("header::find returns only CE-158 and PC-1600 headers"),
        };
    }
    if let Some(series) = crate::pc1403::disk::series(data) {
        use crate::pc1403::{disk::DiskFile, tape::Series};
        return match (crate::pc1403::disk::parse(data), series) {
            (Ok(DiskFile::Machine { .. }), Series::Pc1360) => Content::Pc1360Machine,
            (Ok(DiskFile::Machine { .. }), _) => Content::Pc1403Machine,
            (Ok(_), Series::Pc1360) => Content::Pc1360Basic,
            (Ok(_), _) => Content::Pc1403Basic,
            (Err(_), _) => Content::Unknown,
        };
    }
    if crate::pc1403::tape::looks_like_tape(data) {
        use crate::pc1403::tape::{Series, TapeType};
        return match TapeType::from_id_series(data[0]) {
            Some((TapeType::Machine, Series::Old)) => Content::Pc1250Machine,
            Some((TapeType::Data, Series::Old)) => Content::Pc1250Data,
            Some((_, Series::Old)) => Content::Pc1250Basic,
            Some((TapeType::Machine, _)) => Content::Pc1403Machine,
            Some((TapeType::Data, _)) => Content::Pc1403Data,
            Some((_, Series::Pc1360)) => Content::Pc1360Basic,
            _ => Content::Pc1403Basic,
        };
    }
    let first_line = first_non_blank_line(data);
    if first_line
        .as_deref()
        .is_some_and(|l| l.starts_with(crate::reserve::MARKER))
    {
        Content::Ce158Reserve
    } else if first_line
        .as_deref()
        .is_some_and(|l| l.starts_with(crate::variables::MARKER))
    {
        Content::Ce158Variables
    } else if looks_like_ascii_basic(data) {
        Content::AsciiBasic
    } else if looks_like_text(data) {
        Content::Text
    } else {
        Content::Unknown
    }
}

/// The first non-blank line of `data` decoded as CP437 text, or `None` if `data` isn't
/// decodable as plain text at all (contains binary control bytes).
fn first_non_blank_line(data: &[u8]) -> Option<String> {
    if has_binary_controls(data) {
        return None;
    }
    let text = crate::cp437::decode(data);
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_string)
}

/// Control bytes other than TAB/LF/CR/SUB, i.e. the data is binary, not text.
pub(crate) fn has_binary_controls(data: &[u8]) -> bool {
    data.iter()
        .any(|&b| b < 0x20 && !matches!(b, 0x09 | 0x0A | 0x0D | 0x1A))
}

fn looks_like_ascii_basic(data: &[u8]) -> bool {
    if has_binary_controls(data) {
        return false;
    }
    // A DOS/PC-1600 end-of-file byte ends the listing.
    let text = crate::cp437::decode(crate::text::before_eof(data));
    let mut checked = 0usize;
    let mut matched = 0usize;
    let mut any_padded = false;
    let mut increasing = true;
    let mut last_number: Option<u32> = None;
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        checked += 1;
        if let Some(l) = parse_basic_line(line.trim_end()) {
            matched += 1;
            any_padded |= l.padded;
            if last_number.is_some_and(|n| l.number <= n) {
                increasing = false;
            }
            last_number = Some(l.number);
        }
        if checked == 5 {
            break;
        }
    }
    // Padded lines (`10    REM`) count only when the line numbers go up, as in a real
    // listing; a column of numbers in a data file doesn't do that.
    checked > 0 && matched >= checked.min(3) && (!any_padded || increasing)
}

/// Host text: valid UTF-8 (an optional BOM is ignored), no control bytes other than
/// TAB/LF/CR/SUB, and every character representable in the Sharp (CP437) set.
pub fn looks_like_text(data: &[u8]) -> bool {
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    let Ok(text) = std::str::from_utf8(data) else {
        return false;
    };
    !text.trim().is_empty()
        && text.chars().all(|c| {
            if (c as u32) < 0x20 {
                matches!(c, '\t' | '\n' | '\r' | '\u{1A}')
            } else {
                crate::cp437::to_byte(c).is_some()
            }
        })
}

/// A listing line: at most [`MAX_LINE_INDENT`] spaces/tabs, a line number, spaces or
/// tabs, then the statement — `^[ \t]{0,4}\d+[ \t]+\S`.
struct BasicLine {
    number: u32,
    /// More than one space/tab after the line number (`10    REM ...`, listings that line
    /// their statements up in a column). Such a line must not continue with a digit, and
    /// [`looks_like_ascii_basic`] only accepts it when the line numbers increase.
    padded: bool,
}

/// Parses a [`BasicLine`]. Deliberately strict: text wrongly taken for BASIC gets
/// tokenized by `put` and is destroyed, while a listing wrongly taken for text still works
/// (the PC-1600 `LOAD`s an ASCII program file) and `put -f binary` forces tokenization. So
/// a column of numbers (`      50        1 MARTIN`, a high-score file) must not pass. With a
/// single space, line numbers are not required to increase: `#SEGMENT` restarts them.
fn parse_basic_line(line: &str) -> Option<BasicLine> {
    let body = line.trim_start_matches([' ', '\t']);
    if line.len() - body.len() > MAX_LINE_INDENT {
        return None;
    }
    let digits = body.len() - body.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 {
        return None;
    }
    let after = &body[digits..];
    let stmt = after.trim_start_matches([' ', '\t']);
    let gap = after.len() - stmt.len();
    let first = stmt.chars().next()?;
    if gap == 0 || first.is_whitespace() {
        return None;
    }
    let padded = gap > 1;
    if padded && first.is_ascii_digit() {
        return None;
    }
    // Over-long numbers aren't line numbers; saturate so they never look increasing.
    let number = body[..digits].parse().unwrap_or(u32::MAX);
    Some(BasicLine { number, padded })
}

/// Most leading whitespace before a line number: device listings right-align line
/// numbers up to 65279, i.e. at most 4 spaces.
const MAX_LINE_INDENT: usize = 4;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::header;

    #[test]
    fn ascii_listing() {
        assert_eq!(detect(b"10 PRINT \"HI\"\n20 END\n"), Content::AsciiBasic);
        assert_eq!(
            detect(b"10 PRINT \"HI\"\r\n20 END\r\n\x1A"),
            Content::AsciiBasic
        );
        assert_eq!(
            detect(b"   10 \"A\":CLEAR\n  20 GOTO 10\n"),
            Content::AsciiBasic
        );
    }

    #[test]
    fn not_basic() {
        assert_eq!(detect(b"hello world\nthis is prose\n"), Content::Text);
        assert_eq!(detect(&[0x00, 0x01, 0x02, 0x03]), Content::Unknown);
    }

    #[test]
    fn number_columns_are_text_not_basic() {
        // A game's high-score file (ATLANTIS.PUN): a number, many spaces, more fields.
        let pun = b"                 50                     1 MARTIN\r\n\x1A";
        assert_eq!(detect(pun), Content::Text);
        assert_eq!(detect(b"10  1 MARTIN\n"), Content::Text); // padded, then a digit
        assert_eq!(detect(b"30  PRINT\n20  END\n10  STOP\n"), Content::Text); // padded, decreasing
        assert_eq!(detect(b"     10 PRINT\n"), Content::Text); // indented more than 4
        assert_eq!(detect(b"65279 END\n"), Content::AsciiBasic);
        assert_eq!(detect(b"    10 PRINT\n"), Content::AsciiBasic);
        assert_eq!(detect(b"10\tPRINT\n"), Content::AsciiBasic);
        // #SEGMENT restarts line numbers; decreasing numbers are fine.
        assert_eq!(
            detect(b"10 GOSUB \"A\"\n20 END\n#SEGMENT\n10 \"A\" RETURN\n"),
            Content::AsciiBasic
        );
    }

    #[test]
    fn padded_listing() {
        // Statements lined up in a column (PC-1403 samples bljack.bas, maulwurf.bas).
        let bas = b"10    rem Black Jack\n20    clear :wait 50\n   40    B=1\n100   end\n";
        assert_eq!(detect(bas), Content::AsciiBasic);
        assert_eq!(
            detect(b"3140  \",\" clear\n3150  dim A(7)\n"),
            Content::AsciiBasic
        );
        assert_eq!(detect(b"10  PRINT\n"), Content::AsciiBasic);
        // CP437 (not UTF-8) listing with a padded line: pq.bas.
        assert_eq!(
            detect(b"4700  \"L\" input P:print \xFB(P)\r\n"),
            Content::AsciiBasic
        );
    }

    #[test]
    fn text_detection() {
        assert_eq!(
            detect("; Z80 source\n\tLD A,0 ; Grüße\r\n".as_bytes()),
            Content::Text
        );
        assert_eq!(detect("\u{FEFF}KEY=VALUE\n".as_bytes()), Content::Text);
        // Outside the Sharp character set -> not text.
        assert_eq!(detect("snow \u{2603}\n".as_bytes()), Content::Unknown);
        // CP437 bytes that are not valid UTF-8 are not host text.
        assert_eq!(detect(&[b'A', 0x81, b'\n']), Content::Unknown);
        assert_eq!(detect(b"  \n"), Content::Unknown);
    }

    #[test]
    fn tokenized_with_headers() {
        let mut ce = header::build(Device::Pc1500, Some("x"), 4);
        ce.extend_from_slice(&[0x00, 0x0A, 0x01, 0x0D]);
        assert_eq!(detect(&ce), Content::Ce158Basic);

        let mut p16 = header::build(Device::Pc1600, None, 4);
        p16.extend_from_slice(&[0x00, 0x0A, 0x01, 0x0D]);
        assert_eq!(detect(&p16), Content::Pc1600Basic);
    }

    #[test]
    fn headerless_tokenized_is_unknown() {
        // LineLengthTest.bin style: starts 00 0A 07 22 ...
        assert_eq!(
            detect(&[0x00, 0x0A, 0x07, 0x22, 0x41, 0x22, 0xF1, 0xB3, 0x30, 0x0D]),
            Content::Unknown
        );
    }

    #[test]
    fn headered_reserve_and_variables() {
        let h = header::build_header(header::BuildHeader {
            device: Device::Pc1500,
            file_type: FileType::Reserve,
            name: Some("x"),
            payload_len: 188,
            start_addr: 0,
            run_addr: 0,
        });
        assert_eq!(detect(&h), Content::Ce158Reserve);

        let h = header::build_header(header::BuildHeader {
            device: Device::Pc1500,
            file_type: FileType::Variables,
            name: Some("x"),
            payload_len: 12,
            start_addr: 0,
            run_addr: 0,
        });
        assert_eq!(detect(&h), Content::Ce158Variables);
    }

    #[test]
    fn headerless_marker_wins_over_ascii_basic_heuristic() {
        // A body that would otherwise look like a BASIC listing must not shadow the
        // marker line.
        let text = "; sde-reserve:1.0 pc1500\n\n[layer 1]\nlabel: 10 PRINT\nkey 1: 20 GOTO 10\n";
        assert_eq!(detect(text.as_bytes()), Content::Ce158Reserve);

        let text = "; sde-variables:1.0 pc1500\n; Count: 1\n10\n";
        assert_eq!(detect(text.as_bytes()), Content::Ce158Variables);
    }
}
