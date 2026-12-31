// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! What was said to the scanner and what it answered, kept in memory for
//! the report a user sends (never the image, nor a firmware: a long
//! message is told by its length and its last byte).

use super::{Drain, Transport};
use crate::canon::Wire;
use crate::plustek::Bus;
use crate::Result;
use std::collections::VecDeque;
use std::fmt::Write;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Sessions kept, the latest.
const SESSIONS: usize = 4;
/// Lines kept of a session: its first ones, and its last ones.
const FIRST: usize = 300;
const LINES: usize = 1000;
/// The longest message written in full, bytes: above, only its length.
const FULL: usize = 200;

struct Line {
    /// Since the session began.
    at: Duration,
    text: String,
    times: usize,
}

struct Session {
    name: String,
    began: Instant,
    lines: Vec<Line>,
    dropped: usize,
}

/// The exchanges of the latest sessions, shared by what records them.
#[derive(Clone, Default)]
pub struct ExchangeLog(Arc<Mutex<VecDeque<Session>>>);

impl ExchangeLog {
    /// `inner`'s exchanges from now on, as a new session.
    pub fn record<T>(&self, name: &str, inner: T) -> Logged<T> {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if all.len() == SESSIONS {
            all.pop_front();
        }
        all.push_back(Session { name: name.to_string(), began: Instant::now(), lines: Vec::new(), dropped: 0 });
        Logged { inner, log: self.clone() }
    }

    fn push(&self, text: String) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(s) = all.back_mut() else { return };
        let l = &mut s.lines;
        l.push(Line { at: s.began.elapsed(), text, times: 1 });
        // An exchange repeated (the blocks of an image, a status polled) is
        // counted on the first of them.
        let n = l.len();
        if n >= 4 && l[n - 4].text == l[n - 2].text && l[n - 3].text == l[n - 1].text {
            l.truncate(n - 2);
            l[n - 4].times += 1;
            l[n - 3].times += 1;
        }
        if l.len() > LINES {
            l.remove(FIRST);
            s.dropped += 1;
        }
    }

    /// The sessions in words, the oldest first.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for s in self.0.lock().unwrap_or_else(PoisonError::into_inner).iter() {
            let _ = writeln!(out, "-- {}, {:.0} s ago", s.name, s.began.elapsed().as_secs_f64());
            for (i, l) in s.lines.iter().enumerate() {
                if i == FIRST && s.dropped > 0 {
                    let _ = writeln!(out, "         ({} lines left out)", s.dropped);
                }
                let times = if l.times > 1 { format!("  (x{})", l.times) } else { String::new() };
                let _ = writeln!(out, "{:8.2} {}{times}", l.at.as_secs_f64(), l.text);
            }
        }
        out
    }
}

fn told(sign: char, data: &[u8]) -> String {
    match data.last() {
        Some(last) if data.len() > FULL => format!("{sign} {} bytes, the last {last:#04x}", data.len()),
        _ => {
            let hex: Vec<String> = data.iter().map(|b| format!("{b:02x}")).collect();
            let ascii: String = data.iter().map(|&b| if b.is_ascii_graphic() || b == b' ' { b as char } else { '.' }).collect();
            format!("{sign} {} |{ascii}|", hex.join(" "))
        }
    }
}

/// A transport whose exchanges go to an [`ExchangeLog`].
pub struct Logged<T> {
    inner: T,
    log: ExchangeLog,
}

impl<T> Logged<T> {
    pub fn into_inner(self) -> T {
        self.inner
    }
}

impl<T: Transport> Transport for Logged<T> {
    fn write(&mut self, data: &[u8]) -> Result<()> {
        self.log.push(told('>', data));
        self.inner.write(data).inspect_err(|e| self.log.push(format!("> error: {e}")))
    }

    fn read_exact(&mut self, len: usize) -> Result<Vec<u8>> {
        let r = self.inner.read_exact(len);
        self.log.push(match &r {
            Ok(d) => told('<', d),
            Err(e) => format!("< error, {len} bytes asked: {e}"),
        });
        r
    }
}

/// The registers of an OpticFilm; a table or the image by its length.
impl<T: Bus> Bus for Logged<T> {
    fn control_out(&mut self, value: u16, index: u16, data: &[u8]) -> Result<()> {
        self.log.push(format!("> {value:04x} {index:04x} {}", super::hex(data)));
        self.inner.control_out(value, index, data).inspect_err(|e| self.log.push(format!("> error: {e}")))
    }

    fn control_in(&mut self, value: u16, index: u16, len: usize) -> Result<Vec<u8>> {
        let r = self.inner.control_in(value, index, len);
        self.log.push(match &r {
            Ok(d) => format!("< {value:04x} {index:04x} {}", super::hex(d)),
            Err(e) => format!("< {value:04x} {index:04x} error: {e}"),
        });
        r
    }

    fn bulk_out(&mut self, data: &[u8]) -> Result<()> {
        self.log.push(format!("> {} bytes", data.len()));
        self.inner.bulk_out(data).inspect_err(|e| self.log.push(format!("> error: {e}")))
    }

    fn bulk_in(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()> {
        let r = self.inner.bulk_in(len, into);
        self.log.push(match &r {
            Ok(()) => format!("< {len} bytes"),
            Err(e) => format!("< error, {len} bytes asked: {e}"),
        });
        r
    }

    fn interrupt(&mut self, timeout: Duration) -> Result<Option<u8>> {
        let r = self.inner.interrupt(timeout);
        match &r {
            Ok(Some(b)) => self.log.push(format!("< interrupt {b:02x}")),
            Ok(None) => {}
            Err(e) => self.log.push(format!("< interrupt error: {e}")),
        }
        r
    }

    fn sleep(&mut self, time: Duration) {
        self.inner.sleep(time)
    }

    fn now(&self) -> Duration {
        self.inner.now()
    }
}

impl<T: Wire> Wire for Logged<T> {
    fn send(&mut self, op: u8, data: &[u8]) -> Result<()> {
        self.log.push(format!("> {op:02x} {}", super::hex(data)));
        self.inner.send(op, data).inspect_err(|e| self.log.push(format!("> error: {e}")))
    }

    fn ask(&mut self, op: u8, page: u8, len: usize) -> Result<Vec<u8>> {
        let r = self.inner.ask(op, page, len);
        self.log.push(match &r {
            Ok(d) => format!("< {op:02x} {page:02x} {}", super::hex(d)),
            Err(e) => format!("< {op:02x} {page:02x} error: {e}"),
        });
        r
    }

    fn read(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()> {
        let r = self.inner.read(len, into);
        self.log.push(match &r {
            Ok(()) => format!("< {len} bytes"),
            Err(e) => format!("< error, {len} bytes asked: {e}"),
        });
        r
    }

    fn sleep(&mut self, time: Duration) {
        self.inner.sleep(time)
    }

    fn now(&self) -> Duration {
        self.inner.now()
    }
}

impl<T: Drain> Drain for Logged<T> {
    fn drain(&mut self, quiet: Duration) -> Result<usize> {
        let n = self.inner.drain(quiet)?;
        if n > 0 {
            self.log.push(format!("< {n} bytes discarded"));
        }
        Ok(n)
    }

    fn timeout(&self) -> Duration {
        self.inner.timeout()
    }

    fn set_timeout(&mut self, timeout: Duration) {
        self.inner.set_timeout(timeout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::mock::{MockTransport, Step};
    use Step::{Read, Silence, Unsolicited, Write};

    #[test]
    fn exchanges_are_told_without_the_image() {
        let log = ExchangeLog::default();
        let mut script = vec![Unsolicited(vec![0; 3]), Write(vec![0x1C, b'G']), Read(vec![2, 0x12])];
        let mut block = vec![0x41; 5000];
        block.push(0x12);
        for _ in 0..5 {
            script.extend([Read(block.clone()), Write(vec![6])]);
        }
        script.push(Silence);
        let mut t = log.record("a scanner", MockTransport::new(script));
        t.set_timeout(Duration::from_secs(3));
        assert_eq!((t.timeout().as_secs(), t.drain(Duration::ZERO).unwrap()), (3, 3));
        t.write(&[0x1C, b'G']).unwrap();
        t.read_exact(2).unwrap();
        for _ in 0..5 {
            t.read_exact(5001).unwrap();
            t.write(&[6]).unwrap();
        }
        t.read_exact(1).unwrap_err();
        assert!(t.into_inner().finished());
        let text = log.text();
        for part in ["-- a scanner, 0 s ago", "< 3 bytes discarded", "> 1c 47 |.G|", "< 02 12 |..|", "< 5001 bytes, the last 0x12  (x5)", "> 06 |.|  (x5)", "< error, 1 bytes asked: "] {
            assert!(text.contains(part), "{part} in\n{text}");
        }
        assert!(!text.contains("41 41") && text.lines().count() == 7, "{text}");
    }

    #[test]
    fn the_first_and_last_lines_of_the_latest_sessions() {
        let log = ExchangeLog::default();
        log.push("before any session".into());
        for s in 0..SESSIONS + 1 {
            log.record(&format!("session {s}"), ());
        }
        for i in 0..LINES + 50 {
            log.push(format!("line {i}."));
        }
        let text = log.text();
        assert!(!text.contains("session 0") && text.contains("session 1") && !text.contains("before any"));
        assert!(text.contains("(50 lines left out)"));
        assert!(text.contains("line 299.") && !text.contains("line 300.") && !text.contains("line 349.") && text.contains("line 350.") && text.contains("line 1049."));
    }
}
