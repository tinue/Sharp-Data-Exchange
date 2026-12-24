//! Dotted keyword-abbreviation expansion (`P.` -> `PRINT`, `GOS.` -> `GOSUB`,
//! `INSTATT.` -> `INSTAT` + `THEN`) for the PC-1500 and the PC-1600, run per line before the
//! scanner.
//!
//! It reads a line as the ROMs' tokenizers do (PC-1600: P1-B0 7E2B with the keyword search P2-B6
//! AD2F; PC-1500: F957): from left to right, only a capital letter starts a keyword, and at each one
//! either an abbreviation or a whole keyword is taken. So the dot in `STEP.1` is a decimal point,
//! not the end of `P.`. Text in quotes, after `REM` and after `'` (the `REM` shorthand) is kept.

use crate::registry::{Registry, REM_CODE};

/// Expand every registered `prefix.` form in `line`.
pub fn expand(line: &str, reg: &Registry) -> String {
    let mut result = String::with_capacity(line.len());
    let mut rest = line;
    let mut in_string = false;

    while let Some(c) = rest.chars().next() {
        if !in_string && c == '\'' {
            break;
        }
        if c == '"' {
            in_string = !in_string;
        }
        if !in_string && c.is_ascii_uppercase() {
            let word = rest.find(|c: char| !c.is_ascii_uppercase()).unwrap_or(rest.len());
            // The abbreviation first: `PEEK.` is `PEEK#`, not `PEEK` and a dot.
            if rest[word..].starts_with('.') {
                if let Some(kw) = reg.lookup(&rest[..=word]) {
                    result.push_str(kw.name);
                    rest = &rest[word + 1..];
                    continue;
                }
            }
            if let Some(kw) = reg.longest_keyword_prefix(rest.as_bytes()) {
                if kw.code == REM_CODE {
                    break;
                }
                result.push_str(kw.name);
                rest = &rest[kw.name.len()..];
                continue;
            }
        }
        result.push(c);
        rest = &rest[c.len_utf8()..];
    }
    // The end of the line, or a remark: as it is.
    result.push_str(rest);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry;

    fn ex(line: &str) -> String {
        expand(line, registry::pc1500())
    }

    #[test]
    fn simple_abbreviations() {
        assert_eq!(ex("10 P. \"HI\""), "10 PRINT \"HI\"");
        assert_eq!(ex("20 GOS. 100"), "20 GOSUB 100");
        assert_eq!(ex("30 F. I=1 TO 10"), "30 FOR I=1 TO 10");
    }

    #[test]
    fn no_expansion_in_string() {
        assert_eq!(ex("10 PRINT \"P.\""), "10 PRINT \"P.\"");
    }

    #[test]
    fn a_remark_is_verbatim() {
        for reg in [registry::pc1500(), registry::pc1600()] {
            for line in ["10 REM Vers. 2 P. here", "10:REM P. here", "10 A=1: REM P. here", "10 REMP. here"] {
                assert_eq!(expand(line, reg), line);
            }
        }
        assert_eq!(ex("10 P. 1:REM P. 1"), "10 PRINT 1:REM P. 1");
    }

    /// A dot behind a whole keyword is a decimal point, whatever the keyword's last letters are.
    #[test]
    fn a_decimal_point_behind_a_keyword_stays() {
        for reg in [registry::pc1500(), registry::pc1600()] {
            for line in [
                "10 FOR I=.1TO.5STEP.1",
                "10 PRINT.5",
                "10 A=INT.5",
                "10 IF A=1THEN.5",
                "10 IF A AND.5 PRINT 1",
            ] {
                assert_eq!(expand(line, reg), line);
            }
        }
    }

    #[test]
    fn only_capitals_are_keywords() {
        assert_eq!(ex("10 p. 1"), "10 p. 1");
    }

    #[test]
    fn glued_suffix_expansion() {
        // "T." is THEN; "IF A=1T. 20" -> "IF A=1THEN 20"
        assert_eq!(ex("10 IF A=1T. 20"), "10 IF A=1THEN 20");
    }

    #[test]
    fn unknown_dotted_form_untouched() {
        assert_eq!(ex("10 ZZ. 1"), "10 ZZ. 1");
    }

    /// Whole keywords and abbreviations glued together are taken from left to right.
    #[test]
    fn glued_keyword_then_abbreviation() {
        assert_eq!(ex("10 IF INSTATT. 20"), "10 IF INSTATTHEN 20");
        assert_eq!(ex("10 ONER. GOTO 5"), "10 ONERROR GOTO 5");
    }

    /// The PC-1600's own keyword order: `S.` and `TI.` aren't the PC-1500's.
    #[test]
    fn the_pc1600_has_its_own_abbreviations() {
        let ex16 = |line| expand(line, registry::pc1600());
        assert_eq!(ex16("10 P. \"P.\":G. 10"), "10 PRINT \"P.\":GOTO 10");
        assert_eq!(ex16("10 S. \"X:A\""), "10 SAVE \"X:A\"");
        assert_eq!(ex("10 S."), "10 STOP");
        assert_eq!(ex16("10 A$=TI."), "10 A$=TIME$");
        assert_eq!(ex("10 A=TI."), "10 A=TIME");
        assert_eq!(ex16("10 IF A=1T. 20"), "10 IF A=1THEN 20");
    }

    #[test]
    fn quote_comment_is_verbatim_like_rem() {
        assert_eq!(ex("10 'CALL P. HERE"), "10 'CALL P. HERE");
        assert_eq!(ex("10 X = 1 : 'CALL P. HERE"), "10 X = 1 : 'CALL P. HERE");
    }
}
