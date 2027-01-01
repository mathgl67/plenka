// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Long work over while the user is elsewhere: a notification of the
//! desktop (`plenka_roll::notify`), if the preferences ask for it.

use super::App;
use crate::i18n::tr;
use eframe::egui;
use std::time::{Duration, Instant};

/// Work sooner over than this is not told.
const LONG: Duration = Duration::from_secs(20);

/// What is over.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Over {
    Scan,
    Preview,
    Export,
}

#[derive(Default)]
pub(super) struct Away {
    /// Notifications are asked for (kept between runs).
    pub on: bool,
    /// Since when the scanner works.
    pub scanning: Option<Instant>,
    /// What was told.
    #[cfg(test)]
    pub told: Vec<(String, String)>,
}

impl App {
    /// The box that asks for notifications.
    pub(super) fn notify_choice(&mut self, ui: &mut egui::Ui) {
        crate::widgets::checkbox(ui, &mut self.away.on, tr!("Notify when a scan or an export ends"))
            .on_hover_text(tr!("A notification of the desktop, for work of more than 20 seconds that ends, well or not, while another window is in front"));
    }

    /// `over` and not by the user's Stop, with the window behind: told when
    /// it took long.
    pub(super) fn tell_away(&mut self, over: Over) {
        let export = self.export.as_ref();
        let took = match over {
            Over::Export => export.map(|e| e.made.took),
            _ => self.away.scanning.map(|t| t.elapsed()),
        };
        if !self.away.on || took.is_none_or(|t| t < LONG) {
            return;
        }
        let ended = match over {
            Over::Export => export.and_then(|e| e.done.clone()).unwrap_or(Ok(())).map(|()| {
                let n = export.map_or(0, |e| e.made.files);
                if n == 1 { tr!("1 file").to_string() } else { tr!("{} files", n) }
            }),
            _ => self.scan.status.clone().unwrap_or(Ok(String::new())),
        };
        let title = match (over, ended.is_ok()) {
            (Over::Scan, true) => tr!("The scan is finished"),
            (Over::Scan, false) => tr!("The scan stopped"),
            (Over::Preview, true) => tr!("The preview is ready"),
            (Over::Preview, false) => tr!("The preview failed"),
            (Over::Export, true) => tr!("The export is finished"),
            (Over::Export, false) => tr!("The export failed"),
        };
        // A preview with its frames has nothing to add: the roll, then.
        let roll = || self.dir.as_ref().and_then(|d| d.file_name()).unwrap_or_default().to_string_lossy().into_owned();
        let body = Some(ended.unwrap_or_else(|e| e)).filter(|t| !t.is_empty()).unwrap_or_else(roll);
        #[cfg(test)]
        self.away.told.push((title.to_string(), body.clone()));
        plenka_roll::notify::send(title.to_string(), body);
    }
}
