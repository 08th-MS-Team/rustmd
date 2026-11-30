//! "Tools > File association": registry values under HKEY_CURRENT_USER\Software\Classes that add rustmd to the
//! "Open with" list of the document extensions (design doc 3.3: written only on explicit request).
//! Windows lets only the user pick the default app, so this never takes over an extension.

pub const PROG_ID: &str = "rustmd.md";
pub const APP_KEY: &str = "Applications\\rustmd.exe";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistryValue {
    /// Relative to Software\Classes.
    pub key: String,
    /// Empty = default value.
    pub name: String,
    pub data: String,
}

fn rv(key: impl Into<String>, name: impl Into<String>, data: impl Into<String>) -> RegistryValue {
    RegistryValue {
        key: key.into(),
        name: name.into(),
        data: data.into(),
    }
}

fn valid_ext(ext: &str) -> bool {
    ext.len() >= 2 && ext.starts_with('.')
}

/// Values to write. `exe_path` is the full path of rustmd.exe, `description` the file type name shown by Explorer.
pub fn association_values(
    exe_path: &str,
    extensions: &[String],
    description: &str,
) -> Vec<RegistryValue> {
    let command = format!("\"{exe_path}\" \"%1\"");
    let icon = format!("\"{exe_path}\",0");
    let mut values = vec![
        rv(PROG_ID, "", description),
        rv(format!("{PROG_ID}\\DefaultIcon"), "", icon.clone()),
        rv(
            format!("{PROG_ID}\\shell\\open\\command"),
            "",
            command.clone(),
        ),
        rv(APP_KEY, "FriendlyAppName", "rustmd"),
        rv(format!("{APP_KEY}\\DefaultIcon"), "", icon),
        rv(format!("{APP_KEY}\\shell\\open\\command"), "", command),
    ];
    for ext in extensions.iter().filter(|e| valid_ext(e)) {
        values.push(rv(format!("{ext}\\OpenWithProgids"), PROG_ID, ""));
        values.push(rv(format!("{APP_KEY}\\SupportedTypes"), ext.clone(), ""));
    }
    values
}

/// What to remove: whole keys (with subkeys) and single values (key, name).
#[derive(Clone, Debug, Default)]
pub struct AssociationCleanup {
    pub keys: Vec<String>,
    /// `data` unused.
    pub values: Vec<RegistryValue>,
}

pub fn association_cleanup(extensions: &[String]) -> AssociationCleanup {
    AssociationCleanup {
        keys: vec![PROG_ID.to_owned(), APP_KEY.to_owned()],
        values: extensions
            .iter()
            .filter(|e| valid_ext(e))
            .map(|ext| rv(format!("{ext}\\OpenWithProgids"), PROG_ID, ""))
            .collect(),
    }
}
