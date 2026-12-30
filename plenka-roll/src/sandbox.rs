// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! plenka in a Flatpak (`flatpak/`): what the sandbox keeps from it is asked
//! from the desktop's portals instead.

/// The application's ID when plenka runs in a Flatpak.
pub fn flatpak_id() -> Option<String> {
    if !cfg!(target_os = "linux") || !std::path::Path::new("/.flatpak-info").exists() {
        return None;
    }
    std::env::var("FLATPAK_ID").ok().filter(|id| !id.is_empty())
}
