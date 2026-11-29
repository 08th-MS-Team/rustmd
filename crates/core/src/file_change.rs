//! What to do when a document changed on disk while it is open (design doc 6.9).

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FileStamp {
    pub exists: bool,
    /// Opaque, compared for equality only.
    pub write_time: u64,
    pub size: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ExternalChange {
    /// Unchanged.
    None,
    /// Reload silently.
    Reload,
    /// Ask before reloading (there are unsaved edits, or auto reload is off).
    Ask,
    /// The file disappeared (or was renamed).
    Deleted,
    /// It is back after having been missing.
    Restored,
}

pub fn classify_change(
    known: &FileStamp,
    now: &FileStamp,
    dirty: bool,
    auto_reload: bool,
) -> ExternalChange {
    if known == now {
        return ExternalChange::None;
    }
    if !now.exists {
        return if known.exists {
            ExternalChange::Deleted
        } else {
            ExternalChange::None
        };
    }
    if !known.exists {
        return ExternalChange::Restored;
    }
    if auto_reload && !dirty {
        ExternalChange::Reload
    } else {
        ExternalChange::Ask
    }
}
