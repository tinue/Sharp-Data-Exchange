//! Build-time generator for the BASIC keyword tables.
//!
//! The source of truth is `Keyword-Tokens.md` in Sharp-BASIC-Ref (git submodule at the
//! workspace root's `external/Sharp-BASIC-Ref`, or the directory named by
//! `SHARP_BASIC_REF`). This parses its `## Sets` table and every ``## Table `Id`: ...``
//! section and writes `$OUT_DIR/keywords_data.rs`, which `src/keywords.rs` includes. The
//! format rules are stated in the Markdown file itself; any violation fails the build with
//! file:line.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const FILE_NAME: &str = "Keyword-Tokens.md";
const KINDS: [&str; 4] = ["Statement", "Function", "Operator", "Modifier"];
const TABLE_HEADER: [&str; 5] = ["Keyword", "Abbrev", "Code", "Kind", "Notes"];

struct Row {
    name: String,
    abbrev: String,
    code: u16,
    /// Bytes the code takes in a program line: 1 (2 hex digits) or 2 (4 hex digits).
    len: u8,
    kind: String,
}

struct Table {
    id: String,
    rows: Vec<Row>,
}

struct Set {
    name: String,
    tables: Vec<String>,
    line: usize,
}

enum Section {
    Other,
    Sets { header_seen: bool },
    Table { idx: usize, header_seen: bool },
}

/// Where the Markdown lives: `$SHARP_BASIC_REF/Keyword-Tokens.md`, or the submodule at
/// the workspace root (two levels above this crate).
pub fn source_path(crate_dir: &Path) -> PathBuf {
    match std::env::var_os("SHARP_BASIC_REF") {
        Some(dir) => PathBuf::from(dir).join(FILE_NAME),
        None => crate_dir
            .join("../../external/Sharp-BASIC-Ref")
            .join(FILE_NAME),
    }
}

/// Parse `src` and write the generated Rust to `out`. Panics with every problem found.
pub fn generate(src: &Path, out: &Path) {
    let text = std::fs::read_to_string(src).unwrap_or_else(|e| {
        panic!(
            "cannot read {}: {e}\n\
             The keyword table comes from the Sharp-BASIC-Ref submodule; run\n    \
             git submodule update --init\n\
             or set SHARP_BASIC_REF to a Sharp-BASIC-Ref checkout.",
            src.display()
        )
    });
    match parse(&text) {
        Ok((tables, sets)) => {
            let rust = render(&tables, &sets, src);
            std::fs::write(out, rust).expect("write keywords_data.rs");
        }
        Err(errors) => {
            let mut msg = format!("{} has errors:\n", src.display());
            for (line, e) in errors {
                let _ = writeln!(msg, "  {}:{line}: {e}", src.display());
            }
            panic!("{msg}");
        }
    }
}

type Errors = Vec<(usize, String)>;

fn parse(text: &str) -> Result<(Vec<Table>, Vec<Set>), Errors> {
    let mut errors: Errors = Vec::new();
    let mut tables: Vec<Table> = Vec::new();
    let mut sets: Vec<Set> = Vec::new();
    let mut sets_seen = false;
    let mut section = Section::Other;
    // Per table: name -> line, code -> line (duplicate detection).
    let mut seen_names: Vec<HashMap<String, usize>> = Vec::new();
    let mut seen_codes: Vec<HashMap<(u8, u16), usize>> = Vec::new();

    for (i, raw) in text.lines().enumerate() {
        let line_no = i + 1;
        let line = raw.trim();

        if let Some(heading) = line.strip_prefix("## ") {
            let heading = heading.trim();
            section = if heading == "Sets" {
                if sets_seen {
                    errors.push((line_no, "second `## Sets` section".into()));
                }
                sets_seen = true;
                Section::Sets { header_seen: false }
            } else if let Some(rest) = heading.strip_prefix("Table ") {
                match table_id(rest) {
                    Some(id) => {
                        if tables.iter().any(|t| t.id == id) {
                            errors.push((line_no, format!("table `{id}` defined twice")));
                        }
                        tables.push(Table {
                            id,
                            rows: Vec::new(),
                        });
                        seen_names.push(HashMap::new());
                        seen_codes.push(HashMap::new());
                        Section::Table {
                            idx: tables.len() - 1,
                            header_seen: false,
                        }
                    }
                    None => {
                        errors.push((
                            line_no,
                            "table heading must be ``## Table `Id`: title`` with an alphanumeric Id"
                                .into(),
                        ));
                        Section::Other
                    }
                }
            } else {
                Section::Other
            };
            continue;
        }
        if line.starts_with('#') && !line.starts_with("###") {
            // A level-1 heading ends any section; level 3+ stays inside it.
            section = Section::Other;
            continue;
        }
        if !line.starts_with('|') {
            continue;
        }

        let cells = split_row(line);
        match &mut section {
            Section::Other => {}
            Section::Sets { header_seen } => {
                if !*header_seen {
                    if cells.len() != 2 || cells[0] != "Set" {
                        errors.push((line_no, "Sets header must be `| Set | Tables ... |`".into()));
                    }
                    *header_seen = true;
                    continue;
                }
                if is_separator(&cells) {
                    continue;
                }
                if cells.len() != 2 {
                    errors.push((
                        line_no,
                        format!("Sets row has {} columns, expected 2", cells.len()),
                    ));
                    continue;
                }
                let name = match backticked(&cells[0]) {
                    Some(n)
                        if !n.is_empty()
                            && n.chars().all(|c| {
                                c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'
                            }) =>
                    {
                        n
                    }
                    _ => {
                        errors.push((
                            line_no,
                            format!(
                                "set name must be `UPPER_CASE` in backticks, got {:?}",
                                cells[0]
                            ),
                        ));
                        continue;
                    }
                };
                if sets.iter().any(|s| s.name == name) {
                    errors.push((line_no, format!("set `{name}` defined twice")));
                }
                let mut list = Vec::new();
                for part in cells[1].split(',') {
                    match backticked(part.trim()) {
                        Some(id) if !id.is_empty() => list.push(id),
                        _ => errors.push((
                            line_no,
                            format!("table list entry {:?} must be a backticked Id", part.trim()),
                        )),
                    }
                }
                if list.is_empty() {
                    errors.push((line_no, format!("set `{name}` lists no tables")));
                }
                sets.push(Set {
                    name,
                    tables: list,
                    line: line_no,
                });
            }
            Section::Table { idx, header_seen } => {
                let idx = *idx;
                if !*header_seen {
                    if cells.iter().map(String::as_str).ne(TABLE_HEADER) {
                        errors.push((
                            line_no,
                            format!("table header must be `| {} |`", TABLE_HEADER.join(" | ")),
                        ));
                    }
                    *header_seen = true;
                    continue;
                }
                if is_separator(&cells) {
                    continue;
                }
                match parse_row(&cells) {
                    Ok(row) => {
                        if let Some(prev) = seen_names[idx].insert(row.name.clone(), line_no) {
                            errors.push((
                                line_no,
                                format!("keyword `{}` already on line {prev}", row.name),
                            ));
                        }
                        if let Some(prev) = seen_codes[idx].insert((row.len, row.code), line_no) {
                            errors.push((
                                line_no,
                                format!(
                                    "code {} already on line {prev}",
                                    hex_code(row.code, row.len)
                                ),
                            ));
                        }
                        tables[idx].rows.push(row);
                    }
                    Err(e) => errors.push((line_no, e)),
                }
            }
        }
    }

    if !sets_seen {
        errors.push((0, "no `## Sets` section".into()));
    }
    let ids: HashSet<&str> = tables.iter().map(|t| t.id.as_str()).collect();
    for t in &tables {
        if t.rows.is_empty() {
            errors.push((0, format!("table `{}` has no rows", t.id)));
        }
    }
    for s in &sets {
        let mut in_set = HashSet::new();
        for id in &s.tables {
            if !ids.contains(id.as_str()) {
                errors.push((
                    s.line,
                    format!("set `{}` names unknown table `{id}`", s.name),
                ));
            }
            if !in_set.insert(id) {
                errors.push((s.line, format!("set `{}` lists table `{id}` twice", s.name)));
            }
        }
    }

    if errors.is_empty() {
        Ok((tables, sets))
    } else {
        Err(errors)
    }
}

/// ``Pc1500`: title`` -> `Pc1500`.
fn table_id(rest: &str) -> Option<String> {
    let rest = rest.strip_prefix('`')?;
    let end = rest.find('`')?;
    let id = &rest[..end];
    let after = rest[end + 1..].trim_start();
    let ok_id = id.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        && id.chars().all(|c| c.is_ascii_alphanumeric());
    (ok_id && (after.is_empty() || after.starts_with(':'))).then(|| id.to_string())
}

/// Split `| a | b \| c |` into trimmed cells, honouring `\|` as a literal pipe.
fn split_row(line: &str) -> Vec<String> {
    let inner = line.trim().trim_start_matches('|');
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let mut cells = vec![String::new()];
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                cells.last_mut().unwrap().push('|');
                chars.next();
            }
            '|' => cells.push(String::new()),
            _ => cells.last_mut().unwrap().push(c),
        }
    }
    cells.into_iter().map(|c| c.trim().to_string()).collect()
}

fn is_separator(cells: &[String]) -> bool {
    cells
        .iter()
        .all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':'))
}

/// `` `X` `` or ``[`X`](link)`` -> `X`.
fn backticked(cell: &str) -> Option<String> {
    let cell = cell.trim();
    let cell = if cell.starts_with('[') {
        let close = cell.find("](")?;
        if !cell.ends_with(')') {
            return None;
        }
        &cell[1..close]
    } else {
        cell
    };
    let inner = cell.strip_prefix('`')?.strip_suffix('`')?;
    (!inner.contains('`')).then(|| inner.to_string())
}

fn parse_row(cells: &[String]) -> Result<Row, String> {
    if cells.len() != 5 {
        return Err(format!(
            "row has {} columns, expected 5 (escape a pipe in Notes as \\|)",
            cells.len()
        ));
    }
    let name = backticked(&cells[0])
        .filter(|n| !n.is_empty())
        .ok_or_else(|| format!("Keyword must be in backticks, got {:?}", cells[0]))?;
    if !name.chars().all(|c| c.is_ascii_graphic()) || name.chars().any(|c| c.is_ascii_lowercase()) {
        return Err(format!(
            "Keyword `{name}` must be upper-case printable ASCII without spaces"
        ));
    }
    let abbrev = if cells[1].is_empty() {
        name.clone()
    } else {
        backticked(&cells[1])
            .filter(|a| !a.is_empty())
            .ok_or_else(|| format!("Abbrev must be empty or in backticks, got {:?}", cells[1]))?
    };
    if !name.starts_with(&abbrev) {
        return Err(format!("Abbrev `{abbrev}` is not a prefix of `{name}`"));
    }
    let code_cell = &cells[2];
    if !matches!(code_cell.len(), 2 | 4) || !code_cell.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("Code must be 2 or 4 hex digits, got {code_cell:?}"));
    }
    let code = u16::from_str_radix(code_cell, 16).unwrap();
    let len = (code_cell.len() / 2) as u8;
    let kind = cells[3].clone();
    if !KINDS.contains(&kind.as_str()) {
        return Err(format!(
            "Kind must be one of {}, got {kind:?}",
            KINDS.join("|")
        ));
    }
    Ok(Row {
        name,
        abbrev,
        code,
        len,
        kind,
    })
}

/// `code` as the 2 or 4 hex digits it was written with.
fn hex_code(code: u16, len: u8) -> String {
    if len == 1 {
        format!("{code:02X}")
    } else {
        format!("{code:04X}")
    }
}

fn render(tables: &[Table], sets: &[Set], src: &Path) -> String {
    let by_id: HashMap<&str, &Table> = tables.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut s = String::new();
    let _ = writeln!(
        s,
        "// @generated by build.rs from {} — DO NOT EDIT.",
        src.display()
    );
    s.push_str("\n/// One variant per `## Table` section of Keyword-Tokens.md.\n");
    s.push_str("#[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub enum Category {\n");
    for t in tables {
        let _ = writeln!(s, "    {},", t.id);
    }
    s.push_str("}\n");
    for set in sets {
        let list: Vec<&str> = set.tables.iter().map(String::as_str).collect();
        let _ = writeln!(
            s,
            "\n/// Tables {}, in lookup order (later wins).",
            list.join(", ")
        );
        let _ = writeln!(s, "pub static {}: &[Keyword] = &[", set.name);
        for id in &set.tables {
            let t = by_id[id.as_str()];
            for r in &t.rows {
                let _ = writeln!(
                    s,
                    "    Keyword {{ name: {:?}, abbrev: {:?}, code: 0x{}, len: {}, category: Category::{}, kind: Kind::{} }},",
                    r.name, r.abbrev, hex_code(r.code, r.len), r.len, t.id, r.kind
                );
            }
        }
        s.push_str("];\n");
    }
    s
}
