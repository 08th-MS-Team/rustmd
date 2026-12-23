//! One window for all files (design doc 6.1): hands the files of a second process to the window that is there.

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, HANDLE,
    HWND, LPARAM, WAIT_ABANDONED, WAIT_OBJECT_0, WIN32_ERROR, WPARAM,
};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, IsIconic, SendMessageTimeoutW, SetForegroundWindow, ShowWindow,
    SMTO_ABORTIFHUNG, SMTO_ERRORONEXIT, SW_RESTORE, WM_COPYDATA,
};

use crate::log;
use crate::main_window::{COPY_DATA_OPEN_FILES, WINDOW_CLASS};

/// How long to wait for a window that is starting, closing or busy before opening one of our own.
const PATIENCE_MS: u64 = 10_000;
const RETRY_MS: u32 = 50;

/// The right to have the window. The mutex is owned from before the window is created until it is gone; a
/// process that ends in any other way gives it up too (the wait below then returns WAIT_ABANDONED).
pub struct Instance {
    mutex: Option<HANDLE>,
    /// Another process had to end first: what it wrote on exit (the settings) is newer than what we read.
    pub waited: bool,
}

impl Drop for Instance {
    fn drop(&mut self) {
        if let Some(mutex) = self.mutex.take() {
            unsafe {
                let _ = ReleaseMutex(mutex); // fails harmlessly when another process owns it
                let _ = CloseHandle(mutex);
            }
        }
    }
}

enum HandOver {
    /// The window has the files.
    Accepted,
    /// No window yet, no window any more, or one that is closing or busy.
    NotNow,
    /// There is a window that cannot take messages from this process (it runs as administrator).
    Impossible,
}

/// None when the files went to a running window. Otherwise this process opens its own window and keeps the
/// returned value until that window is gone.
pub fn start(files: &[String], single_instance: bool) -> Option<Instance> {
    unsafe {
        SetLastError(WIN32_ERROR(0));
        let mutex = CreateMutexW(None, true, w!("Local\\rustmd.SingleInstance")).ok();
        let first = GetLastError() != ERROR_ALREADY_EXISTS;
        let mut instance = Instance {
            mutex,
            waited: false,
        };
        let Some(mutex) = mutex else {
            return Some(instance);
        };
        if first || !single_instance {
            return Some(instance);
        }
        let begin = GetTickCount64();
        loop {
            match hand_over(files) {
                HandOver::Accepted => return None,
                HandOver::NotNow => {}
                HandOver::Impossible => return Some(instance),
            }
            instance.waited = true;
            let owned = WaitForSingleObject(mutex, RETRY_MS);
            if owned == WAIT_OBJECT_0 || owned == WAIT_ABANDONED {
                return Some(instance);
            }
            if GetTickCount64() - begin > PATIENCE_MS {
                log::write("the running rustmd did not answer; opening another window");
                return Some(instance);
            }
        }
    }
}

/// Offers the files to every rustmd window. One that is closing refuses them (see WM_COPYDATA there). Asking
/// again is harmless: a file that is already open is only activated.
unsafe fn hand_over(files: &[String]) -> HandOver {
    let joined: Vec<u16> = files
        .iter()
        .flat_map(|f| f.encode_utf16().chain(std::iter::once(b'\n' as u16)))
        .collect();
    let data = COPYDATASTRUCT {
        dwData: COPY_DATA_OPEN_FILES,
        cbData: (joined.len() * 2) as u32,
        lpData: joined.as_ptr() as *mut _,
    };
    let mut outcome = HandOver::NotNow;
    let mut window: Option<HWND> = None;
    loop {
        window = FindWindowExW(None, window, WINDOW_CLASS, PCWSTR::null())
            .ok()
            .filter(|w| !w.is_invalid());
        let Some(existing) = window else {
            return outcome;
        };
        let mut accepted = 0usize;
        SetLastError(WIN32_ERROR(0));
        let sent = SendMessageTimeoutW(
            existing,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&data as *const _ as isize),
            SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
            5000,
            Some(&mut accepted),
        );
        if sent.0 == 0 {
            if GetLastError() == ERROR_ACCESS_DENIED {
                outcome = HandOver::Impossible;
            }
            continue;
        }
        if accepted == 1 {
            if IsIconic(existing).as_bool() {
                let _ = ShowWindow(existing, SW_RESTORE);
            }
            let _ = SetForegroundWindow(existing);
            return HandOver::Accepted;
        }
    }
}
