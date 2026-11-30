//! Common dialogs.

use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, FileSaveDialog, IFileDialog, IShellItem, SHCreateItemFromParsingName,
    FOS_FORCEFILESYSTEM, SIGDN_FILESYSPATH,
};

use crate::resource::*;
use crate::strings::{from_pwstr, load_string, wide};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Markdown,
    Html,
    Pdf,
}

/// Shows the open / save dialog. `suggested_path` preselects a folder and file name when not empty.
pub fn show_file_dialog(
    owner: HWND,
    save: bool,
    suggested_path: &str,
    kind: FileKind,
) -> Option<String> {
    unsafe {
        let clsid = if save {
            &FileSaveDialog
        } else {
            &FileOpenDialog
        };
        let dialog: IFileDialog = CoCreateInstance(clsid, None, CLSCTX_INPROC_SERVER).ok()?;

        let (filters, default_ext): (Vec<(String, &str)>, &str) = match kind {
            FileKind::Html => (
                vec![
                    (load_string(IDS_FILTER_HTML, &[]), "*.html;*.htm"),
                    (load_string(IDS_FILTER_ALL, &[]), "*.*"),
                ],
                "html",
            ),
            FileKind::Pdf => (
                vec![
                    (load_string(IDS_FILTER_PDF, &[]), "*.pdf"),
                    (load_string(IDS_FILTER_ALL, &[]), "*.*"),
                ],
                "pdf",
            ),
            FileKind::Markdown => (
                vec![
                    (
                        load_string(IDS_FILTER_MARKDOWN, &[]),
                        "*.md;*.markdown;*.mdown;*.mkd",
                    ),
                    (load_string(IDS_FILTER_TEXT, &[]), "*.txt"),
                    (load_string(IDS_FILTER_ALL, &[]), "*.*"),
                ],
                "md",
            ),
        };
        let strings: Vec<(Vec<u16>, Vec<u16>)> =
            filters.iter().map(|(n, s)| (wide(n), wide(s))).collect();
        let specs: Vec<COMDLG_FILTERSPEC> = strings
            .iter()
            .map(|(n, s)| COMDLG_FILTERSPEC {
                pszName: PCWSTR(n.as_ptr()),
                pszSpec: PCWSTR(s.as_ptr()),
            })
            .collect();
        let _ = dialog.SetFileTypes(&specs);
        let ext = wide(default_ext);
        let _ = dialog.SetDefaultExtension(PCWSTR(ext.as_ptr()));

        if let Ok(options) = dialog.GetOptions() {
            let _ = dialog.SetOptions(options | FOS_FORCEFILESYSTEM);
        }

        if !suggested_path.is_empty() {
            let slash = suggested_path.rfind(['\\', '/']);
            let name = match slash {
                Some(i) => &suggested_path[i + 1..],
                None => suggested_path,
            };
            if save && !name.is_empty() {
                let w = wide(name);
                let _ = dialog.SetFileName(PCWSTR(w.as_ptr()));
            }
            if let Some(i) = slash {
                let folder = wide(&suggested_path[..i]);
                if let Ok(item) =
                    SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(folder.as_ptr()), None)
                {
                    let _ = dialog.SetFolder(&item);
                }
            }
        }

        dialog.Show(Some(owner)).ok()?; // includes cancel
        let item = dialog.GetResult().ok()?;
        let path = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let text = from_pwstr(path.0);
        CoTaskMemFree(Some(path.0 as *const _));
        Some(text)
    }
}
