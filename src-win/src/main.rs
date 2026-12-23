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
mod single_instance;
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
    use windows::Win32::Globalization::SetThreadUILanguage;
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{GetStartupInfoW, STARTUPINFOW};
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, TranslateAcceleratorW, TranslateMessage, MSG,
        SHOW_WINDOW_CMD, SW_SHOWDEFAULT,
    };

    use crate::app_config::AppConfig;
    use crate::main_window::MainWindow;
    use crate::single_instance;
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

            let Some(running) = single_instance::start(&files, config.settings.single_instance)
            else {
                CoUninitialize();
                return 0;
            };
            if running.waited {
                config.load();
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
            // The window is gone and everything is written: a process waiting for that can go on.
            drop(running);
            end_browser_process(browser_pid);
            CoUninitialize();
            exit_code
        }
    }
}
