// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A camera that answers as another did, from what `plenka dev camera --record` wrote of it.
//! What was left out of it is zeros here.

use super::*;

/// An operation recorded.
struct Exchange {
    code: u16,
    params: Vec<u32>,
    sent: Option<Vec<u8>>,
    data: Option<Vec<u8>>,
    /// None: the answer never came.
    response: Option<u16>,
}

pub struct Replay {
    all: Vec<Exchange>,
    next: usize,
    /// The events told, each after so many operations.
    events: VecDeque<(usize, Vec<u8>)>,
    wire: Wire,
}

fn number(t: &str) -> u32 {
    t.strip_prefix("0x").map_or_else(|| t.parse(), |h| u32::from_str_radix(h, 16)).unwrap_or_else(|_| panic!("not a number: {t}"))
}

/// A length, then the first bytes.
fn bytes(t: &[&str]) -> Vec<u8> {
    let hex = t.get(1).copied().unwrap_or("");
    let mut v: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
    v.resize(number(t[0]) as usize, 0);
    v
}

impl Replay {
    /// From the text of a recording; lines that begin by `#` say something else.
    pub fn of(text: &str) -> Replay {
        let mut all: Vec<Exchange> = Vec::new();
        let mut events = VecDeque::new();
        for line in text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
            let t: Vec<&str> = line.split_whitespace().skip(1).collect();
            match t[..] {
                [">", "data", ref d @ ..] => all.last_mut().expect("data before any operation").sent = Some(bytes(d)),
                [">", code, ref p @ ..] => all.push(Exchange { code: number(code) as u16, params: p.iter().map(|p| number(p)).collect(), sent: None, data: None, response: None }),
                ["<", "data", ref d @ ..] => all.last_mut().expect("an answer to nothing").data = Some(bytes(d)),
                ["<", code] => all.last_mut().expect("an answer to nothing").response = Some(number(code) as u16),
                ["*", code, ref p @ ..] => events.push_back((all.len(), event(number(code) as u16, &p.iter().map(|p| number(p)).collect::<Vec<_>>()))),
                // Of another transaction, or an error: nothing came.
                ["<" | "!", ..] => {}
                _ => panic!("not a line of a recording: {line}"),
            }
        }
        Replay { all, next: 0, events, wire: Wire::default() }
    }
}

impl Bus for Replay {
    fn send(&mut self, c: &[u8]) -> Result<()> {
        let long = |i: usize| u32::from_le_bytes(c[i..i + 4].try_into().unwrap());
        let (kind, code, id) = (long(4) as u16, (long(4) >> 16) as u16, long(8));
        if kind == DATA {
            let was = self.all[self.next - 1].sent.as_deref();
            assert_eq!(was.map(<[u8]>::len), Some(c.len() - HEADER), "data of another length for {code:#06x}");
            return Ok(());
        }
        let params: Vec<u32> = (HEADER..c.len()).step_by(4).map(long).collect();
        let same = |e: &Exchange| e.code == code && e.params == params;
        // How many times a thing is asked while waiting depends on the time it takes: some are
        // passed over, and the last answer serves again.
        let at = self.all[self.next..].iter().position(same).map(|n| self.next + n).or_else(|| self.all[..self.next].iter().rposition(same));
        let at = at.unwrap_or_else(|| panic!("not in the recording: {code:#06x} {params:x?}"));
        self.next = self.next.max(at + 1);
        let e = &self.all[at];
        self.wire.out.clear();
        if let Some(d) = &e.data {
            self.wire.put(DATA, code, id, d);
        }
        if let Some(r) = e.response {
            self.wire.put(RESPONSE, r, id, &[]);
        }
        Ok(())
    }

    fn receive(&mut self, max: usize) -> Result<Vec<u8>> {
        self.wire.receive(max)
    }

    fn packet(&self) -> usize {
        Wire::PACKET
    }

    fn event(&mut self) -> Result<Option<Vec<u8>>> {
        let next = self.next;
        Ok(self.events.pop_front_if(|e| e.0 <= next).map(|e| e.1))
    }

    fn sleep(&mut self, _: Duration) {}
}
