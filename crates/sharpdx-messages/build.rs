//! Generate the wording (`$OUT_DIR/texts_data.rs`) from `messages/messages.txt`.

use std::path::Path;

#[path = "../sharpdx/build/messages.rs"]
mod messages;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../sharpdx/build/messages.rs");
    let table = messages::source_path(Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()));
    println!("cargo:rerun-if-changed={}", table.display());
    let out = std::env::var("OUT_DIR").unwrap();
    messages::write_texts(&messages::read(&table), &Path::new(&out).join("texts_data.rs"));
}
