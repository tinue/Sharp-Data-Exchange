//! Generate the C header (`include/sharpdx.h` at the workspace root) via cbindgen, from
//! the `sharpdx` library (its public constants, e.g. `MAX_LINE_NUMBER`; `cbindgen.toml`
//! excludes its internal ones) followed by this crate (the C ABI).
//!
//! The header is committed so C/Swift embedders don't need the Rust toolchain; a test
//! (`src/tests.rs::header_is_current`) checks the committed copy.

use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=cbindgen.toml");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../sharpdx/src");

    let crate_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let out = Path::new(&crate_dir).join("../../include/sharpdx.h");
    // The library is parsed as a source file ahead of this crate, which keeps the order
    // of the header the same as when the C ABI was a module at the library's end.
    let lib_src = Path::new(&crate_dir).join("../sharpdx/src/lib.rs");

    let config = cbindgen::Config::from_file(Path::new(&crate_dir).join("cbindgen.toml"))
        .unwrap_or_default();

    match cbindgen::Builder::new()
        .with_src(&lib_src)
        .with_crate(&crate_dir)
        .with_config(config)
        .generate()
    {
        Ok(bindings) => {
            bindings.write_to_file(&out);
        }
        Err(e) => {
            // Don't hard-fail the build on a transient cbindgen parse issue; the drift
            // test will still catch a stale header.
            println!("cargo:warning=cbindgen failed: {e}");
        }
    }
}
