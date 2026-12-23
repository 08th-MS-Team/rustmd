//! OS-independent logic for rustmd (port of the C++ `src/core`).
//!
//! Nothing in this crate may depend on Windows APIs or a GUI toolkit,
//! so that `cargo test -p rustmd-core` runs on Linux (design doc ch.16).

pub mod asset_path;
pub mod association;
pub mod bridge_message;
pub mod clipboard_html;
pub mod closed_tabs;
pub mod command_ids;
pub mod doc_files;
pub mod file_change;
pub mod file_tree;
pub mod ini;
pub mod keymap;
pub mod menu;
pub mod outline;
pub mod palette;
pub mod paste_image;
pub mod path_util;
pub mod session;
pub mod settings;
pub mod tab_layout;
pub mod text_codec;
pub mod theme;
pub mod unsaved;
pub mod utf;

/// Application name used for file names such as `rustmd.ini`.
pub const APP_NAME: &str = "rustmd";

/// Crate version (same as the workspace version).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
