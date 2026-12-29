// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Ctrl+C (SIGINT) and SIGTERM ask the command line's work to stop, by
//! [`Report::cancelled`](crate::progress::Report::cancelled), instead of ending the program
//! in the middle of a transfer: a V600 would be left with its carriages out. A second one
//! ends it at once, as without this. Idea and first patch: afternoonwork (issue #1).

use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Duration;

const SIGINT: i32 = 2;
const SIGTERM: i32 = 15;
/// What `signal` takes for the system's own ways.
const DEFAULT: usize = 0;
const IGNORED: usize = 1;

/// The signal that came; 0: none.
static CAME: AtomicI32 = AtomicI32::new(0);

unsafe extern "C" {
    /// The C library's, on Windows too.
    fn signal(number: i32, handler: usize) -> usize;
}

/// Only what is allowed in the middle of anything: an atomic, and `signal`.
extern "C" fn asked(number: i32) {
    CAME.store(number, Ordering::Relaxed);
    for n in [SIGINT, SIGTERM] {
        // SAFETY: `signal` may be called from a handler; the next one ends the program.
        unsafe { signal(n, DEFAULT) };
    }
}

/// From now on the first signal asks to stop. For the work that asks whether to: any
/// other would no longer be stopped by it.
pub fn listen() {
    for n in [SIGINT, SIGTERM] {
        // SAFETY: `asked` has the type of a handler, and does only what one may.
        unsafe {
            // Ignored by the one who started plenka (`nohup`, a script's `&`): still.
            if signal(n, asked as *const () as usize) == IGNORED {
                signal(n, IGNORED);
            }
        }
    }
    // Told from here, a handler may not print. Work that stops at once has nothing to tell.
    std::thread::spawn(|| {
        while came().is_none() {
            std::thread::sleep(Duration::from_millis(200));
        }
        crate::progress::tell("\nStopping... Ctrl+C again quits at once: the scanner may then have to be switched off and on.\n");
    });
}

/// The signal that asked to stop.
pub fn came() -> Option<i32> {
    Some(CAME.load(Ordering::Relaxed)).filter(|&n| n != 0)
}

/// The exit code of a program that this signal stopped, as shells tell it.
pub fn exit_code(signal: i32) -> u8 {
    128u8.saturating_add(u8::try_from(signal).unwrap_or(0))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::os::unix::process::ExitStatusExt;
    use std::process::{Command, Stdio};

    /// Not a test by itself: the work of the one below, which nothing stops.
    #[test]
    fn deaf() {
        if let Some(how) = std::env::var_os("PLENKA_TEST_DEAF") {
            // Not as the tests were started: in a script's `&`, SIGINT is ignored.
            // SAFETY: one of the system's own ways.
            unsafe { signal(SIGINT, if how == "ignored" { IGNORED } else { DEFAULT }) };
            listen();
            eprintln!("ready");
            std::thread::sleep(Duration::from_secs(60));
        }
    }

    #[test]
    fn the_second_signal_ends_what_does_not_stop() {
        for (how, name, number) in [("", "-INT", SIGINT), ("", "-TERM", SIGTERM), ("ignored", "-TERM", SIGTERM)] {
            let mut c = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "interrupt::tests::deaf", "--nocapture"])
                .env("PLENKA_TEST_DEAF", how)
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let send = |name: &str, id: u32| assert!(Command::new("kill").args([name, &id.to_string()]).status().unwrap().success());
            let kill = |id| send(name, id);
            let mut told = BufReader::new(c.stderr.take().unwrap()).lines().map(Result::unwrap);
            assert!(told.any(|l| l == "ready"));
            if how == "ignored" {
                // Else the one below would be the second, and end it untold.
                send("-INT", c.id());
                std::thread::sleep(Duration::from_millis(100));
            }
            kill(c.id());
            assert!(told.any(|l| l.starts_with("Stopping")), "the first is told");
            assert!(c.try_wait().unwrap().is_none(), "and does not end it");
            kill(c.id());
            assert_eq!(c.wait().unwrap().signal(), Some(number));
        }
        assert_eq!((exit_code(SIGINT), exit_code(SIGTERM)), (130, 143));
    }
}
