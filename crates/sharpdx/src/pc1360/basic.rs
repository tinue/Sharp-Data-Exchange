//! PC-1360 BASIC lines: tokenize an ASCII listing into the bytes the PC-1360 keeps in its
//! program area, and de-tokenize them back.
//!
//! The line format is the new series' ([`crate::pc1403::basic`]): line number 2 bytes high
//! first, a length byte, the body, `0D`; no `FF` markers in the output of [`tokenize`].
//! Every keyword is two bytes, `FE` and the code (`PRINT` is `FE 60`).
//!
//! The scanner follows the PC-1360 ROM's tokenizer (`TOKENIZE_L` at B0:548A, the keyword
//! search `KW_FIND` at B0:55ED, the line-number reader B3:5493), checked against the ROM
//! running in Calc-U-1403 (`tests/fixtures/pc1360/README.md`). As on the PC-1403:
//!
//! * The line number is the leading digits, spaces between them skipped; 1–65279. One `:`
//!   right after it is dropped. An empty body deletes the line; lines are kept in order.
//! * Outside strings and after `REM`, spaces are dropped. A keyword is tried at every letter
//!   `A`–`Z`, the letter's records in the ROM's table order; blanks inside a keyword are
//!   skipped; a keyword is taken as soon as its whole name has matched (`TOTAL` is `TO` +
//!   `TAL`); a dot takes the first record that starts with the letters typed so far
//!   (`DE.` is `DEGREE`), a complete name before the dot keeps the dot (`PI.`).
//!
//! What the PC-1360 does differently:
//!
//! * Small letters are never a keyword, and outside strings they stay small (`print x` is
//!   stored as the letters `printx`).
//! * Every blank after `REM` is dropped: `REM  X` stores `X`.
//! * `OPEN` followed by `$` (blanks between allowed) is `OPEN$` (`FE E8`).
//! * Line numbers are compiled: behind `GOTO`, `GOSUB`, `THEN`, `RESTORE`, `ARUN` and
//!   `AUTOGOTO` a number 1–65279 (blanks inside skipped) followed by `,`, `:` or the end of
//!   the line is stored as `1F`, high byte, low byte. Behind `GOTO` and `GOSUB` also each
//!   number after a `,`, until a `:` or `DATA`. `DATA GOTO 10` is compiled too; strings and
//!   `REM` text are not. Anything else stays digits (`GOTO 10+1`, `GOTO 0`, `GOTO 65280`).
//! * A tokenized body holds at most 78 bytes (the ROM gives ERROR 3 beyond).
//! * Characters: ASCII 20–7E, and `π` (FB) and `√` (FC), what SHIFT I and SHIFT O store.
//!
//! The eight words of the kanji model (table `Pc1360K`) are skipped by the PC-1360's keyword
//! search; [`tokenize_kanji`] (the PC-1360K) takes them. The de-tokenizer always names them,
//! as the ROM's `LIST` does.
//!
//! The PC-1475 ([`Model::Pc1475`]) stores its lines the same way, with its own keywords
//! (`PC1475_SET`; checked with its ROM's own tokenizer, `tests/fixtures/make_rom_tokenizer.py`).
//! What it does differently:
//!
//! * Small letters count as capitals outside strings and `REM` text.
//! * `HEX` followed by `$` is `HEX$` (`FE F2`). Blanks before the `$` of `HEX$` and `OPEN$` are
//!   skipped only after the whole word: `OP. $` is `OPEN` and `$`.
//! * A line may have 80 bytes, the digits of its number and the `0D` included.
//! * Characters: the PC-1403's `♠ ♥ ♦ ♣ ■ □` as well.
//! * Its keyword search has a bug that is not copied: behind the words with W it runs on to the
//!   one with X without comparing the first letter, so `W OR 1` becomes `XOR 1`. Here `W` stays a
//!   letter, and [`read_as_xor`] finds the lines to warn about.
//!
//! The listing follows the ROM's `LIST` (and `SAVE …,A`): a space before each keyword unless
//! the line starts there or a space is already there, a space after it unless the line ends,
//! compiled line numbers in decimal. `π` and `√` are written as those characters (the ROM
//! spells them ` PI ` and ` SQR `, which would read back as keywords).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::bail;
use crate::message::{msg, Context, Result};

use crate::keywords::{Keyword, Kind, PC1360K_SET, PC1360_SET, PC1475_SET};
use crate::registry::Device;
use crate::pc1403::basic::{is_blank, line_number, split_lines, Line, CR, END_MARKER, MAX_LINE_NUMBER};

/// The prefix byte of every keyword.
pub const FE_PREFIX: u8 = 0xFE;
/// The byte before a compiled line number (then high, low).
pub const LINE_NUMBER_PREFIX: u8 = 0x1F;
/// The most bytes a tokenized body may have on the PC-1360.
pub const MAX_BODY: usize = 78;
/// The most bytes a line may have on the PC-1475: the digits of its number, the body, the `0D`.
pub const MAX_LINE_PC1475: usize = 80;

/// Which machine's BASIC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// PC-1360 / PC-1365.
    Pc1360,
    /// PC-1360K / PC-1365K: its keyword search also takes the eight kanji words.
    Pc1360K,
    /// PC-1475.
    Pc1475,
}

impl Model {
    /// The model of a device whose programs are in this format, or `None`.
    pub fn of(device: Device) -> Option<Model> {
        match device {
            Device::Pc1360 => Some(Model::Pc1360),
            Device::Pc1360K => Some(Model::Pc1360K),
            Device::Pc1475 => Some(Model::Pc1475),
            _ => None,
        }
    }

    /// The machine's name in messages.
    fn name(self) -> &'static str {
        if self == Model::Pc1475 { "PC-1475" } else { "PC-1360" }
    }

    /// The letter as the tokenizer compares and stores it outside strings.
    fn letter(self, c: char) -> char {
        if self == Model::Pc1475 { c.to_ascii_uppercase() } else { c }
    }

    /// The code of the longer word that `code` and a `$` behind it make: `OPEN$`, `HEX$`.
    fn with_dollar(self, code: u8) -> Option<u8> {
        match code {
            OPEN => Some(OPEN_DOLLAR),
            HEX if self == Model::Pc1475 => Some(HEX_DOLLAR),
            _ => None,
        }
    }

    /// The byte this machine stores for `c`, or `None` if it has no such character.
    pub fn char_to_byte(self, c: char) -> Option<u8> {
        match self {
            Model::Pc1475 => crate::pc1403::basic::char_to_byte(c),
            _ => char_to_byte(c),
        }
    }

    /// The character for byte `b` outside the tokens, or `None`.
    pub fn byte_to_char(self, b: u8) -> Option<char> {
        match self {
            Model::Pc1475 => crate::pc1403::basic::byte_to_char(b),
            _ => byte_to_char(b),
        }
    }
}

const REM: u8 = 0x59;
const OPEN: u8 = 0x21;
const OPEN_DOLLAR: u8 = 0xE8;
/// The PC-1475's.
const HEX: u8 = 0x85;
const HEX_DOLLAR: u8 = 0xF2;
const DATA: u8 = 0x5E;
const GOTO: u8 = 0x2B;
const GOSUB: u8 = 0x62;
/// Keywords behind which one line number is compiled (GOTO and GOSUB also take a list).
const LINE_NUMBER_AFTER: [u8; 6] =
    [GOTO, GOSUB, 0x54 /* THEN */, 0x66 /* RESTORE */, 0x74 /* ARUN */, 0x75 /* AUTOGOTO */];

const PI: u8 = 0xFB;
const SQRT: u8 = 0xFC;

/// The byte the PC-1360 stores for `c`, or `None` if it has no such character.
pub fn char_to_byte(c: char) -> Option<u8> {
    match c {
        ' '..='~' => Some(c as u8),
        'π' => Some(PI),
        '√' => Some(SQRT),
        _ => None,
    }
}

/// The character for byte `b` outside the tokens, or `None`.
pub fn byte_to_char(b: u8) -> Option<char> {
    match b {
        0x20..=0x7E => Some(b as char),
        PI => Some('π'),
        SQRT => Some('√'),
        _ => None,
    }
}

struct Tables {
    /// Per first letter A–Z: the records in table order.
    by_letter: [Vec<&'static Keyword>; 26],
    /// Code (the byte after `FE`) -> keyword; for the PC-1360 the kanji words included.
    by_code: [Option<&'static Keyword>; 256],
}

fn tables(model: Model) -> &'static Tables {
    use std::sync::OnceLock;
    static CELLS: [OnceLock<Tables>; 3] = [const { OnceLock::new() }; 3];
    // Names for every code, the kanji model's too (the ROM's LIST does not skip them).
    let (set, named) = match model {
        Model::Pc1360 => (PC1360_SET, PC1360K_SET),
        Model::Pc1360K => (PC1360K_SET, PC1360K_SET),
        Model::Pc1475 => (PC1475_SET, PC1475_SET),
    };
    CELLS[model as usize].get_or_init(|| {
        let mut t = Tables { by_letter: Default::default(), by_code: [None; 256] };
        for kw in set {
            let first = kw.name.as_bytes()[0];
            assert!(first.is_ascii_uppercase(), "{} keyword {} must start with a letter", model.name(), kw.name);
            t.by_letter[(first - b'A') as usize].push(kw);
        }
        for kw in named {
            let [hi, lo] = kw.code.to_be_bytes();
            assert!(kw.len == 2 && hi == FE_PREFIX, "{} keyword {} has code {:04X}, not FE xx", model.name(), kw.name, kw.code);
            t.by_code[lo as usize] = Some(kw);
        }
        t
    })
}

/// The keyword the ROM takes at the start of `text` (an upper-case letter, on the PC-1475 any
/// letter), and how many characters it consumed (the dot of an abbreviation included).
fn match_keyword(model: Model, text: &[char]) -> Option<(&'static Keyword, usize)> {
    let first = model.letter(*text.first()?);
    if !first.is_ascii_uppercase() {
        return None;
    }
    let records = &tables(model).by_letter[(first as u8 - b'A') as usize];
    records.iter().find_map(|&kw| match_name(|c| model.letter(c), kw.name, text, 0).map(|used| (kw, used)))
}

/// How many characters of `text`, each read through `letter`, the ROMs' search takes for the
/// keyword `name`, comparing from the letter `from` on (the ones before it count as equal), or
/// `None`.
pub(crate) fn match_name(
    letter: impl Fn(char) -> char,
    name: &str,
    text: &[char],
    from: usize,
) -> Option<usize> {
    let name = name.as_bytes();
    let (mut j, mut k) = (from, from);
    loop {
        if k == name.len() {
            return Some(j);
        }
        while text.get(j).is_some_and(|c| is_blank(*c)) {
            j += 1;
        }
        let c = letter(*text.get(j)?);
        if c as u32 == name[k] as u32 {
            k += 1;
            j += 1;
        } else if c == '.' && k > 0 {
            return Some(j + 1);
        } else {
            return None;
        }
    }
}

/// Tokenize a listing (`\n`, `\r\n` or `\r` line ends) into PC-1360 program lines.
///
/// Lines that don't start with a line number are skipped, as are `#` and `//` comment
/// lines, like for the other machines.
pub fn tokenize(listing: &str) -> Result<Vec<u8>> {
    tokenize_as(Model::Pc1360, listing)
}

/// [`tokenize`] for the PC-1360K, whose keyword search also takes the eight kanji words.
pub fn tokenize_kanji(listing: &str) -> Result<Vec<u8>> {
    tokenize_as(Model::Pc1360K, listing)
}

/// [`tokenize`] for the given machine's BASIC.
pub fn tokenize_as(model: Model, listing: &str) -> Result<Vec<u8>> {
    Ok(scan(model, listing)?.0)
}

/// The numbers of the lines in which the PC-1475's own tokenizer takes a variable `W` for the `X`
/// of `XOR` (`W OR 1`, `WORK=1`): stored right here, they change on the machine as soon as one
/// is typed or edited there, or the listing is loaded as text. Empty for a listing with an error.
pub fn read_as_xor(listing: &str) -> Vec<u16> {
    scan(Model::Pc1475, listing).map(|(_, lines)| lines).unwrap_or_default()
}

/// The program lines, and the numbers of those for [`read_as_xor`].
fn scan(model: Model, listing: &str) -> Result<(Vec<u8>, Vec<u16>)> {
    let mut lines: BTreeMap<u16, Body> = BTreeMap::new();
    let text = crate::text::normalize_newlines(listing);
    for (idx, raw) in text.split('\n').enumerate() {
        let src_line = idx + 1;
        let line = raw.trim_start_matches(is_blank);
        if line.starts_with("//") || line.starts_with('#') {
            continue;
        }
        let chars: Vec<char> = line.chars().collect();
        if !chars.first().is_some_and(char::is_ascii_digit) {
            continue;
        }
        let (number, body_start) = line_number(&chars);
        if !(1..=MAX_LINE_NUMBER).contains(&number) {
            let digits: String = chars[..body_start].iter().filter(|c| c.is_ascii_digit()).collect();
            bail!(msg::basic_line_number(src_line, &digits, MAX_LINE_NUMBER, model.name()));
        }
        let number = number as u16;
        let body = scan_body(model, &chars[body_start..]).map_err(|(col, c)| {
            msg::basic_character(src_line, body_start + col + 1 + (raw.len() - line.len()), c as u32, c, model.name())
        })?;
        let length = body.bytes.len();
        if model == Model::Pc1475 {
            let whole = number.to_string().len() + length + 1;
            if whole > MAX_LINE_PC1475 {
                bail!(msg::basic_line_too_long_with_number(number, whole, model.name(), MAX_LINE_PC1475));
            }
        } else if length > MAX_BODY {
            bail!(msg::basic_line_too_long_pc1360(number, length, MAX_BODY));
        }
        if length == 0 {
            lines.remove(&number);
        } else {
            lines.insert(number, body);
        }
    }
    let mut out = Vec::new();
    let mut xor = Vec::new();
    for (number, body) in lines {
        out.extend_from_slice(&number.to_be_bytes());
        out.push((body.bytes.len() + 1) as u8);
        out.extend_from_slice(&body.bytes);
        out.push(CR);
        if body.read_as_xor {
            xor.push(number);
        }
    }
    Ok((out, xor))
}

/// A tokenized line body.
struct Body {
    bytes: Vec<u8>,
    /// The PC-1475 would read a `W` in it as the start of `XOR`.
    read_as_xor: bool,
}

#[derive(PartialEq)]
enum State {
    Normal,
    String,
    Rem,
}

/// The line number at `chars[i..]` as the ROM reads it behind `GOTO` and its kin: blanks
/// before and inside the digits skipped, 1–65279, followed (after blanks) by `,`, `:` or
/// the end of the line. The number and where the separator (or the end) is.
fn compiled_line_number(chars: &[char], mut i: usize) -> Option<(u16, usize)> {
    let mut value: u32 = 0;
    loop {
        match chars.get(i) {
            Some(c) if is_blank(*c) => {}
            Some(c @ '0'..='9') => {
                value = value * 10 + (*c as u32 - '0' as u32);
                if value > MAX_LINE_NUMBER {
                    return None;
                }
            }
            _ => break,
        }
        i += 1;
    }
    match chars.get(i) {
        None | Some(&',') | Some(&':') if value != 0 => Some((value as u16, i)),
        _ => None,
    }
}

/// One line's body as stored. `Err((index, char))` for a character the machine does not have.
fn scan_body(model: Model, chars: &[char]) -> Result<Body, (usize, char)> {
    let mut out = Vec::with_capacity(chars.len());
    let mut read_as_xor = false;
    let mut state = State::Normal;
    // Behind GOTO and GOSUB: a number after each ',' is a line number, until ':' or DATA.
    let mut list = false;
    let mut i = 0;
    let line_number_at = |out: &mut Vec<u8>, i: &mut usize| {
        if let Some((n, end)) = compiled_line_number(chars, *i) {
            out.push(LINE_NUMBER_PREFIX);
            out.extend_from_slice(&n.to_be_bytes());
            *i = end;
        }
    };
    while i < chars.len() {
        let c = chars[i];
        match state {
            State::String | State::Rem => {
                if c == '"' && state == State::String {
                    state = State::Normal;
                }
                out.push(model.char_to_byte(c).ok_or((i, c))?);
                i += 1;
            }
            State::Normal if is_blank(c) => i += 1,
            State::Normal if c == '"' => {
                out.push(b'"');
                state = State::String;
                i += 1;
            }
            State::Normal => match match_keyword(model, &chars[i..]) {
                Some((kw, used)) => {
                    i += used;
                    let mut code = kw.code as u8;
                    // The ROM reads one character past the name (skipping blanks) and steps
                    // back one: the blanks behind a keyword are gone before REM text starts
                    // and before OPEN's `$`.
                    let after = chars[i..].iter().take_while(|c| is_blank(**c)).count();
                    // Behind the dot of an abbreviation it has read nothing yet.
                    let apart = model == Model::Pc1475 && after > 0 && chars[i - 1] == '.';
                    if let Some(longer) = model.with_dollar(code) {
                        if !apart && chars.get(i + after) == Some(&'$') {
                            code = longer;
                            i += after + 1;
                        }
                    }
                    out.extend_from_slice(&[FE_PREFIX, code]);
                    match code {
                        REM => {
                            i += after;
                            state = State::Rem;
                        }
                        DATA => list = false,
                        _ if LINE_NUMBER_AFTER.contains(&code) => {
                            list |= code == GOTO || code == GOSUB;
                            line_number_at(&mut out, &mut i);
                        }
                        _ => {}
                    }
                }
                None => {
                    if model == Model::Pc1475 && matches!(c, 'W' | 'w') {
                        read_as_xor |= tables(model).by_letter[usize::from(b'X' - b'A')]
                            .iter()
                            .any(|kw| match_name(|c| model.letter(c), kw.name, &chars[i..], 1).is_some());
                    }
                    out.push(model.char_to_byte(model.letter(c)).ok_or((i, c))?);
                    i += 1;
                    match c {
                        ':' => list = false,
                        ',' if list => line_number_at(&mut out, &mut i),
                        _ => {}
                    }
                }
            },
        }
    }
    Ok(Body { bytes: out, read_as_xor })
}

/// De-tokenize PC-1360 program lines. `payload` may start with the `FF` start marker; it
/// ends at its end or at an `FF` where a line would start.
///
/// The listing tokenizes back to the same bytes for anything the PC-1360 itself stores
/// from typed lines.
pub fn detokenize(payload: &[u8]) -> Result<Vec<Line>> {
    detokenize_as(Model::Pc1360, payload)
}

/// [`detokenize`] for the given machine's BASIC: a token or character it does not have is an
/// error.
pub fn detokenize_as(model: Model, payload: &[u8]) -> Result<Vec<Line>> {
    lines_as(model, payload, false)
}

/// [`detokenize`] as a listing, each line followed by `eol`.
pub fn detokenize_to_text(payload: &[u8], eol: crate::LineEnding) -> Result<String> {
    detokenize_to_text_as(Model::Pc1360, payload, eol)
}

/// [`detokenize_to_text`] for the given machine's BASIC.
pub fn detokenize_to_text_as(model: Model, payload: &[u8], eol: crate::LineEnding) -> Result<String> {
    let mut s = String::new();
    for line in detokenize_as(model, payload)? {
        write!(s, "{line}{}", eol.as_str()).expect("writing to a String");
    }
    Ok(s)
}

/// The listing exactly as the PC-1360's `SAVE …,A` writes it: CR LF after each line,
/// `π` and `√` spelt ` PI ` and ` SQR ` like keywords, and a final `1A`.
pub fn rom_listing(payload: &[u8]) -> Result<Vec<u8>> {
    let mut s = String::new();
    for line in lines_as(Model::Pc1360, payload, true)? {
        write!(s, "{line}\r\n").expect("writing to a String");
    }
    let mut out = s.into_bytes();
    out.push(0x1A);
    Ok(out)
}

fn lines_as(model: Model, payload: &[u8], rom: bool) -> Result<Vec<Line>> {
    let start = usize::from(payload.len() > 1 && payload[0] == END_MARKER && payload[1] != END_MARKER);
    let (lines, _) = split_lines(payload, start)?;
    lines
        .into_iter()
        .map(|(number, body)| {
            let text = detokenize_body(model, body, rom).with_context(|| msg::basic_line(number))?;
            Ok(Line { number, text })
        })
        .collect()
}

fn detokenize_body(model: Model, body: &[u8], rom: bool) -> Result<String> {
    let t = tables(model);
    let byte_to_char = |b| model.byte_to_char(b);
    let no_char =
        |b: u8, at: usize| msg::basic_unknown_byte(b, at, model.name());
    let mut s = String::new();
    // A body starting with a digit or `:` would be read as part of the line number or lose
    // its colon; the ROM drops one `:` after the number, so write one more.
    if !rom && body.first().is_some_and(|b| b.is_ascii_digit() || *b == b':') {
        s.push(':');
    }
    // A word with the ROM's spaces around it: one before it unless the line starts or a
    // space is there, one after it unless the line ends.
    let word = |s: &mut String, name: &str, last: bool| {
        if !s.is_empty() && !s.ends_with(' ') {
            s.push(' ');
        }
        s.push_str(name);
        if !last {
            s.push(' ');
        }
    };
    // The plain text spaces keywords as the PC-1403's: a space before one after a letter,
    // digit, `$`, `"`, `)` or `.`; one after it unless `:` `,` `;` `)` or a function's `(`
    // follows (blanks can't set words apart anyway: the ROM skips them inside keywords).
    let plain = |s: &mut String, kw: &Keyword, next: Option<u8>| {
        if s.chars().last().is_some_and(|c| c.is_ascii_alphanumeric() || "$\").".contains(c)) {
            s.push(' ');
        }
        if model == Model::Pc1475 && next == Some(b'$') && model.with_dollar(kw.code as u8).is_some() {
            // Only the abbreviation keeps the two apart: `OP. $`.
            s.push_str(kw.abbrev);
            s.push('.');
        } else {
            s.push_str(kw.name);
        }
        let tight = |n: u8| b":,;)".contains(&n) || (n == b'(' && kw.kind == Kind::Function);
        if kw.code as u8 != REM && next.is_some_and(|n| !tight(n)) {
            s.push(' ');
        }
    };
    let mut i = 0;
    let mut in_string = false;
    // After REM every byte is a character (PI and SQR still spelled as words).
    let mut in_rem = false;
    while i < body.len() {
        let b = body[i];
        if rom && (b == PI || b == SQRT) {
            word(&mut s, if b == PI { "PI" } else { "SQR" }, i + 1 == body.len());
            i += 1;
            continue;
        }
        if in_rem {
            s.push(byte_to_char(b).ok_or_else(|| no_char(b, i))?);
            i += 1;
            continue;
        }
        if in_string {
            s.push(byte_to_char(b).ok_or_else(|| no_char(b, i))?);
            in_string = b != b'"';
            i += 1;
            continue;
        }
        match b {
            FE_PREFIX => {
                let Some(kw) = body.get(i + 1).and_then(|&lo| t.by_code[lo as usize]) else {
                    bail!(msg::basic_fe_token(i, model.name()));
                };
                i += 2;
                if rom {
                    word(&mut s, kw.name, i == body.len());
                } else {
                    plain(&mut s, kw, body.get(i).copied());
                }
                in_rem = kw.code as u8 == REM;
            }
            LINE_NUMBER_PREFIX => {
                let Some(&[hi, lo]) = body.get(i + 1..i + 3).map(|x| <&[u8; 2]>::try_from(x).unwrap()) else {
                    bail!(msg::basic_line_reference(i));
                };
                write!(s, "{}", u16::from_be_bytes([hi, lo])).expect("writing to a String");
                i += 3;
            }
            _ => {
                s.push(byte_to_char(b).ok_or_else(|| no_char(b, i))?);
                in_string = b == b'"';
                i += 1;
            }
        }
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(line: &str) -> Vec<u8> {
        let b = tokenize(&format!("10 {line}\n")).unwrap();
        assert_eq!(&b[..2], &[0x00, 0x0A]);
        assert_eq!(b[2] as usize, b.len() - 3);
        b[3..b.len() - 1].to_vec()
    }

    #[test]
    fn keywords_are_fe_pairs() {
        assert_eq!(body("PRINT 42:GOTO 10"), [0xFE, 0x60, b'4', b'2', b':', 0xFE, 0x2B, 0x1F, 0x00, 0x0A]);
        assert_eq!(body("OPEN$"), [0xFE, 0xE8]);
        assert_eq!(body("OPEN $"), [0xFE, 0xE8]);
        assert_eq!(body("REM  PRINT  X"), [0xFE, 0x59, b'P', b'R', b'I', b'N', b'T', b' ', b' ', b'X']);
        assert_eq!(body("print x"), *b"printx");
        assert_eq!(body("TOTAL=1"), [0xFE, 0x52, b'T', b'A', b'L', b'=', b'1']);
        assert_eq!(body("DE."), [0xFE, 0x26]);
        assert_eq!(body("PI."), [0xFE, 0xAE, b'.']);
    }

    #[test]
    fn line_numbers() {
        let ln = |n: u16| [0x1F, (n >> 8) as u8, n as u8];
        assert_eq!(body("GOTO 65279"), [&[0xFE, 0x2B][..], &ln(65279)].concat());
        assert_eq!(body("GOTO 65280"), [&[0xFE, 0x2B][..], b"65280"].concat());
        assert_eq!(body("GOTO 0"), [0xFE, 0x2B, b'0']);
        assert_eq!(body("GOTO 1 0 :A"), [&[0xFE, 0x2B][..], &ln(10), b":A"].concat());
        assert_eq!(body("GOTO 10+1"), [&[0xFE, 0x2B][..], b"10+1"].concat());
        assert_eq!(body("ON A GOTO 10,B"), [&[0xFE, 0x55, b'A', 0xFE, 0x2B][..], &ln(10), b",B"].concat());
        assert_eq!(body("RESTORE 10,2"), [&[0xFE, 0x66][..], &ln(10), b",2"].concat());
        assert_eq!(body("PRINT \"GOTO 10\""), [&[0xFE, 0x60][..], b"\"GOTO 10\""].concat());
        assert_eq!(
            body("ON A GOTO 10:GOTO 20,30"),
            [&[0xFE, 0x55, b'A', 0xFE, 0x2B][..], &ln(10), b":", &[0xFE, 0x2B], &ln(20), b",", &ln(30)].concat()
        );
    }

    #[test]
    fn kanji_words() {
        assert_eq!(body("KLEN"), [b'K', 0xFE, 0xD2]);
        assert_eq!(&tokenize_kanji("10 KLEN\n").unwrap()[3..5], &[0xFE, 0xD3]);
        let lines = detokenize(&[0, 10, 3, 0xFE, 0xD3, 13]).unwrap();
        assert_eq!(lines[0].text, "KLEN");
    }

    #[test]
    fn listing() {
        let src = "10 IF A=1 THEN 10:PRINT \"A\";B:REMx\n20 A=SQR 4:B=π\n";
        let toks = tokenize("10 IFA=1THEN10:PRINT\"A\";B:REM x\n20 A=SQR 4:B=π\n").unwrap();
        assert_eq!(detokenize_to_text(&toks, crate::LineEnding::Lf).unwrap(), src);
        assert_eq!(tokenize(src).unwrap(), toks);
        assert!(body(&"A".repeat(78)).len() == 78);
        assert!(tokenize(&format!("10 {}\n", "A".repeat(79))).is_err());
    }

    #[test]
    fn detokenize_errors() {
        assert!(detokenize(&[0, 10, 2, 0xFE, 13]).is_err());
        assert!(detokenize(&[0, 10, 3, 0x1F, 0, 13]).is_err());
        assert!(detokenize(&[0, 10, 2, 0x01, 13]).is_err());
    }
}
