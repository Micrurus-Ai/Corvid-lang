//! A Windows job object that holds a job's runner and every process it
//! starts, so a worker that loses the job's lease stops them all, as a
//! process group does on Unix (`native_jobs`).
//!
//! The runner is started suspended, put in the job, and only then let
//! run, so no process it starts can begin outside the job. A process
//! started inside a job is in it too. The job is not closed with a kill:
//! a run that ends on its own leaves what it started as it would on Unix.
//! Only [`HeldJob::stop`] ends them.

use std::io;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32};
use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject};
use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};

/// How a runner is started so it can be put in its job before it runs.
pub(crate) const START_SUSPENDED: u32 = windows_sys::Win32::System::Threading::CREATE_SUSPENDED;

/// The job one runner and what it starts are held in.
pub(crate) struct HeldJob(HANDLE);

// SAFETY: a job object's handle may be used from any thread.
unsafe impl Send for HeldJob {}
unsafe impl Sync for HeldJob {}

impl HeldJob {
    /// Put `child`, started with [`START_SUSPENDED`], in a job of its own
    /// and let it run. On an error the child has not run; the caller drops
    /// it, which kills it.
    pub(crate) fn hold(child: &tokio::process::Child) -> io::Result<Self> {
        let (Some(process), Some(pid)) = (child.raw_handle(), child.id()) else {
            return Err(io::Error::other("the job's runner ended before it could be held"));
        };
        // SAFETY: both pointers may be null: no attributes, no name.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return Err(io::Error::last_os_error());
        }
        let held = HeldJob(job);
        // SAFETY: `job` is a job handle this owns; `process` is the child's
        // handle, alive while `child` is.
        if unsafe { AssignProcessToJobObject(job, process as HANDLE) } == 0 {
            return Err(io::Error::last_os_error());
        }
        resume(pid)?;
        Ok(held)
    }

    /// Stop every process in the job: the runner and all it started.
    pub(crate) fn stop(&self) {
        // SAFETY: the handle is this job's, open until drop.
        unsafe { TerminateJobObject(self.0, 1) };
    }
}

impl Drop for HeldJob {
    fn drop(&mut self) {
        // SAFETY: the handle is this job's and is closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// Let the suspended process `pid` run: resume its one thread.
fn resume(pid: u32) -> io::Result<()> {
    // SAFETY: a snapshot of every thread; closed below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let mut entry = THREADENTRY32 { dwSize: std::mem::size_of::<THREADENTRY32>() as u32, ..unsafe { std::mem::zeroed() } };
    let mut resumed = 0;
    let mut error = None;
    // SAFETY: `entry` is sized as the call requires; `snapshot` is open.
    let mut more = unsafe { Thread32First(snapshot, &mut entry) } != 0;
    while more {
        if entry.th32OwnerProcessID == pid {
            // SAFETY: a thread of the child, opened only to resume it.
            let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
            if thread.is_null() {
                error = Some(io::Error::last_os_error());
            } else {
                // SAFETY: `thread` is open, and closed at once.
                if unsafe { ResumeThread(thread) } == u32::MAX {
                    error = Some(io::Error::last_os_error());
                } else {
                    resumed += 1;
                }
                unsafe { CloseHandle(thread) };
            }
        }
        // SAFETY: as for `Thread32First`.
        more = unsafe { Thread32Next(snapshot, &mut entry) } != 0;
    }
    // SAFETY: the snapshot is open and closed once.
    unsafe { CloseHandle(snapshot) };
    match (resumed, error) {
        (0, Some(error)) => Err(error),
        (0, None) => Err(io::Error::other("the job's runner had no thread to start")),
        _ => Ok(()),
    }
}
