// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The computer kept from going to sleep by itself while a scanner works:
//! asleep it answers no USB, and the scan is lost. The screen may still go
//! dark, and closing a laptop's lid still puts it to sleep. The idea, and
//! the programs asked, are optiscan135's (`app/desktop.py`, MIT).
//!
//! - Linux: `systemd-inhibit`, nothing where there is no systemd.
//! - macOS: `caffeinate`.
//! - Windows: a state of the thread that scans.

/// The computer kept awake until this is dropped, on the thread that made
/// it.
pub struct Awake {
    #[cfg(unix)]
    held: Option<std::process::Child>,
    /// Windows' is a state of the thread: this stays on it.
    _thread: std::marker::PhantomData<*const ()>,
}

/// Keep the computer awake. Where it cannot be, the scan goes on without.
/// The tests, whose scanners are scripted, leave the system alone.
pub fn keep() -> Awake {
    #[cfg(not(any(test, feature = "testutil")))]
    return hold();
    #[cfg(any(test, feature = "testutil"))]
    Awake {
        #[cfg(unix)]
        held: None,
        _thread: std::marker::PhantomData,
    }
}

#[cfg(unix)]
#[cfg_attr(any(test, feature = "testutil"), allow(dead_code))]
fn hold() -> Awake {
    use std::process::{Command, Stdio};
    // Both end with plenka, whatever becomes of it: `caffeinate` watches
    // it, `cat` reads a pipe that closes with it.
    let mut c = if cfg!(target_os = "macos") {
        let mut c = Command::new("/usr/bin/caffeinate");
        c.args(["-i", "-w", &std::process::id().to_string()]);
        c
    } else {
        let mut c = Command::new("systemd-inhibit");
        c.args(["--what=idle:sleep", "--who=plenka", "--why=Scanning film", "--mode=block", "cat"]);
        c
    };
    let held = c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok();
    Awake { held, _thread: std::marker::PhantomData }
}

#[cfg(unix)]
impl Drop for Awake {
    fn drop(&mut self) {
        let Some(mut c) = self.held.take() else { return };
        // The pipe closed ends `cat`, and `systemd-inhibit` with it: killed,
        // it would leave `cat` behind.
        drop(c.stdin.take());
        if cfg!(target_os = "macos") {
            let _ = c.kill();
        }
        let _ = c.wait();
    }
}

#[cfg(windows)]
mod windows {
    pub const CONTINUOUS: u32 = 0x8000_0000;
    pub const SYSTEM_REQUIRED: u32 = 1;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        /// Any flags are valid; it changes this thread's state alone.
        pub safe fn SetThreadExecutionState(flags: u32) -> u32;
    }
}

#[cfg(windows)]
#[cfg_attr(any(test, feature = "testutil"), allow(dead_code))]
fn hold() -> Awake {
    windows::SetThreadExecutionState(windows::CONTINUOUS | windows::SYSTEM_REQUIRED);
    Awake { _thread: std::marker::PhantomData }
}

#[cfg(windows)]
impl Drop for Awake {
    fn drop(&mut self) {
        windows::SetThreadExecutionState(windows::CONTINUOUS);
    }
}

#[cfg(test)]
mod tests {
    /// Held or not (no systemd, a session without the right), dropping it
    /// ends at once and leaves no process.
    #[test]
    fn let_go_at_once() {
        let start = std::time::Instant::now();
        let a = super::hold();
        #[cfg(unix)]
        let pid = a.held.as_ref().map(|c| c.id());
        drop(a);
        assert!(start.elapsed() < std::time::Duration::from_secs(10));
        #[cfg(target_os = "linux")]
        if let Some(pid) = pid {
            assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists());
        }
        #[cfg(not(target_os = "linux"))]
        #[cfg(unix)]
        let _ = pid;
    }
}
