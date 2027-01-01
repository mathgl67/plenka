// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A notification of the desktop: work that took long is over, told to who
//! went on with something else.
//!
//! - Linux: the desktop's notifications, by D-Bus; in a Flatpak, its
//!   Notification portal.
//! - macOS: `osascript`, under the name of Script Editor.
//! - Windows: none ([`CAN`]): it asks for an installed program.

/// Whether this system can be asked for one.
pub const CAN: bool = cfg!(unix);

/// Show `title` and, under it, `body`. In the background: a desktop that
/// does not answer holds nothing up, and one without notifications shows
/// none. The tests leave the system alone.
pub fn send(title: String, body: String) {
    #[cfg(not(any(test, feature = "testutil")))]
    std::thread::spawn(move || show(&title, &body));
    #[cfg(any(test, feature = "testutil"))]
    drop((title, body));
}

#[cfg(target_os = "linux")]
#[cfg_attr(any(test, feature = "testutil"), allow(dead_code))]
fn show(title: &str, body: &str) -> bool {
    use std::collections::HashMap;
    use zbus::zvariant::Value;
    let ask = || -> zbus::Result<()> {
        let bus = zbus::blocking::connection::Builder::session()?.method_timeout(std::time::Duration::from_secs(5)).build()?;
        if crate::sandbox::flatpak_id().is_some() {
            let what = HashMap::from([("title", Value::from(title)), ("body", Value::from(body))]);
            bus.call_method(Some("org.freedesktop.portal.Desktop"), "/org/freedesktop/portal/desktop", Some("org.freedesktop.portal.Notification"), "AddNotification", &("plenka", what))?;
        } else {
            let hints = HashMap::from([("desktop-entry", Value::from("io.github.mathgl67.plenka"))]);
            let what = ("plenka", 0u32, "", title, plain(body), Vec::<&str>::new(), hints, -1i32);
            bus.call_method(Some("org.freedesktop.Notifications"), "/org/freedesktop/Notifications", Some("org.freedesktop.Notifications"), "Notify", &what)?;
        }
        Ok(())
    };
    ask().is_ok()
}

/// `text` for a desktop that reads a notification's body as markup.
#[cfg(target_os = "linux")]
#[cfg_attr(any(test, feature = "testutil"), allow(dead_code))]
fn plain(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(all(unix, not(target_os = "linux")))]
#[cfg_attr(any(test, feature = "testutil"), allow(dead_code))]
fn show(title: &str, body: &str) -> bool {
    use std::process::{Command, Stdio};
    // The texts are arguments, not a part of the script.
    Command::new("/usr/bin/osascript")
        .args(["-e", "on run what", "-e", "display notification (item 2 of what) with title (item 1 of what)", "-e", "end run", "--", title, body])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(windows)]
#[cfg_attr(any(test, feature = "testutil"), allow(dead_code))]
fn show(_: &str, _: &str) -> bool {
    false
}

#[cfg(test)]
mod tests {
    /// Shown, to be seen on the desktop.
    #[test]
    #[ignore = "shows a notification"]
    fn shown_to_be_seen() {
        assert!(super::show("plenka", "3 frames scanned <b>& kept</b>"));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_text_is_not_markup() {
        assert_eq!(super::plain("a <b> & c"), "a &lt;b&gt; &amp; c");
    }
}
