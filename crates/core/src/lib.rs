//! OS-independent logic for mdview.
//!
//! Nothing in this crate may depend on Windows APIs, Tauri or a GUI toolkit,
//! so that `cargo test -p mdview-core` runs on Linux.

/// Application name used for file names such as `mdview.ini`.
pub const APP_NAME: &str = "mdview";

/// Crate version (same as the workspace version).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_set() {
        assert!(!VERSION.is_empty());
        assert_eq!(APP_NAME, "mdview");
    }
}
