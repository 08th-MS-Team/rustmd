//! Keeps copies of the unsaved text in `rustmd.data\unsaved` while the app runs, and finds those a run that did
//! not end normally left behind (design doc 11). The files are described in `rustmd_core::unsaved`.
//!
//! Writing (with a flush to the disk) happens on a thread of its own, in order, so a slow drive does not hold
//! up the window.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;

use rustmd_core::file_change::FileStamp;
use rustmd_core::unsaved::{
    index_name, parse_unsaved, run_of, serialize_unsaved, text_name, UnsavedTab,
};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::CreateMutexW;

use crate::file_io::{read_file, write_file_atomic};
use crate::strings::wide;

/// Tells other processes that a run is still alive: a named mutex, which the system closes with the process.
struct RunMark(isize);

impl RunMark {
    /// None when the run is alive in another process (or already claimed by one).
    fn claim(run: &str) -> Option<RunMark> {
        let name = wide(&format!("Local\\rustmd.unsaved.{run}"));
        unsafe {
            let handle = CreateMutexW(None, false, PCWSTR(name.as_ptr())).ok()?;
            let taken = GetLastError() == ERROR_ALREADY_EXISTS;
            let mark = RunMark(handle.0 as isize);
            (!taken).then_some(mark)
        }
    }
}

impl Drop for RunMark {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(HANDLE(self.0 as *mut _));
        }
    }
}

/// An unsaved tab of a run that did not end normally.
pub struct Found {
    pub tab: UnsavedTab,
    pub text: String,
}

/// What such a run left. Its files stay until `Copies::take_over`; no other process touches them meanwhile.
pub struct Orphan {
    run: String,
    pub tabs: Vec<Found>,
    _mark: RunMark,
}

fn file_names(dir: &str) -> Vec<String> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

fn remove_run(dir: &str, run: &str) {
    for name in file_names(dir) {
        if run_of(&name) == Some(run) {
            let _ = std::fs::remove_file(format!("{dir}\\{name}"));
        }
    }
    let _ = std::fs::remove_dir(dir); // only when it is empty now
}

/// Runs that are not alive any more but left copies.
pub fn find_orphans(dir: &str) -> Vec<Orphan> {
    let names = file_names(dir);
    let mut runs: Vec<&str> = names.iter().filter_map(|n| run_of(n)).collect();
    runs.sort_unstable();
    runs.dedup();
    let mut found = Vec::new();
    for run in runs {
        let Some(mark) = RunMark::claim(run) else {
            continue;
        };
        // Without an index the run ended before its first copies were complete; what it had opened is still in
        // session.json.
        let index = read_file(&format!("{dir}\\{}", index_name(run))).unwrap_or_default();
        let tabs = parse_unsaved(&String::from_utf8_lossy(&index))
            .into_iter()
            .filter_map(|tab| {
                let bytes = read_file(&format!("{dir}\\{}", tab.file)).ok()?;
                let text = String::from_utf8_lossy(&bytes).into_owned();
                Some(Found { tab, text })
            })
            .collect();
        found.push(Orphan {
            run: run.to_owned(),
            tabs,
            _mark: mark,
        });
    }
    found
}

/// One unsaved tab as it is now.
pub struct Current<'a> {
    pub id: i32,
    /// Changes with every new copy of the text.
    pub serial: u64,
    pub text: &'a str,
    pub path: &'a str,
    pub title: String,
    pub stamp: FileStamp,
    pub origin: Option<u64>,
}

enum Job {
    Write(String, Vec<u8>),
    Remove(String),
    TakeOver(Orphan),
    Clear,
}

struct Worker {
    jobs: Sender<Job>,
    thread: JoinHandle<()>,
}

/// The copies of this run.
#[derive(Default)]
pub struct Copies {
    dir: String,
    run: String,
    mark: Option<RunMark>,
    worker: Option<Worker>,
    /// Set when the copies are not needed any more: writes still waiting are skipped.
    done: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
    reported: bool,
    /// (serial, entry) of the tabs written.
    written: Vec<(u64, UnsavedTab)>,
}

impl Copies {
    pub fn new(dir: String) -> Copies {
        let run = format!("{}-{}", std::process::id(), unsafe { GetTickCount64() });
        Copies {
            mark: RunMark::claim(&run),
            dir,
            run,
            ..Copies::default()
        }
    }

    /// Brings the files in line with the unsaved tabs. Does nothing when nothing changed.
    pub fn update(&mut self, tabs: &[Current]) {
        if self.mark.is_none() || self.done.load(Ordering::Relaxed) {
            return;
        }
        let new: Vec<(u64, UnsavedTab)> = tabs
            .iter()
            .map(|t| {
                let entry = UnsavedTab {
                    file: text_name(&self.run, t.id),
                    path: t.path.to_owned(),
                    title: t.title.clone(),
                    stamp: t.stamp,
                    origin: t.origin,
                };
                (t.serial, entry)
            })
            .collect();
        if new == self.written {
            return;
        }
        let old = std::mem::replace(&mut self.written, new);
        let now = self.written.clone();
        // The texts first, so that the index never names a file that is not there; removals last.
        for (tab, (serial, entry)) in tabs.iter().zip(&now) {
            if !old.iter().any(|(s, e)| s == serial && e.file == entry.file) {
                self.send(Job::Write(entry.file.clone(), tab.text.as_bytes().to_vec()));
            }
        }
        if old.iter().map(|(_, e)| e).ne(now.iter().map(|(_, e)| e)) {
            let name = index_name(&self.run);
            if now.is_empty() {
                self.send(Job::Remove(name));
            } else {
                let index: Vec<UnsavedTab> = now.iter().map(|(_, e)| e.clone()).collect();
                self.send(Job::Write(name, serialize_unsaved(&index).into_bytes()));
            }
        }
        for (_, entry) in old {
            if !now.iter().any(|(_, e)| e.file == entry.file) {
                self.send(Job::Remove(entry.file));
            }
        }
    }

    /// Removes what another run left, once everything given to `update` so far has been written.
    pub fn take_over(&mut self, orphan: Orphan) {
        self.send(Job::TakeOver(orphan));
    }

    /// True once, when a copy could not be written.
    pub fn take_failure(&mut self) -> bool {
        let failed = self.failed.load(Ordering::Relaxed) && !self.reported;
        self.reported |= failed;
        failed
    }

    /// The run ends. With `keep` the copies stay for the next start; otherwise everything has been saved
    /// elsewhere (or given up by the user) and they are removed.
    pub fn finish(&mut self, keep: bool) {
        if !keep {
            self.done.store(true, Ordering::Relaxed);
            if self.worker.is_some() {
                self.send(Job::Clear);
            }
        }
        if let Some(worker) = self.worker.take() {
            drop(worker.jobs);
            let _ = worker.thread.join();
        }
    }

    fn send(&mut self, job: Job) {
        let worker = self.worker.get_or_insert_with(|| {
            let (jobs, waiting) = channel();
            let (dir, run) = (self.dir.clone(), self.run.clone());
            let (done, failed) = (self.done.clone(), self.failed.clone());
            Worker {
                jobs,
                thread: std::thread::spawn(move || work(&dir, &run, waiting, &done, &failed)),
            }
        });
        let _ = worker.jobs.send(job);
    }
}

fn work(dir: &str, run: &str, jobs: Receiver<Job>, done: &AtomicBool, failed: &AtomicBool) {
    for job in jobs {
        match job {
            Job::Write(name, bytes) => {
                if done.load(Ordering::Relaxed) {
                    continue;
                }
                let _ = std::fs::create_dir_all(dir);
                if write_file_atomic(&format!("{dir}\\{name}"), &bytes, false).is_err() {
                    failed.store(true, Ordering::Relaxed);
                }
            }
            Job::Remove(name) => {
                let _ = std::fs::remove_file(format!("{dir}\\{name}"));
                let _ = std::fs::remove_dir(dir); // only when it is empty now
            }
            Job::TakeOver(orphan) => {
                // If a write failed, the other run's files are the only copies: leave them for the next start.
                if done.load(Ordering::Relaxed) || !failed.load(Ordering::Relaxed) {
                    remove_run(dir, &orphan.run);
                }
            }
            Job::Clear => remove_run(dir, run),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustmd_core::unsaved::text_hash;

    fn temp_dir(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("rustmd-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.to_string_lossy().into_owned()
    }

    /// Runs of one process differ only in their start tick; the tests run at the same time.
    fn next_run(dir: &str) -> Copies {
        loop {
            std::thread::sleep(std::time::Duration::from_millis(20));
            let run = Copies::new(dir.to_owned());
            if run.mark.is_some() {
                return run;
            }
        }
    }

    fn current(id: i32, serial: u64, text: &str) -> Current<'_> {
        Current {
            id,
            serial,
            text,
            path: "",
            title: format!("無題 {id}"),
            stamp: FileStamp::default(),
            origin: Some(text_hash(text)),
        }
    }

    /// A run that ends without `finish(false)` leaves its last copies; the next one finds and takes them over.
    #[test]
    fn copies_survive_a_run_that_did_not_end_normally() {
        let dir = temp_dir("unsaved");
        let mut run = next_run(&dir);
        run.update(&[current(1, 1, "古い"), current(2, 2, "閉じる")]);
        run.update(&[current(1, 3, "新しい")]);
        assert!(find_orphans(&dir).is_empty(), "the run is alive");
        run.finish(true);
        assert!(!run.take_failure());
        drop(run); // closes the mutex, as the end of the process does

        let mut orphans = find_orphans(&dir);
        assert_eq!(orphans.len(), 1);
        assert!(find_orphans(&dir).is_empty(), "claimed");
        let tabs = &orphans[0].tabs;
        assert_eq!(tabs.len(), 1);
        assert_eq!(tabs[0].text, "新しい");
        assert_eq!(tabs[0].tab.title, "無題 1");

        let mut next = next_run(&dir);
        next.update(&[current(1, 1, "新しい")]);
        next.take_over(orphans.remove(0));
        next.finish(true);
        drop(next);
        assert_eq!(
            find_orphans(&dir).len(),
            1,
            "only the copies of the second run"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_normal_end_leaves_nothing() {
        let dir = temp_dir("unsaved-end");
        let mut run = next_run(&dir);
        run.update(&[current(1, 1, "a")]);
        run.update(&[]);
        run.update(&[current(1, 2, "b")]);
        run.finish(false);
        assert!(!std::path::Path::new(&dir).exists());
        // A run without unsaved text makes no folder.
        let mut run = next_run(&dir);
        run.update(&[]);
        run.finish(false);
        assert!(!std::path::Path::new(&dir).exists());
    }

    #[test]
    fn a_failed_write_keeps_the_other_runs_copies() {
        let dir = temp_dir("unsaved-full");
        let mut run = next_run(&dir);
        run.update(&[current(1, 1, "a")]);
        run.finish(true);
        drop(run);
        let orphan = find_orphans(&dir).remove(0);
        let mut next = next_run(&dir);
        // A folder with the name of the text file: it cannot be written.
        std::fs::create_dir(format!("{dir}\\{}", text_name(&next.run, 1))).unwrap();
        next.update(&[current(1, 1, "a")]);
        next.take_over(orphan);
        next.finish(true);
        assert!(next.take_failure());
        assert!(!next.take_failure(), "reported once");
        drop(next);
        let left = find_orphans(&dir);
        assert!(left.iter().any(|o| o.tabs.iter().any(|t| t.text == "a")));
        drop(left);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
