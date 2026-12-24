//! PC-1403 BASIC lines: tokenize an ASCII listing into the bytes the PC-1403 keeps in its
//! program area, and de-tokenize them back.
//!
//! Line format (new series): line number 2 bytes high first, a length byte (the bytes
//! after it, the `0D` included), the body, `0D`. The output of [`tokenize`] is the lines
//! only: no `FF` start or end marker.
//!
//! The scanner follows the PC-1403 ROM's tokenizer (PC-1403-Ref `PC-140x-BASIC.md`,
//! "Keyword tables and abbreviations", and `Shared/BASIC-Program-Format.md`), checked
//! against the ROM running in Calc-U-1403 (`tests/fixtures/pc1403/README.md`):
//!
//! * The line number is the leading digits; spaces between them are skipped (`60 010 A`
//!   is line 60010). It must be 1–65279 (the ROM gives ERROR 4 otherwise). One `:` right
//!   after it is dropped (`20 :A` stores `A`).
//! * A line whose body is empty deletes that line, as typing it does; lines are kept in
//!   line-number order, a later line replacing an earlier one with the same number.
//! * Outside strings and after `REM`, spaces are dropped and lower case is stored as
//!   upper case.
//! * A keyword match is tried at every letter. The letter's entries are tried in the
//!   ROM's table order, the main table before the `EF` table; spaces inside a keyword
//!   are skipped. A keyword is taken as soon as its whole name has matched (no longest
//!   match: `TOTAL` is `TO` + `TAL`). A dot takes the first entry whose name starts with
//!   the letters typed so far (`DE.` is `DEGREE`); a word complete before the dot is
//!   stored as it is and the dot stays (`PI.` is `PI` + `.`).
//! * `DATA` lines are tokenized like any other; nothing is tokenized inside a string
//!   (`"` to `"` or the end of the line) or after `REM`.
//! * Characters: ASCII 20–7E, and the PC-1403's `♠ ♥ ♦ ♣ ■ □ π √` (F5–FC). `π` and `√`
//!   are what the SHIFT+EXP and √ keys store; the keywords `PI` and `SQR` are tokens.
//!
//! The PC-1401 and PC-1402 ([`Dialect::Pc1401`]) store their lines the same way and their
//! tokenizer follows the same rules (checked against their ROM in Calc-U-1403,
//! `tests/fixtures/pc1401/README.md`); they differ in what there is:
//!
//! * Keywords: the PC-1403's main table without `MDF`, `MERGE`, `OPEN`, `CLOSE`, `SAVE`,
//!   `LOAD` and `CHAIN`, and no `EF` table (`PC1401_SET`).
//! * Characters: 20–5F, `5C` shown as `¥` (`\` is read as `¥` as well), and `π` and `√`
//!   (FB, FC); no lower case, so lower case in a string or after `REM` is refused.
//!
//! The PC-1421 ([`Dialect::Pc1421`]) is a PC-1401 with financial BASIC (checked against its
//! ROM, `tests/fixtures/pc1421/README.md`):
//!
//! * Keywords: `PC1421_SET`, one byte each; `EF` is `FV`, not a prefix.
//! * `n` and `i`, the number of periods and the interest rate, are variables stored as the
//!   single bytes 6E and 69 (its keys n and i). In a listing, a lower-case `n` or `i` that
//!   stands alone (no letter right before or after it) is one of them; `N` and `I`, and
//!   lower case within a word (`print`), are letters as on the other machines. They are
//!   listed like keywords, with a space between them and a letter.
//! * `DAYSI` and `DAYSII` end in the Roman numerals Ⅰ and Ⅱ (7B, 7C), which its printer
//!   prints; a listing writes them with the letter I (`DAYSⅠ`, `DAYSⅡ` are read too).
//!   On the machine they come from their keys: its own letters D A Y S I stay letters.
//! * Characters: those of the PC-1401 without `π` (its keyboard has none), and `n`, `i`,
//!   `Ⅰ`, `Ⅱ`.
//!
//! The PC-1460 ([`Dialect::Pc1460`]) is a PC-1403 with 17 more keywords (`PC1460_SET`), the
//! PC-1260, PC-1261 and PC-1262 ([`Dialect::Pc1261`]) have the PC-1401's words but for a few,
//! and small letters in strings (both checked against their ROMs, `tests/fixtures/pc1460/` and
//! `pc1261/`). Each has a keyword that its table order hides behind a shorter one: the
//! tokenizer turns `OPEN` before a `$` into `OPEN$` (PC-1460), `MEM` before a `#` into `MEM#`
//! (PC-1261), after an abbreviation too (`OP.$`, `M.#`). Spaces between them are skipped after
//! the whole word (`OPEN $`), not after an abbreviation (`OP. $` is `OPEN` and `$`).
//! The PC-1261 stores small letters outside strings as they are, and stops there with ERROR 9
//! when it runs the line; here they become capitals, as on the other machines.
//!
//! Four more machines store their lines the same way, with the PC-1403's characters (checked
//! with their ROMs' own tokenizers, `tests/fixtures/make_rom_tokenizer.py`): the PC-1450
//! ([`Dialect::Pc1450`]), PC-1350 ([`Dialect::Pc1350`]), PC-2500 ([`Dialect::Pc2500`]) and PC-1425
//! ([`Dialect::Pc1425`], the only one of them with an `EF` table). All four have `OPEN$`. On the
//! PC-1350 only capitals make a keyword, and small letters stay as typed (`print x` is stored as
//! the letters `printx`).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::bail;
use crate::message::{msg, Context, Result};

use crate::keywords::{Keyword, Kind};
use crate::registry::Device;

/// Which machine's BASIC: the keywords and characters it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    /// PC-1403 / PC-1403H.
    Pc1403,
    /// PC-1401 / PC-1402.
    Pc1401,
    /// PC-1421: the PC-1401 with financial BASIC.
    Pc1421,
    /// PC-1460: the PC-1403 with more keywords.
    Pc1460,
    /// PC-1260 / PC-1261 / PC-1262.
    Pc1261,
    /// PC-1450 / EL-5520.
    Pc1450,
    /// PC-1350: only capitals make a keyword.
    Pc1350,
    /// PC-2500.
    Pc2500,
    /// PC-1425: the PC-1403 with more keywords.
    Pc1425,
}

impl Dialect {
    /// The dialect of a device whose programs are in this format, or `None`.
    pub fn of(device: Device) -> Option<Dialect> {
        match device {
            Device::Pc1403 => Some(Dialect::Pc1403),
            Device::Pc1401 => Some(Dialect::Pc1401),
            Device::Pc1421 => Some(Dialect::Pc1421),
            Device::Pc1460 => Some(Dialect::Pc1460),
            Device::Pc1261 => Some(Dialect::Pc1261),
            Device::Pc1450 => Some(Dialect::Pc1450),
            Device::Pc1350 => Some(Dialect::Pc1350),
            Device::Pc2500 => Some(Dialect::Pc2500),
            Device::Pc1425 => Some(Dialect::Pc1425),
            _ => None,
        }
    }

    fn device(self) -> Device {
        match self {
            Dialect::Pc1403 => Device::Pc1403,
            Dialect::Pc1401 => Device::Pc1401,
            Dialect::Pc1421 => Device::Pc1421,
            Dialect::Pc1460 => Device::Pc1460,
            Dialect::Pc1261 => Device::Pc1261,
            Dialect::Pc1450 => Device::Pc1450,
            Dialect::Pc1350 => Device::Pc1350,
            Dialect::Pc2500 => Device::Pc2500,
            Dialect::Pc1425 => Device::Pc1425,
        }
    }

    /// The machine's name in messages: `PC-1403`.
    pub fn name(self) -> &'static str {
        crate::decide::computer_name(self.device())
    }

    /// The characters outside the ASCII range the machine shows.
    fn extra_chars(self) -> &'static [(u8, char)] {
        match self {
            Dialect::Pc1401 | Dialect::Pc1261 => &PC1401_HIGH_CHARS,
            Dialect::Pc1421 => &PC1421_CHARS,
            _ => &HIGH_CHARS,
        }
    }

    /// Has a second keyword table, whose tokens follow the prefix `EF`.
    fn has_ef_table(self) -> bool {
        matches!(self, Dialect::Pc1403 | Dialect::Pc1460 | Dialect::Pc1425)
    }

    /// Shows `5C` as the yen sign and has no other ASCII above it (the PC-1261: small letters).
    fn has_yen(self) -> bool {
        matches!(self, Dialect::Pc1401 | Dialect::Pc1421 | Dialect::Pc1261)
    }

    /// The letter as the tokenizer compares and stores it outside strings: a capital, but on the
    /// PC-1350 as typed.
    fn letter(self, c: char) -> char {
        if self == Dialect::Pc1350 { c } else { c.to_ascii_uppercase() }
    }

    /// The token `kw` becomes with the `$` or `#` in `next` behind it, which it takes in, if the
    /// table has that longer word: `OPEN` and `$` on the PC-1460, `MEM` and `#` on the PC-1261.
    fn joined(self, kw: &Keyword, next: Option<char>) -> Option<&'static Keyword> {
        let next = next.filter(|c| matches!(c, '$' | '#'))?;
        let entries = &tables(self).by_letter[(kw.name.as_bytes()[0] - b'A') as usize];
        entries.iter().copied().find(|k| k.name.strip_suffix(next) == Some(kw.name))
    }

    /// The byte this machine stores for `c`, or `None` if it has no such character.
    pub fn char_to_byte(self, c: char) -> Option<u8> {
        match (self, c) {
            (_, ' '..='~') if !self.has_yen() => Some(c as u8),
            (_, '¥') if self.has_yen() => Some(YEN),
            (Dialect::Pc1261, 'a'..='z') => Some(c as u8),
            (_, ' '..='_') => Some(c as u8),
            _ => self.extra_chars().iter().find(|&&(_, ch)| ch == c).map(|&(b, _)| b),
        }
    }

    /// The character this machine shows for byte `b` of a string, `REM` text or a non-token
    /// position, or `None`.
    pub fn byte_to_char(self, b: u8) -> Option<char> {
        match (self, b) {
            (_, 0x20..=0x7E) if !self.has_yen() => Some(b as char),
            (_, YEN) if self.has_yen() => Some('¥'),
            (Dialect::Pc1261, b'a'..=b'z') => Some(b as char),
            (_, 0x20..=0x5F) => Some(b as char),
            _ => self.extra_chars().iter().find(|&&(x, _)| x == b).map(|&(_, c)| c),
        }
    }
}

/// Highest line number the PC-1403 accepts (FEFF; a first byte FF would read as the end
/// marker).
pub const MAX_LINE_NUMBER: u32 = 65279;
/// The prefix byte of the second keyword table.
pub const EF_PREFIX: u8 = 0xEF;
/// The program area's start and end marker.
pub const END_MARKER: u8 = 0xFF;
/// The `REM` token: the rest of the line is stored as typed.
const REM: u8 = 0xD7;
pub(crate) const CR: u8 = 0x0D;
/// The length byte counts the body and the `0D`.
const MAX_BODY: usize = 254;

/// The PC-1403 characters above 7E (F5–FC).
const HIGH_CHARS: [(u8, char); 8] = [
    (0xF5, '♠'),
    (0xF6, '♥'),
    (0xF7, '♦'),
    (0xF8, '♣'),
    (0xF9, '■'),
    (0xFA, '□'),
    (0xFB, 'π'),
    (0xFC, '√'),
];

/// The PC-1401's characters above 5F, and the PC-1261's above its small letters: π and √.
const PC1401_HIGH_CHARS: [(u8, char); 2] = [(0xFB, 'π'), (0xFC, '√')];
/// The PC-1421's characters outside 20–5F: `n`, `i` (the financial variables), the Roman
/// numerals of `DAYSI` and `DAYSII`, and √.
const PC1421_CHARS: [(u8, char); 5] = [
    (FIN_N, 'n'),
    (FIN_I, 'i'),
    (0x7B, 'Ⅰ'),
    (0x7C, 'Ⅱ'),
    (0xFC, '√'),
];
/// The PC-1421's financial variables `n` and `i`.
const FIN_N: u8 = 0x6E;
const FIN_I: u8 = 0x69;
/// The PC-1401, the PC-1421 and the PC-1261 show `5C` as the yen sign.
const YEN: u8 = 0x5C;

/// The byte the PC-1403 stores for `c`, or `None` if it has no such character.
pub fn char_to_byte(c: char) -> Option<u8> {
    Dialect::Pc1403.char_to_byte(c)
}

/// The character for byte `b` of a string, `REM` text or a non-token position, or `None`
/// if the PC-1403 shows none (00–1F, 7F, 80–F4 outside the tokens, FD–FF).
pub fn byte_to_char(b: u8) -> Option<char> {
    Dialect::Pc1403.byte_to_char(b)
}

struct Tables {
    /// Per first letter A–Z: the entries in table order (main table, then `EF` table).
    by_letter: [Vec<&'static Keyword>; 26],
    /// Main-table token -> keyword.
    main: [Option<&'static Keyword>; 256],
    /// `EF` table second byte -> keyword.
    ef: [Option<&'static Keyword>; 256],
}

fn tables(dialect: Dialect) -> &'static Tables {
    use std::sync::OnceLock;
    const COUNT: usize = Dialect::Pc1425 as usize + 1;
    static CELLS: [OnceLock<Tables>; COUNT] = [const { OnceLock::new() }; COUNT];
    CELLS[dialect as usize].get_or_init(|| {
        let mut t = Tables {
            by_letter: Default::default(),
            main: [None; 256],
            ef: [None; 256],
        };
        // The set lists the main table first, then the EF table where there is one, each in
        // ROM order.
        for kw in dialect.device().keyword_set() {
            let first = kw.name.as_bytes()[0];
            assert!(
                first.is_ascii_uppercase(),
                "{} keyword {} must start with a letter",
                dialect.name(),
                kw.name
            );
            t.by_letter[(first - b'A') as usize].push(kw);
            let [hi, lo] = kw.code.to_be_bytes();
            match (kw.len, hi) {
                (1, _) => t.main[lo as usize] = Some(kw),
                (2, EF_PREFIX) => t.ef[lo as usize] = Some(kw),
                _ => panic!(
                    "{} keyword {} has code {:04X}, not 80–FF or EF xx",
                    dialect.name(),
                    kw.name,
                    kw.code
                ),
            }
        }
        t
    })
}

/// The keyword the ROM takes at the start of `text` (which starts with a letter), and
/// how many characters it consumed (the dot of an abbreviation included).
fn match_keyword(dialect: Dialect, text: &[char]) -> Option<(&'static Keyword, usize)> {
    let first = dialect.letter(*text.first()?);
    if !first.is_ascii_uppercase() {
        return None;
    }
    'entries: for &kw in &tables(dialect).by_letter[(first as u8 - b'A') as usize] {
        let name: Vec<char> = rom_name(dialect, kw).chars().collect();
        let (mut j, mut k) = (0usize, 0usize);
        loop {
            if k == name.len() {
                return Some((kw, j));
            }
            while text.get(j).is_some_and(|c| is_blank(*c)) {
                j += 1;
            }
            let Some(&c) = text.get(j) else {
                continue 'entries;
            };
            let upper = dialect.letter(c);
            if upper == name[k] {
                k += 1;
                j += 1;
            } else if name[k] == 'Ⅰ' && upper == 'I' && !is_letter_at(text, j + 1) {
                // DAYSI's numeral written as the letter I, which ends the word (`DAYSII` is
                // DAYSII's, `DAYSINTE` letters and `SINTE`, as the machine stores them).
                k += 1;
                j += 1;
            } else if name[k] == 'Ⅱ'
                && upper == 'I'
                && text.get(j + 1).is_some_and(|n| n.eq_ignore_ascii_case(&'I'))
                && !is_letter_at(text, j + 2)
            {
                k += 1;
                j += 2;
            } else if c == '.' && k > 0 {
                return Some((kw, j + 1));
            } else {
                continue 'entries;
            }
        }
    }
    None
}

/// A keyword's name as the machine's table holds it: the PC-1421's `DAYSI` and `DAYSII` end
/// in the Roman numerals 7B and 7C.
fn rom_name(dialect: Dialect, kw: &Keyword) -> &'static str {
    match (dialect, kw.code) {
        (Dialect::Pc1421, 0xBE) => "DAYSⅠ",
        (Dialect::Pc1421, 0xBF) => "DAYSⅡ",
        _ => kw.name,
    }
}

/// A PC-1421 `n` or `i` at `chars[i]`: lower case, with no letter right before or after it.
fn is_fin_var(dialect: Dialect, chars: &[char], i: usize) -> bool {
    dialect == Dialect::Pc1421
        && matches!(chars[i], 'n' | 'i')
        && !(i > 0 && chars[i - 1].is_ascii_alphabetic())
        && !chars.get(i + 1).is_some_and(|c| c.is_ascii_alphabetic())
}

fn is_letter_at(text: &[char], j: usize) -> bool {
    text.get(j).is_some_and(char::is_ascii_alphabetic)
}

pub(crate) fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// Tokenize a listing (`\n`, `\r\n` or `\r` line ends) into PC-1403 program lines.
///
/// Lines that don't start with a line number are skipped, as are `#` and `//` comment
/// lines, like for the other devices.
pub fn tokenize(listing: &str) -> Result<Vec<u8>> {
    tokenize_as(Dialect::Pc1403, listing)
}

/// [`tokenize`] for the given machine's BASIC.
pub fn tokenize_as(dialect: Dialect, listing: &str) -> Result<Vec<u8>> {
    let mut lines: BTreeMap<u16, Vec<u8>> = BTreeMap::new();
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
            let digits: String = chars[..body_start]
                .iter()
                .filter(|c| c.is_ascii_digit())
                .collect();
            bail!(msg::basic_line_number(src_line, &digits, MAX_LINE_NUMBER, dialect.name()));
        }
        let number = number as u16;
        let body = scan_body(dialect, &chars[body_start..]).map_err(|(col, c)| {
            bad_char(
                dialect,
                src_line,
                body_start + col + 1 + (raw.len() - line.len()),
                c,
            )
        })?;
        if body.len() > MAX_BODY {
            bail!(msg::basic_line_too_long(number, body.len(), MAX_BODY));
        }
        if body.is_empty() {
            // Typing a line number alone deletes that line.
            lines.remove(&number);
        } else {
            lines.insert(number, body);
        }
    }
    let mut out = Vec::new();
    for (number, body) in lines {
        out.extend_from_slice(&number.to_be_bytes());
        out.push((body.len() + 1) as u8);
        out.extend_from_slice(&body);
        out.push(CR);
    }
    Ok(out)
}

fn bad_char(dialect: Dialect, line: usize, col: usize, c: char) -> crate::message::Message {
    msg::basic_character(line, col, c as u32, c, dialect.name())
}

/// The line number (digits, spaces between them skipped) and where the body starts (after
/// one optional `:`).
pub(crate) fn line_number(chars: &[char]) -> (u32, usize) {
    let mut number: u32 = 0;
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            c @ '0'..='9' => {
                number = number
                    .saturating_mul(10)
                    .saturating_add(c as u32 - '0' as u32)
            }
            c if is_blank(c) => {}
            _ => break,
        }
        i += 1;
    }
    if chars.get(i) == Some(&':') {
        i += 1;
    }
    (number, i)
}

#[derive(PartialEq)]
enum State {
    Normal,
    String,
    Rem,
}

/// The stored bytes of one line's body. `Err((index, char))` for a character the machine
/// does not have.
fn scan_body(dialect: Dialect, chars: &[char]) -> Result<Vec<u8>, (usize, char)> {
    let mut out = Vec::with_capacity(chars.len());
    let mut state = State::Normal;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match state {
            State::String | State::Rem => {
                if c == '"' && state == State::String {
                    state = State::Normal;
                }
                out.push(dialect.char_to_byte(c).ok_or((i, c))?);
                i += 1;
            }
            State::Normal if is_blank(c) => i += 1,
            State::Normal if c == '"' => {
                out.push(b'"');
                state = State::String;
                i += 1;
            }
            State::Normal if is_fin_var(dialect, chars, i) => {
                out.push(if c == 'n' { FIN_N } else { FIN_I });
                i += 1;
            }
            State::Normal if c.is_ascii_alphabetic() => match match_keyword(dialect, &chars[i..]) {
                Some((mut kw, mut used)) => {
                    // Blanks before it are skipped after the whole word, not after its dot.
                    let mut next = i + used;
                    if chars[next - 1] != '.' {
                        next += chars[next..].iter().take_while(|c| is_blank(**c)).count();
                    }
                    if let Some(longer) = dialect.joined(kw, chars.get(next).copied()) {
                        kw = longer;
                        used = next + 1 - i;
                    }
                    kw.write_to(&mut out);
                    if kw.len == 1 && kw.code as u8 == REM {
                        state = State::Rem;
                    }
                    i += used;
                }
                None => {
                    out.push(dialect.letter(c) as u8);
                    i += 1;
                }
            },
            State::Normal => {
                out.push(dialect.char_to_byte(c).ok_or((i, c))?);
                i += 1;
            }
        }
    }
    Ok(out)
}

/// One de-tokenized line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub number: u16,
    pub text: String,
}

/// The listing line: the number, then a space and the text unless the body is empty.
impl std::fmt::Display for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.text.is_empty() {
            write!(f, "{}", self.number)
        } else {
            write!(f, "{} {}", self.number, self.text)
        }
    }
}

/// A stored line: its number and body without the `0D`.
pub(crate) type RawLine<'a> = (u16, &'a [u8]);

/// The lines of a program area from `pos` (line number, length byte, body ending in
/// `0D`): each line's number and body without the `0D`, and where they stop (at the end,
/// or at an `FF` where a line would start).
pub(crate) fn split_lines(data: &[u8], mut pos: usize) -> Result<(Vec<RawLine<'_>>, usize)> {
    let mut lines = Vec::new();
    while pos < data.len() && data[pos] != END_MARKER {
        if pos + 3 > data.len() {
            bail!(msg::basic_cut_header(pos));
        }
        let number = u16::from_be_bytes([data[pos], data[pos + 1]]);
        let len = data[pos + 2] as usize;
        let body_start = pos + 3;
        let end = body_start + len; // one past the 0D
        if len == 0 || end > data.len() {
            bail!(msg::basic_line_cut(number, pos, len, data.len() - body_start));
        }
        if data[end - 1] != CR {
            bail!(msg::basic_no_line_end(number, pos));
        }
        lines.push((number, &data[body_start..end - 1]));
        pos = end;
    }
    Ok((lines, pos))
}

/// De-tokenize PC-1403 program lines. `payload` may start with the `FF` start marker; it
/// ends at its end or at an `FF` where a line would start (the RAM end marker, or the
/// first `FF` of a tape file's `FF FF`).
///
/// The listing re-tokenizes to the same bytes for anything the PC-1403 itself stores; a
/// line it could not have stored (an empty body, a space or lower case outside a string,
/// a token followed by letters that would join it, such as `AS` + `N`) does not.
pub fn detokenize(payload: &[u8]) -> Result<Vec<Line>> {
    detokenize_as(Dialect::Pc1403, payload)
}

/// [`detokenize`] for the given machine's BASIC: a token or character it does not have
/// is an error.
pub fn detokenize_as(dialect: Dialect, payload: &[u8]) -> Result<Vec<Line>> {
    let start =
        usize::from(payload.len() > 1 && payload[0] == END_MARKER && payload[1] != END_MARKER);
    let (lines, _) = split_lines(payload, start)?;
    lines
        .into_iter()
        .map(|(number, body)| {
            let text = detokenize_body(dialect, body)
                .with_context(|| msg::basic_line(number))?;
            Ok(Line { number, text })
        })
        .collect()
}

/// True if `data` is a bare program image: one or more whole lines (line number, length
/// byte, body ending in `0D`), then nothing or at most two `FF` (PocketTools' `.img`
/// writes none by default, one with `-e`; a program area ends in one). The line format
/// is the one of every new-series Sharp and of the PC-1500, so this does not tell which
/// machine the program is for: the caller has to say.
pub fn is_bare_program(data: &[u8]) -> bool {
    let Ok((lines, pos)) = split_lines(data, 0) else {
        return false;
    };
    let tail = &data[pos..];
    !lines.is_empty() && tail.len() <= 2 && tail.iter().all(|&b| b == END_MARKER)
}

/// [`detokenize`] as a listing, each line followed by `eol`.
pub fn detokenize_to_text(payload: &[u8], eol: crate::LineEnding) -> Result<String> {
    detokenize_to_text_as(Dialect::Pc1403, payload, eol)
}

/// [`detokenize_to_text`] for the given machine's BASIC.
pub fn detokenize_to_text_as(
    dialect: Dialect,
    payload: &[u8],
    eol: crate::LineEnding,
) -> Result<String> {
    Ok(listing_text(&detokenize_as(dialect, payload)?, eol))
}

/// The lines of a listing, each followed by `eol`.
pub(crate) fn listing_text(lines: &[Line], eol: crate::LineEnding) -> String {
    let mut s = String::new();
    for line in lines {
        write!(s, "{line}{}", eol.as_str()).expect("writing to a String");
    }
    s
}

/// A listing's blank before a keyword: only where it would run into what stands there.
pub(crate) fn blank_before_keyword(s: &mut String) {
    if s.chars().last().is_some_and(|c| c.is_ascii_alphanumeric() || "$\").".contains(c)) {
        s.push(' ');
    }
}

/// Whether a listing has no blank between `kw` and the character `next`.
pub(crate) fn tight(kw: &Keyword, next: char) -> bool {
    ":,;)".contains(next) || (next == '(' && kw.kind == Kind::Function)
}

fn detokenize_body(dialect: Dialect, body: &[u8]) -> Result<String> {
    let t = tables(dialect);
    let byte_to_char = |b| dialect.byte_to_char(b);
    let no_char = |b: u8, at: usize| {
        msg::basic_unknown_byte(b, at, dialect.name())
    };
    let mut s = String::new();
    // A body starting with a digit or `:` would be read as part of the line number or
    // lose its colon; the ROM drops one `:` after the number, so write one more.
    if body
        .first()
        .is_some_and(|b| b.is_ascii_digit() || *b == b':')
    {
        s.push(':');
    }
    let mut i = 0;
    let mut in_string = false;
    while i < body.len() {
        let b = body[i];
        if in_string {
            s.push(byte_to_char(b).ok_or_else(|| no_char(b, i))?);
            in_string = b != b'"';
            i += 1;
            continue;
        }
        let (kw, used) = match b {
            EF_PREFIX if dialect.has_ef_table() => {
                match body.get(i + 1).and_then(|&lo| t.ef[lo as usize]) {
                    Some(kw) => (kw, 2),
                    None => {
                        bail!(msg::basic_ef_token(i))
                    }
                }
            }
            FIN_N | FIN_I if dialect == Dialect::Pc1421 => {
                // Listed like a keyword: a letter beside it would join it into a word.
                if s.chars().last().is_some_and(|c| c.is_ascii_alphanumeric() || c == '$') {
                    s.push(' ');
                }
                s.push(b as char);
                if body.get(i + 1).is_some_and(|n| n.is_ascii_alphanumeric() || *n == b'.') {
                    s.push(' ');
                }
                i += 1;
                continue;
            }
            _ => match t.main[b as usize] {
                Some(kw) => (kw, 1),
                None => {
                    s.push(byte_to_char(b).ok_or_else(|| no_char(b, i))?);
                    in_string = b == b'"';
                    i += 1;
                    continue;
                }
            },
        };
        blank_before_keyword(&mut s);
        i += used;
        if dialect.joined(kw, body.get(i).map(|&n| n as char)).is_some() {
            // Only the abbreviation keeps the two apart: `OP. $`.
            s.push_str(kw.abbrev);
            s.push('.');
        } else {
            s.push_str(kw.name);
        }
        if used == 1 && b == REM {
            for (k, &r) in body[i..].iter().enumerate() {
                s.push(byte_to_char(r).ok_or_else(|| no_char(r, i + k))?);
            }
            break;
        }
        if body.get(i).is_some_and(|&n| !tight(kw, n as char)) {
            s.push(' ');
        }
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tok(src: &str) -> Vec<u8> {
        tokenize(src).unwrap()
    }

    /// The body bytes of a single line.
    fn body(line: &str) -> Vec<u8> {
        let b = tok(&format!("10 {line}\n"));
        assert_eq!(&b[..2], &[0x00, 0x0A]);
        assert_eq!(b[2] as usize, b.len() - 3);
        b[3..b.len() - 1].to_vec()
    }

    #[test]
    fn line_format() {
        // The example from PC-1403-Ref BASIC-Program-Format.md (Sharp's tape paper).
        let src = "10 INPUT A,B\n20 C=√(A*A+B*B)\n30 PRINT C\n40 END\n";
        assert_eq!(
            tok(src),
            [
                0x00, 0x0A, 0x05, 0xDF, 0x41, 0x2C, 0x42, 0x0D, 0x00, 0x14, 0x0D, 0x43, 0x3D, 0xFC,
                0x28, 0x41, 0x2A, 0x41, 0x2B, 0x42, 0x2A, 0x42, 0x29, 0x0D, 0x00, 0x1E, 0x03, 0xDE,
                0x43, 0x0D, 0x00, 0x28, 0x02, 0xD8, 0x0D
            ]
        );
    }

    #[test]
    fn rom_quirks() {
        assert_eq!(body("TOTAL=1"), [0xD0, b'T', b'A', b'L', b'=', b'1']);
        assert_eq!(body("P R I N T 1"), [0xDE, b'1']);
        assert_eq!(body("A=AS N 1"), [b'A', b'=', 0x9D, b'1']);
        assert_eq!(body("XTO=1"), [b'X', 0xD0, b'=', b'1']);
        assert_eq!(body("PX."), [b'P', 0xEF, 0xA1]);
        assert_eq!(body("PI."), [0xAE, b'.']);
        assert_eq!(body("LOF."), [0xEF, 0x82, b'.']);
        assert_eq!(
            body("REN.:P.:X.:MD."),
            [0xEF, 0xA8, b':', 0xDE, b':', 0xEF, 0xA1, b':', 0x80]
        );
        assert_eq!(body("print a"), [0xDE, b'A']);
        assert_eq!(body("A = 5"), [b'A', b'=', b'5']);
    }

    #[test]
    fn strings_rem_data() {
        assert_eq!(
            body("PRINT \"a PRINT\""),
            [0xDE, b'"', b'a', b' ', b'P', b'R', b'I', b'N', b'T', b'"']
        );
        assert_eq!(body("A$=\"X"), [b'A', b'$', b'=', b'"', b'X']);
        assert_eq!(
            body("REM PRINT  ab"),
            [0xD7, b' ', b'P', b'R', b'I', b'N', b'T', b' ', b' ', b'a', b'b']
        );
        assert_eq!(body("REMARK"), [0xD7, b'A', b'R', b'K']);
        assert_eq!(
            body("DATA PRINT, \"X\" ,C D"),
            [0xDC, 0xDE, b',', b'"', b'X', b'"', b',', b'C', b'D']
        );
    }

    #[test]
    fn line_numbers_and_order() {
        assert_eq!(tok("60 010 A\n"), [0xEA, 0x6A, 0x02, b'A', 0x0D]);
        assert_eq!(tok("20 :A\n"), [0x00, 0x14, 0x02, b'A', 0x0D]);
        assert_eq!(tok("20 ::\n"), [0x00, 0x14, 0x02, b':', 0x0D]);
        assert_eq!(tok("20 :\n"), [] as [u8; 0]);
        assert_eq!(
            tok("30 C\n10 A\n20 B\n10 X\n30\n"),
            [0, 10, 2, b'X', 13, 0, 20, 2, b'B', 13]
        );
        assert_eq!(tok("65279 END\n"), [0xFE, 0xFF, 0x02, 0xD8, 0x0D]);
        assert!(tokenize("0 A\n").is_err());
        assert!(tokenize("65280 A\n").is_err());
        assert!(tok("// note\n# note\nA=1\n").is_empty());
    }

    #[test]
    fn characters() {
        assert_eq!(body("A=π*√2"), [b'A', b'=', 0xFB, b'*', 0xFC, b'2']);
        assert_eq!(
            body("A$=\"♠♥♦♣■□\\~\""),
            [b'A', b'$', b'=', b'"', 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0xFA, 0x5C, 0x7E, b'"']
        );
        let e = tokenize("10 PRINT \"ü\"\n").unwrap_err();
        assert_eq!(e, msg::basic_character(1, 11, 'ü', 'ü', "PC-1403").into());
    }

    #[test]
    fn detokenize_lines() {
        let src = "10 INPUT A,B\n20 C=√(A*A+B*B)\n30 PRINT C\n40 END\n";
        assert_eq!(
            detokenize_to_text(&tok(src), crate::LineEnding::Lf).unwrap(),
            src
        );
        let lines = detokenize(&tok("10 IFA=1THEN10:PRINT\"A\";B:REM  x\n")).unwrap();
        assert_eq!(lines[0].text, "IF A=1 THEN 10:PRINT \"A\";B:REM  x");
        let lines = detokenize(&tok("10 FORI=1TO9STEP2:A=B AND C:PI.\n")).unwrap();
        assert_eq!(lines[0].text, "FOR I=1 TO 9 STEP 2:A=B AND C:PI .");
        // Start and end markers.
        let mut ram = vec![0xFF];
        ram.extend(tok("10 END\n"));
        ram.push(0xFF);
        assert_eq!(detokenize(&ram).unwrap().len(), 1);
        // A body starting with a digit or a colon gets one more colon.
        let odd = [0, 10, 3, b'5', b'A', 13, 0, 20, 2, b':', 13];
        let text = detokenize_to_text(&odd, crate::LineEnding::Lf).unwrap();
        assert_eq!(text, "10 :5A\n20 ::\n");
        assert_eq!(tok(&text), odd);
    }

    #[test]
    fn bare_program_images() {
        let img = tok("10 PRINT 1\n20 END\n");
        assert!(is_bare_program(&img));
        for tail in [&[0xFFu8][..], &[0xFF, 0xFF]] {
            assert!(is_bare_program(&[&img[..], tail].concat()));
        }
        assert!(!is_bare_program(&[&img[..], &[0xFF, 0xFF, 0xFF]].concat()));
        assert!(!is_bare_program(&img[..img.len() - 1]));
        assert!(!is_bare_program(&[0xFF]));
        assert!(!is_bare_program(b"hello"));
    }

    #[test]
    fn detokenize_errors() {
        assert!(detokenize(&[0, 10, 5, b'A', 13]).is_err());
        assert!(detokenize(&[0, 10, 2, b'A', b'B']).is_err());
        assert!(detokenize(&[0, 10, 2, 0xEF, 13]).is_err());
        assert!(detokenize(&[0, 10, 2, 0x01, 13]).is_err());
    }

    /// The Abbrev column follows from the table order: for every keyword, the shortest
    /// prefix `p` such that `p.` tokenizes to that keyword (the name if there is none).
    #[test]
    fn abbrevs_follow_table_order() {
        for dialect in [
            Dialect::Pc1403,
            Dialect::Pc1401,
            Dialect::Pc1460,
            Dialect::Pc1261,
            Dialect::Pc1450,
            Dialect::Pc1350,
            Dialect::Pc2500,
            Dialect::Pc1425,
        ] {
            for kw in dialect.device().keyword_set() {
                let name: Vec<char> = kw.name.chars().collect();
                let derived = (1..name.len())
                    .map(|n| &name[..n])
                    .find(|p| {
                        let text: Vec<char> = p.iter().copied().chain(['.']).collect();
                        match_keyword(dialect, &text).is_some_and(|(hit, used)| {
                            hit.code == kw.code && hit.len == kw.len && used == text.len()
                        })
                    })
                    .map_or(kw.name.to_string(), |p| p.iter().collect());
                assert_eq!(kw.abbrev, derived, "{} {}", dialect.name(), kw.name);
            }
        }
    }
}
