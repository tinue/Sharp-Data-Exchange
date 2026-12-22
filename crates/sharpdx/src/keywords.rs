//! BASIC keyword tables.
//!
//! Data: `Keyword-Tokens.md` in Sharp-BASIC-Ref (git submodule at `external/Sharp-BASIC-Ref`),
//! turned into Rust by `build.rs` / `build/keywords.rs`. Edit the Markdown there, not this
//! file. `Category` and the `*_SET` pools below are generated: one `Category` variant per
//! `## Table` section, one pool per row of its `## Sets` table.
//!
//! Pool order is significant: inserting in slice order with "later wins" reproduces the
//! intended name/code lookup, e.g.
//!   PC1500_SET = Pc1500 ++ Ce150 ++ Ce158
//!   PC1600_SET = Ce150 ++ Ce158 ++ Pc1600
//!
//! `PC1403_SET`, `PC1401_SET`, `PC1421_SET`, `PC1460_SET` and `PC1261_SET` come from the one
//! tagged table `Pc140x` (`Pc140x/1403`, … in the Sets table): each is the rows that carry its
//! machine's tag, in table order, which is that ROM's order (for the PC-1403 and the PC-1460
//! the main table, then the `EF` table). The order decides the abbreviations (see
//! [`crate::pc1403`]). Their keywords all have `Category::Pc140x`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Statement,
    Function,
    Operator,
    Modifier,
}

#[derive(Clone, Copy, Debug)]
pub struct Keyword {
    /// Full upper-case keyword, e.g. "PRINT", "CHR$", "PEEK#".
    pub name: &'static str,
    /// Shortest keyboard prefix; equals `name` when there is no shorter abbreviation.
    pub abbrev: &'static str,
    /// ROM token as stored in a program line, big-endian: `0xF097` (PC-1500 `PRINT`, two
    /// bytes), `0xDE` (PC-1403 `PRINT`, one byte), `0xEFA8` (PC-1403 `RENUM`, prefix `EF`).
    pub code: u16,
    /// Bytes `code` takes in a program line: 1 or 2.
    pub len: u8,
    pub category: Category,
    pub kind: Kind,
}

impl Keyword {
    /// Append the token's bytes, as stored in a program line, to `out`.
    pub fn write_to(&self, out: &mut Vec<u8>) {
        let [hi, lo] = self.code.to_be_bytes();
        if self.len == 2 {
            out.push(hi);
        }
        out.push(lo);
    }
}

include!(concat!(env!("OUT_DIR"), "/keywords_data.rs"));

#[cfg(test)]
mod tests {
    use super::*;

    /// "Later wins" lookup by name, as the registry does it.
    fn by_name(set: &[Keyword], name: &str) -> Option<Keyword> {
        set.iter().rev().find(|k| k.name == name).copied()
    }

    fn by_code(set: &[Keyword], code: u16) -> Option<Keyword> {
        set.iter().rev().find(|k| k.code == code).copied()
    }

    #[test]
    fn pool_sizes() {
        assert_eq!(PC1500_SET.len(), 122);
        assert_eq!(PC1600_SET.len(), 213);
        assert_eq!(PC1403_SET.len(), 114);
    }

    #[test]
    fn code_lengths() {
        assert!(PC1500_SET.iter().chain(PC1600_SET).all(|k| k.len == 2));
        assert_eq!(PC1403_SET.iter().filter(|k| k.len == 1).count(), 97);
        assert!(PC1403_SET
            .iter()
            .filter(|k| k.len == 2)
            .all(|k| k.code >> 8 == 0xEF));
        let print = by_name(PC1403_SET, "PRINT").unwrap();
        let mut b = Vec::new();
        print.write_to(&mut b);
        by_name(PC1403_SET, "RENUM").unwrap().write_to(&mut b);
        by_name(PC1500_SET, "PRINT").unwrap().write_to(&mut b);
        assert_eq!(b, [0xDE, 0xEF, 0xA8, 0xF0, 0x97]);
    }

    #[test]
    fn known_codes() {
        for set in [PC1500_SET, PC1600_SET] {
            assert_eq!(by_name(set, "PRINT").unwrap().code, 0xF097);
            assert_eq!(by_name(set, "REM").unwrap().code, crate::registry::REM_CODE);
        }
        assert_eq!(by_name(PC1500_SET, "PRINT").unwrap().abbrev, "P");
    }

    #[test]
    fn pc1600_mode_not_mooe_and_no_width() {
        assert_eq!(by_name(PC1600_SET, "MODE").unwrap().code, 0xF2B3);
        assert!(by_name(PC1600_SET, "MOOE").is_none());
        assert!(by_name(PC1600_SET, "WIDTH").is_none());
    }

    #[test]
    fn pc1500_and_pc1600_codes_differ() {
        assert_eq!(by_name(PC1500_SET, "LINE").unwrap().code, 0xF0B7);
        assert_eq!(by_name(PC1600_SET, "LINE").unwrap().code, 0xF099);
        // LCURSOR forward-tokenizes to the native code on the PC-1600, but the CE-150
        // code still detokenizes to LCURSOR.
        assert_eq!(by_name(PC1600_SET, "LCURSOR").unwrap().code, 0xF0A5);
        assert_eq!(by_code(PC1600_SET, 0xE683).unwrap().name, "LCURSOR");
        assert_eq!(
            by_code(PC1600_SET, 0xE683).unwrap().category,
            Category::Ce150
        );
    }

    #[test]
    fn protocol_is_ce158_only() {
        assert_eq!(
            by_name(PC1500_SET, "PROTOCOL").unwrap().category,
            Category::Ce158
        );
        assert!(PC1600_SET
            .iter()
            .filter(|k| k.name == "PROTOCOL")
            .all(|k| k.category == Category::Ce158));
    }
}
