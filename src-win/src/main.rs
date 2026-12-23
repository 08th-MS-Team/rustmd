//! rustmd.exe: entry point (port of src/win/main.cpp). Settings, single-instance hand-over, message loop.
#![cfg_attr(windows, windows_subsystem = "windows")]
// A constant that fails to resolve in a `match` arm would become a catch-all binding.
#![deny(unreachable_patterns, non_snake_case, bindings_with_variant_name)]

mod resource;

#[cfg(windows)]
mod app_config;
#[cfg(windows)]
mod assets;
#[cfg(windows)]
mod dark_menu;
#[cfg(windows)]
mod dialogs;
#[cfg(windows)]
mod dlg;
#[cfg(windows)]
mod export_dialog;
#[cfg(windows)]
mod file_io;
#[cfg(windows)]
mod file_tree;
#[cfg(windows)]
mod log;
#[cfg(windows)]
mod main_window;
#[cfg(windows)]
mod print_preview;
#[cfg(windows)]
mod print_view;
#[cfg(windows)]
mod settings_dialog;
#[cfg(windows)]
mod shortcuts_dialog;
#[cfg(windows)]
mod sidebar;
#[cfg(windows)]
mod strings;
#[cfg(windows)]
mod tab_bar;
#[cfg(windows)]
mod toolbar;
#[cfg(windows)]
mod ui_colors;
#[cfg(windows)]
mod unsaved;
#[cfg(windows)]
mod util;
#[cfg(windows)]
mod web_host;

#[cfg(not(windows))]
fn main() {
    eprintln!("rustmd.exe needs Windows. On other systems only crates/core is built and tested.");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    std::process::exit(app::run());
}

#[cfg(windows)]
mod app {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, LPARAM, WPARAM,
    };
    use windows::Win32::Globalization::SetThreadUILanguage;
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{CreateMutexW, GetStartupInfoW, STARTUPINFOW};
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, FindWindowW, GetMessageW, IsIconic, SendMessageTimeoutW,
        SetForegroundWindow, ShowWindow, TranslateAcceleratorW, TranslateMessage, MSG,
        SHOW_WINDOW_CMD, SMTO_ABORTIFHUNG, SW_RESTORE, SW_SHOWDEFAULT, WM_COPYDATA,
    };

    use crate::app_config::AppConfig;
    use crate::main_window::{MainWindow, COPY_DATA_OPEN_FILES, WINDOW_CLASS};
    use crate::web_host::end_browser_process;

    const LANG_JAPANESE: u16 = 0x11;
    const LANG_ENGLISH: u16 = 0x09;
    const SUBLANG_DEFAULT: u16 = 0x01;
    const SUBLANG_ENGLISH_US: u16 = 0x01;
    const STARTF_USESHOWWINDOW: u32 = 0x1;

    fn makelangid(primary: u16, sub: u16) -> u16 {
        (sub << 10) | primary
    }

    /// Resolved here: a running instance has a different current directory.
    fn command_line_files() -> Vec<String> {
        std::env::args_os()
            .skip(1)
            .map(|a| {
                let path = std::path::PathBuf::from(&a);
                std::path::absolute(&path)
                    .unwrap_or(path)
                    .to_string_lossy()
                    .into_owned()
            })
            .collect()
    }

    /// Hands the files to an already running window (design doc Q3). Returns false when there is none.
    fn forward_to_running_instance(files: &[String]) -> bool {
        unsafe {
            let Ok(existing) = FindWindowW(WINDOW_CLASS, PCWSTR::null()) else {
                return false;
            };
            if existing.is_invalid() {
                return false;
            }
            let joined: Vec<u16> = files
                .iter()
                .flat_map(|f| f.encode_utf16().chain(std::iter::once(b'\n' as u16)))
                .collect();
            let data = COPYDATASTRUCT {
                dwData: COPY_DATA_OPEN_FILES,
                cbData: (joined.len() * 2) as u32,
                lpData: joined.as_ptr() as *mut _,
            };
            let mut result = 0usize;
            SendMessageTimeoutW(
                existing,
                WM_COPYDATA,
                WPARAM(0),
                LPARAM(&data as *const _ as isize),
                SMTO_ABORTIFHUNG,
                5000,
                Some(&mut result),
            );
            if IsIconic(existing).as_bool() {
                let _ = ShowWindow(existing, SW_RESTORE);
            }
            let _ = SetForegroundWindow(existing);
            true
        }
    }

    /// The show command the process was started with (wWinMain's nCmdShow).
    fn show_command() -> SHOW_WINDOW_CMD {
        let mut info = STARTUPINFOW {
            cb: std::mem::size_of::<STARTUPINFOW>() as u32,
            ..Default::default()
        };
        unsafe { GetStartupInfoW(&mut info) };
        if info.dwFlags.0 & STARTF_USESHOWWINDOW != 0 {
            SHOW_WINDOW_CMD(info.wShowWindow as i32)
        } else {
            SW_SHOWDEFAULT
        }
    }

    pub fn run() -> i32 {
        unsafe {
            if CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_err() {
                return 1;
            }
            let mut config = AppConfig::default();
            config.load();
            // Opened before any window exists so a crash during start-up is logged too (Log=1).
            crate::log::open(
                &format!("{}\\rustmd.log", crate::main_window::data_directory()),
                config.settings.log,
            );
            crate::log::install_crash_log();
            crate::log::write("startup: settings loaded");
            // The exe carries Japanese and English resources; the thread UI language picks which ones
            // LoadString, menus and dialogs use. Set before any window or string is created.
            let _ = SetThreadUILanguage(if config.settings.language == "en" {
                makelangid(LANG_ENGLISH, SUBLANG_ENGLISH_US)
            } else {
                makelangid(LANG_JAPANESE, SUBLANG_DEFAULT)
            });
            let files = command_line_files();

            // The mutex tells a second process that a window exists (or is about to).
            let mutex = CreateMutexW(
                None,
                false,
                windows::core::w!("Local\\rustmd.SingleInstance"),
            );
            let already_running = GetLastError() == ERROR_ALREADY_EXISTS;
            if already_running
                && config.settings.single_instance
                && forward_to_running_instance(&files)
            {
                if let Ok(m) = mutex {
                    let _ = CloseHandle(m);
                }
                CoUninitialize();
                return 0;
            }

            let mut exit_code = 1;
            let instance = GetModuleHandleW(None).unwrap_or_default().into();
            // The window is only reached through this pointer while the message loop runs (the window
            // procedure uses the same address), and freed after the loop.
            let window = Box::into_raw(MainWindow::new(config));
            if (*window).create(instance, show_command(), files) {
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    // Enter and Down in the sidebar's filter box move to its list (before Enter becomes a beep).
                    if (*window).on_filter_key(&msg) {
                        continue;
                    }
                    let accelerators = (*window).accelerators();
                    if !accelerators.is_invalid()
                        && TranslateAcceleratorW((*window).hwnd(), accelerators, &msg) != 0
                    {
                        continue;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                exit_code = msg.wParam.0 as i32;
            }
            let browser_pid = (*window).browser_process_id();
            drop(Box::from_raw(window));
            end_browser_process(browser_pid);
            if let Ok(m) = mutex {
                let _ = CloseHandle(m);
            }
            CoUninitialize();
            exit_code
        }
    }
}
