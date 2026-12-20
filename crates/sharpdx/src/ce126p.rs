//! What a CE-126P prints: the printer's own character set, and the lines made of it.

/// The printer's codes as Unicode, from PC-1403-Ref's `Shared/data/ce126p-charset.csv`: a
/// space for a code that prints nothing, U+FFFD for a glyph nobody has identified.
#[rustfmt::skip]
const CHARS: [&str; 256] = [
    " ", "≠", "Σ", "ℂ", "ℙ", "𝔼", "\u{fffd}", "\u{fffd}", " ", "Ⅱ", " ", "◣", "◢", " ", " ", " ",
    "+", "−", "×", "÷", "=", "◇", "≥", "\u{fffd}", "√", "π", "↕", "→", "←", "↑", "↓", "Ø",
    " ", "!", "\"", "#", "$", "%", "&", "'", "(", ")", "*", "+", ",", "-", ".", "/",
    "O", "1", "2", "3", "4", "5", "6", "7", "8", "9", ":", ";", "<", "=", ">", "?",
    "@", "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "Ø",
    "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z", "[", "¥", "]", "^", "_",
    "`", "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o",
    "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z", "{", "|", "}", "~", "▒",
    "⁰", "¹", "²", "³", "⁴", "⁵", "⁶", "⁷", "⁸", "⁹", "¹⁰", "¹¹", "¹²", "♪", "㏂", "㏘",
    "+", "−", "×", "÷", "/", "⁻", "⁻¹", "₋", "⁽", "⁾", "ˣ", "⎵", "x\u{304}", "┐", "″", "‾",
    " ", "｡", "｢", "｣", "､", "･", "ｦ", "ｧ", "ｨ", "ｩ", "ｪ", "ｫ", "ｬ", "ｭ", "ｮ", "ｯ",
    "ｰ", "ｱ", "ｲ", "ｳ", "ｴ", "ｵ", "ｶ", "ｷ", "ｸ", "ｹ", "ｺ", "ｻ", "ｼ", "ｽ", "ｾ", "ｿ",
    "ﾀ", "ﾁ", "ﾂ", "ﾃ", "ﾄ", "ﾅ", "ﾆ", "ﾇ", "ﾈ", "ﾉ", "ﾊ", "ﾋ", "ﾌ", "ﾍ", "ﾎ", "ﾏ",
    "ﾐ", "ﾑ", "ﾒ", "ﾓ", "ﾔ", "ﾕ", "ﾖ", "ﾗ", "ﾘ", "ﾙ", "ﾚ", "ﾛ", "ﾜ", "ﾝ", "ﾞ", "ﾟ",
    "Ä", "Ë", "Ü", "Ï", "Ö", "À", "È", "Ù", "Â", "Ê", "Û", "Î", "Ô", "É", "Ç", "ß",
    "0", "年", "月", "日", "円", "♠", "♥", "♦", "♣", "α", "β", "γ", "σ", "λ", "δ", "£",
];

/// The positions of a line; the printer drops what comes after them.
const POSITIONS: usize = 24;

/// Makes lines of text from the codes a pocket computer prints.
#[derive(Default)]
pub struct Printer {
    line: String,
    positions: usize,
}

impl Printer {
    /// Take one code. A line, when it ends one, without the spaces at its end.
    pub fn print(&mut self, code: u8) -> Option<String> {
        match code {
            0x0D => {
                let line = std::mem::take(&mut self.line);
                self.positions = 0;
                return Some(line.trim_end_matches(' ').to_string());
            }
            // Sent around each print; they do nothing.
            0x0E | 0x0F => return None,
            _ => {}
        }
        if self.positions < POSITIONS {
            self.line.push_str(CHARS[code as usize]);
            self.positions += 1;
        }
        // It feeds an empty line first, and still takes a position.
        (code == 0x0A).then(String::new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(codes: &[u8]) -> Vec<String> {
        let mut p = Printer::default();
        codes.iter().filter_map(|&c| p.print(c)).collect()
    }

    #[test]
    fn lines_as_a_pc1403_sends_them() {
        // LPRINT "HELLO 0O 123": the digit 0 is F0, the letter O is 30.
        let mut codes = vec![0x0F];
        codes.extend(b"HELL\x30 \xF0\x30 123            ");
        codes.extend([0x0D, 0x0E]);
        assert_eq!(codes.len(), 27);
        assert_eq!(lines(&codes), ["HELLO 0O 123"]);
        assert_eq!(lines(&[0x18, 0x19, 0xF5, 0x0D, 0x0D]), ["√π♠", ""]);
    }

    #[test]
    fn limits_of_a_line() {
        let mut codes = vec![b'A'; 30];
        codes.push(0x0D);
        assert_eq!(lines(&codes), ["A".repeat(24)]);
        assert_eq!(lines(&[b'A', 0x0A, b'B', 0x0D]), ["", "A B"]);
        // An unfinished line is no line yet.
        assert!(lines(b"ABC").is_empty());
    }
}
