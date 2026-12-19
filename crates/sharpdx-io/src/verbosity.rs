//! Progress messages.

/// Print a progress message to stderr when `verbose` is set.
pub fn narrate(verbose: bool, msg: impl AsRef<str>) {
    if verbose {
        eprintln!("{}", msg.as_ref());
    }
}
