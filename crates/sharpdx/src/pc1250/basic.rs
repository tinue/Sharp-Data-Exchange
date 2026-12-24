//! PC-1245 / PC-125x BASIC lines: tokenize an ASCII listing into the bytes these machines keep in
//! their program area, and de-tokenize them back.
//!
//! Line format (old series, PC-1403-Ref `Shared/BASIC-Program-Format.md`): the line number as `E0` +
//! its hundreds, then its tens and units as BCD (`E0 10` is line 10); the body; `00`. There is no
//! length byte. Lines go from 1 to 999. The output of [`tokenize_as`] is the lines only.
//!
//! The scanner follows the ROMs' tokenizer (PC-1250: 60B8, PC-1245: 6067; checked by running it,
//! `tests/fixtures/make_rom_tokenizer.py`):
//!
//! * Every keyword is one byte, matched in the ROM's table order as on the PC-1403, blanks inside
//!   it skipped; a dot takes the first entry that starts with the letters typed.
//! * `>=`, `<=` and `<>` are 82, 83 and 84 if no blank stands between the two signs. They are not
//!   in the keyword table. `> =` stays two characters, and is listed that way.
//! * Outside strings, blanks are dropped. After a typed `REM` the blanks right behind it are
//!   dropped, the others kept. A `:` behind the line number stays.
//! * The machines have only capitals: small letters become capitals outside strings, and are
//!   refused in strings and after `REM`.
//! * Characters have a code of their own ([`char_to_byte`]): `A` is 51, a blank 11.
//! * The exponent sign of the EXP key is a character of its own, 4B, listed as `ᴇ`. A typed letter
//!   E is stored as the letter, in `1E5` too; [`letter_exponents`] finds the lines to warn about.
//!
//! The PC-1252 and PC-1253 only run programs made on another machine and have no tokenizer; here
//! they follow the PC-1250's rules with the keywords their ROM knows.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::bail;
use crate::keywords::{Keyword, Kind};
use crate::message::{msg, Context, Result};
use crate::pc1360::basic::match_name;
use crate::pc1403::basic::{is_blank, Line, END_MARKER};
use crate::registry::Device;

/// The highest line number: three digits.
pub const MAX_LINE_NUMBER: u32 = 999;
/// The byte that ends a line.
pub const LINE_END: u8 = 0x00;
const REM: u8 = 0xD3;

/// The comparisons of two signs that have a code of their own.
const PAIRS: [(u8, [char; 2]); 3] = [(0x82, ['>', '=']), (0x83, ['<', '=']), (0x84, ['<', '>'])];

/// The characters that are neither digits nor letters.
const SIGNS: [(u8, char); 29] = [
    (0x11, ' '),
    (0x12, '"'),
    (0x13, '?'),
    (0x14, '!'),
    (0x15, '#'),
    (0x16, '%'),
    (0x17, '¥'),
    (0x18, '$'),
    (0x19, 'π'),
    (0x1A, '√'),
    (0x1B, ','),
    (0x1C, ';'),
    (0x1D, ':'),
    (0x1E, '@'),
    (0x1F, '&'),
    (0x30, '('),
    (0x31, ')'),
    (0x32, '>'),
    (0x33, '<'),
    (0x34, '='),
    (0x35, '+'),
    (0x36, '-'),
    (0x37, '*'),
    (0x38, '/'),
    (0x39, '^'),
    (0x4A, '.'),
    (EXPONENT, 'ᴇ'),
    (0x4C, '█'),
    (0x4D, '~'),
];
/// The cursor, which a program can hold too.
const UNDERSCORE: u8 = 0x4E;
const EXPONENT: u8 = 0x4B;

/// The byte these machines store for `c`, or `None` if they have no such character. `\` is read
/// as `¥`.
pub fn char_to_byte(c: char) -> Option<u8> {
    match c {
        '0'..='9' => Some(0x40 + (c as u8 - b'0')),
        'A'..='Z' => Some(0x51 + (c as u8 - b'A')),
        '\\' => char_to_byte('¥'),
        '_' => Some(UNDERSCORE),
        _ => SIGNS.iter().find(|&&(_, ch)| ch == c).map(|&(b, _)| b),
    }
}

/// The character for byte `b` outside the tokens, or `None`.
pub fn byte_to_char(b: u8) -> Option<char> {
    match b {
        0x40..=0x49 => Some((b - 0x40 + b'0') as char),
        0x51..=0x6A => Some((b - 0x51 + b'A') as char),
        UNDERSCORE => Some('_'),
        _ => SIGNS.iter().find(|&&(x, _)| x == b).map(|&(_, c)| c),
    }
}

fn name(device: Device) -> &'static str {
    crate::decide::computer_name(device)
}

/// Tokenize a listing for `device`, a computer of this series. Lines that don't start with a line
/// number are skipped, as for the other machines; one without a body deletes its line.
pub fn tokenize_as(device: Device, listing: &str) -> Result<Vec<u8>> {
    let mut lines: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
    for (i, raw) in listing.lines().flat_map(|l| l.split('\r')).enumerate() {
        let chars: Vec<char> = raw.trim_end_matches('\u{1A}').chars().collect();
        let start = chars.iter().take_while(|c| c.is_whitespace()).count();
        if !chars.get(start).is_some_and(char::is_ascii_digit) {
            continue;
        }
        let (number, len) = line_number(&chars[start..]);
        if !(1..=MAX_LINE_NUMBER).contains(&number) {
            let digits: String = chars[start..start + len].iter().filter(|c| !is_blank(**c)).collect();
            bail!(msg::basic_line_number(i + 1, digits, MAX_LINE_NUMBER, name(device)));
        }
        let body = scan_body(device, &chars[start + len..])
            .map_err(|(at, c)| msg::basic_character(i + 1, start + len + at + 1, c as u32, c, name(device)))?;
        if body.is_empty() {
            lines.remove(&number);
        } else {
            lines.insert(number, body);
        }
    }
    let mut out = Vec::new();
    for (number, body) in lines {
        let (hundreds, rest) = ((number / 100) as u8, (number % 100) as u8);
        out.extend_from_slice(&[0xE0 + hundreds, rest / 10 << 4 | rest % 10]);
        out.extend_from_slice(&body);
        out.push(LINE_END);
    }
    Ok(out)
}

/// The line number (digits, blanks between them skipped) and where the body starts.
fn line_number(chars: &[char]) -> (u32, usize) {
    let end = chars.iter().take_while(|c| c.is_ascii_digit() || is_blank(**c)).count();
    let digits = chars[..end].iter().filter_map(|c| c.to_digit(10));
    (digits.fold(0u32, |n, d| n.saturating_mul(10).saturating_add(d)), end)
}

/// The keyword the ROM takes at the start of `text`, and how many characters it consumed.
fn match_keyword(device: Device, text: &[char]) -> Option<(&'static Keyword, usize)> {
    let capital = |c: char| c.to_ascii_uppercase();
    let first = capital(*text.first()?);
    device
        .keyword_set()
        .iter()
        .filter(|k| k.name.starts_with(first))
        .find_map(|k| match_name(capital, k.name, text, 0).map(|used| (k, used)))
}

/// One line's body as stored. `Err((index, char))` for a character the machine does not have.
fn scan_body(device: Device, chars: &[char]) -> Result<Vec<u8>, (usize, char)> {
    let store = |i: usize, c: char| char_to_byte(c).ok_or((i, c));
    let mut out = Vec::with_capacity(chars.len());
    let mut in_string = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_string {
            out.push(store(i, if c == '\t' { ' ' } else { c })?);
            in_string = c != '"';
            i += 1;
        } else if is_blank(c) {
            i += 1;
        } else if let Some((code, _)) = PAIRS.iter().find(|(_, p)| chars[i..].starts_with(p)) {
            out.push(*code);
            i += 2;
        } else if let Some((kw, used)) = match_keyword(device, &chars[i..]) {
            out.push(kw.code as u8);
            i += used;
            if kw.code as u8 == REM {
                i += chars[i..].iter().take_while(|c| is_blank(**c)).count();
                for (k, &c) in chars.iter().enumerate().skip(i) {
                    out.push(store(k, if c == '\t' { ' ' } else { c })?);
                }
                break;
            }
        } else {
            out.push(store(i, c.to_ascii_uppercase())?);
            in_string = c == '"';
            i += 1;
        }
    }
    Ok(out)
}

/// The numbers of the lines with a number like `1E5`, whose E is stored as the letter (as the
/// machine stores a typed one), not as the exponent sign. Empty for a listing with an error.
pub fn letter_exponents(device: Device, listing: &str) -> Vec<u16> {
    let Ok(stored) = tokenize_as(device, listing) else {
        return Vec::new();
    };
    let digit = |b: Option<&u8>| b.is_some_and(|b| (0x40..=0x49).contains(b));
    let (e, plus, minus, hex) = (0x55, 0x35, 0x36, 0x1F);
    let found = |body: &[u8]| {
        let mut in_string = false;
        for (i, &b) in body.iter().enumerate() {
            match b {
                REM if !in_string => return false,
                0x12 => in_string = !in_string,
                _ if in_string || b != e => {}
                _ => {
                    let before = body[..i].iter().rev();
                    let number = before.clone().take_while(|b| (0x40..=0x4A).contains(*b)).count();
                    let word = before.clone().take_while(|b| (0x40..=0x6A).contains(*b)).count();
                    let is_hex = before.clone().nth(word) == Some(&hex);
                    // `A1E5` is a name with digits, not a number.
                    let next = body.get(i + 1);
                    let power = digit(next) || matches!(next, Some(n) if [plus, minus].contains(n)) && digit(body.get(i + 2));
                    if number > 0 && number == word && !is_hex && power {
                        return true;
                    }
                }
            }
        }
        false
    };
    let lines = split_lines(&stored).unwrap_or_default();
    lines.into_iter().filter(|(_, body)| found(body)).map(|(n, _)| n).collect()
}

/// The lines of a program area: each line's number and body without the `00`. It may start with
/// the `FF` start marker, and ends at its end or at an `FF` (RAM) or `F0` (tape).
fn split_lines(data: &[u8]) -> Result<Vec<(u16, &[u8])>> {
    let mut pos = usize::from(data.len() > 1 && data[0] == END_MARKER && data[1] != END_MARKER);
    let mut lines = Vec::new();
    while pos < data.len() && !matches!(data[pos], END_MARKER | 0xF0) {
        let Some(number) = data.get(pos..pos + 2).and_then(|b| stored_number(b[0], b[1])) else {
            bail!(msg::basic_bcd_line_number(pos));
        };
        let body = &data[pos + 2..];
        let Some(len) = body.iter().position(|&b| b == LINE_END) else {
            bail!(msg::basic_no_line_end_pc1250(number, pos));
        };
        lines.push((number, &body[..len]));
        pos += 2 + len + 1;
    }
    Ok(lines)
}

/// The line number of its two stored bytes: `E0`–`E9`, then BCD.
pub(crate) fn stored_number(hi: u8, lo: u8) -> Option<u16> {
    let (tens, units) = (lo >> 4, lo & 0x0F);
    ((0xE0..=0xE9).contains(&hi) && tens < 10 && units < 10)
        .then(|| u16::from(hi - 0xE0) * 100 + u16::from(tens) * 10 + u16::from(units))
}

/// True if `data` is a bare program of this series: whole lines in rising order that hold only
/// what the machines have, between optional `FF` markers.
pub fn is_bare_program(data: &[u8]) -> bool {
    let Ok(lines) = split_lines(data) else {
        return false;
    };
    let markers = data.iter().take(1).chain(data.iter().rev().take(2)).filter(|b| **b == END_MARKER).count();
    let length: usize = lines.iter().map(|(_, b)| b.len() + 3).sum();
    !lines.is_empty()
        && length + markers >= data.len()
        && lines.windows(2).all(|w| w[0].0 < w[1].0)
        && crate::decide::COMPUTERS
            .into_iter()
            .any(|d| d.is_old_series() && lines.iter().all(|(_, b)| detokenize_body(d, b).is_ok()))
}

/// De-tokenize program lines for `device`: a token or character it does not have is an error.
pub fn detokenize_as(device: Device, payload: &[u8]) -> Result<Vec<Line>> {
    split_lines(payload)?
        .into_iter()
        .map(|(number, body)| {
            let text = detokenize_body(device, body).with_context(|| msg::basic_line(number))?;
            Ok(Line { number, text })
        })
        .collect()
}

/// [`detokenize_as`] as a listing, each line followed by `eol`.
pub fn detokenize_to_text_as(device: Device, payload: &[u8], eol: crate::LineEnding) -> Result<String> {
    let mut s = String::new();
    for line in detokenize_as(device, payload)? {
        write!(s, "{line}{}", eol.as_str()).expect("writing to a String");
    }
    Ok(s)
}

fn detokenize_body(device: Device, body: &[u8]) -> Result<String> {
    let char_at = |i: usize| byte_to_char(body[i]).ok_or_else(|| msg::basic_unknown_byte(body[i], i, name(device)));
    let mut s = String::new();
    let mut in_string = false;
    let mut i = 0;
    while i < body.len() {
        let b = body[i];
        i += 1;
        if in_string {
            s.push(char_at(i - 1)?);
            in_string = b != 0x12;
            continue;
        }
        if let Some((_, pair)) = PAIRS.iter().find(|(code, _)| *code == b) {
            separate_signs(&mut s, body, i - 1, pair[0]);
            s.extend(pair);
            continue;
        }
        let Some(kw) = device.keyword_set().iter().find(|k| k.code == u16::from(b)) else {
            let c = char_at(i - 1)?;
            separate_signs(&mut s, body, i - 1, c);
            s.push(c);
            in_string = b == 0x12;
            continue;
        };
        if s.chars().last().is_some_and(|c| c.is_ascii_alphanumeric() || "$\").".contains(c)) {
            s.push(' ');
        }
        s.push_str(kw.name);
        let next = body.get(i).and_then(|&n| byte_to_char(n));
        let tight = |c: char| ":,;)".contains(c) || (c == '(' && kw.kind == Kind::Function);
        // A blank behind REM is not stored, so one can always stand there.
        if i < body.len() && !next.is_some_and(tight) {
            s.push(' ');
        }
        if b == REM {
            for k in i..body.len() {
                s.push(char_at(k)?);
            }
            break;
        }
    }
    Ok(s)
}

/// A blank between two signs stored as characters that would read as one comparison: `> =`.
fn separate_signs(s: &mut String, body: &[u8], at: usize, c: char) {
    let before = at.checked_sub(1).and_then(|k| byte_to_char(body[k]));
    if before.is_some_and(|p| PAIRS.iter().any(|(_, pair)| *pair == [p, c])) {
        s.push(' ');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: Device = Device::Pc1250;

    fn list(lines: &[u8]) -> String {
        detokenize_to_text_as(D, lines, crate::LineEnding::Lf).unwrap()
    }

    /// Sharp's own example (SHARP-1250A-TAPE p. 12) and Laue's PC-1251 dump.
    #[test]
    fn line_format() {
        assert_eq!(tokenize_as(D, "10 INPUT A,B\n").unwrap(), [0xE0, 0x10, 0xC2, 0x51, 0x1B, 0x52, 0x00]);
        assert_eq!(tokenize_as(D, "40 GOTO 20\n").unwrap(), [0xE0, 0x40, 0xD7, 0x42, 0x40, 0x00]);
        assert_eq!(tokenize_as(D, "999 END\n1 END\n").unwrap()[..2], [0xE0, 0x01]);
        for refused in ["0 END", "1000 END", "10 A$=\"a\"", "10 REM é"] {
            assert!(tokenize_as(D, refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn every_character_has_one_code() {
        let codes: Vec<u8> = (0..=0xFF).filter(|&b| byte_to_char(b).is_some()).collect();
        assert_eq!(codes.len(), 10 + 26 + SIGNS.len() + 1);
        for b in codes {
            assert_eq!(char_to_byte(byte_to_char(b).unwrap()), Some(b));
            assert!(D.keyword_set().iter().all(|k| k.code != u16::from(b)));
        }
    }

    #[test]
    fn comparisons_list_back() {
        for src in ["10 A=B>=C\n", "10 A=B> =C\n", "10 A=B=>C\n", "10 A=B< >=C\n", "10 A=B<>=C\n"] {
            let stored = tokenize_as(D, src).unwrap();
            assert_eq!(list(&stored), src);
        }
    }

    #[test]
    fn exponents() {
        let found = |src: &str| letter_exponents(D, src);
        assert_eq!(found("10 A=1E5\n20 A=2.5E-3\n30 A=1ᴇ5\n40 A=&1E5\n50 REM 1E5\n60 A$=\"1E5\"\n70 A1E5=1\n"), [10, 20]);
    }

    #[test]
    fn bare_programs() {
        let lines = tokenize_as(D, "10 PRINT 1\n20 END\n").unwrap();
        let marked = [&[0xFF][..], &lines, &[0xFF]].concat();
        assert!(is_bare_program(&lines) && is_bare_program(&marked));
        assert!(!crate::pc1403::basic::is_bare_program(&lines));
        assert!(!is_bare_program(&lines[..lines.len() - 1]));
        assert!(!is_bare_program(&[0xFF, 0xFF]));
        assert!(!is_bare_program(&crate::pc1403::basic::tokenize("10 PRINT 1\n").unwrap()));
    }
}
