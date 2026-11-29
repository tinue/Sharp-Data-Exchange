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
    /// 2-byte ROM token, big-endian, e.g. 0xF097.
    pub code: u16,
    pub category: Category,
    pub kind: Kind,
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
