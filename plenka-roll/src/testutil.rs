// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Helpers shared by the tests.

use crate::progress::{Event, Report};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// An empty directory for one test, under the system temp directory,
/// removed with what it holds when dropped (when the test ends, passed
/// or failed).
pub struct TmpDir(PathBuf);

impl std::ops::Deref for TmpDir {
    type Target = PathBuf;

    fn deref(&self) -> &PathBuf {
        &self.0
    }
}

impl Drop for TmpDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A [`TmpDir`] named after the test; a number keeps two tests that give
/// the same name apart.
pub fn tmp_dir(name: &str) -> TmpDir {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("plenka-test-{}-{n}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    TmpDir(d)
}

/// The lines told.
#[derive(Default)]
pub struct Lines(pub std::sync::Mutex<Vec<String>>);

impl Lines {
    pub fn text(&self) -> String {
        self.0.lock().unwrap().join("\n")
    }
}

impl Report for Lines {
    fn event(&self, e: Event<'_>) {
        if let Event::Line(s) = e {
            self.0.lock().unwrap().push(s);
        }
    }
}
