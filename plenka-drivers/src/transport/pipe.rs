// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! What the drivers do with USB endpoints, apart from nusb: the tests have
//! endpoints of their own.

use std::collections::VecDeque;
use std::time::Duration;

use nusb::descriptors::{ConfigurationDescriptor, TransferType};
use nusb::transfer::{Buffer, BulkOrInterrupt, Completion, Direction, EndpointDirection, TransferError};
use nusb::{Endpoint, MaybeFuture};

use crate::{Error, Result};

/// An endpoint, one way.
pub(crate) trait Pipe {
    /// The size of a packet.
    fn packet(&self) -> usize;
    /// One transfer, cancelled after `timeout`.
    fn transfer(&mut self, buffer: Buffer, timeout: Duration) -> Completion;
    /// Let it work again after a stall.
    fn unstall(&mut self);
}

impl<T: BulkOrInterrupt, D: EndpointDirection> Pipe for Endpoint<T, D> {
    fn packet(&self) -> usize {
        self.max_packet_size().max(1)
    }

    fn transfer(&mut self, buffer: Buffer, timeout: Duration) -> Completion {
        self.transfer_blocking(buffer, timeout)
    }

    fn unstall(&mut self) {
        let _ = self.clear_halt().wait();
    }
}

/// All of `data`, in one transfer. A stall is left as it is.
pub(crate) fn write(pipe: &mut impl Pipe, data: &[u8], timeout: Duration) -> Result<()> {
    let c = pipe.transfer(data.to_vec().into(), timeout);
    c.status?;
    if c.actual_len != data.len() {
        return Err(Error::Protocol(format!("short write: {} of {} bytes", c.actual_len, data.len())));
    }
    Ok(())
}

/// `result`, its pipe working again if it stalled.
pub(crate) fn unstalled<T>(pipe: &mut impl Pipe, result: Result<T>) -> Result<T> {
    if let Err(Error::Transfer(TransferError::Stall)) = result {
        pipe.unstall();
    }
    result
}

/// One transfer of up to one packet: whatever comes within `timeout`,
/// possibly nothing.
pub(crate) fn read_packet(pipe: &mut impl Pipe, timeout: Duration) -> Result<Vec<u8>> {
    let c = pipe.transfer(Buffer::new(pipe.packet()), timeout);
    match c.status {
        Ok(()) => Ok(c.buffer[..c.actual_len].to_vec()),
        Err(TransferError::Cancelled) => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

/// `len` bytes, those in `pending` first; a surplus is left there for the
/// next read.
pub(crate) fn read_exact(pipe: &mut impl Pipe, pending: &mut VecDeque<u8>, len: usize, timeout: Duration) -> Result<Vec<u8>> {
    // A zero-length packet can end a transfer, but a device that keeps
    // sending nothing would make this loop spin.
    let mut empty = 0;
    while pending.len() < len {
        // IN transfers must be a multiple of the packet size.
        let want = (len - pending.len()).next_multiple_of(pipe.packet());
        let c = pipe.transfer(Buffer::new(want), timeout);
        let status = c.status.map_err(Error::from);
        unstalled(pipe, status)?;
        if c.actual_len == 0 {
            empty += 1;
            if empty > 8 {
                return Err(Error::Protocol(format!("device sends empty packets ({} of {len} bytes read)", pending.len())));
            }
            continue;
        }
        empty = 0;
        pending.extend(&c.buffer[..c.actual_len]);
    }
    Ok(pending.drain(..len).collect())
}

/// `len` bytes of an image added to `into`, in transfers of `most` bytes or
/// less (whole packets).
pub(crate) fn read_image(pipe: &mut impl Pipe, len: usize, most: usize, timeout: Duration, into: &mut Vec<u8>) -> Result<()> {
    let mut left = len;
    while left > 0 {
        let c = pipe.transfer(Buffer::new(left.min(most).next_multiple_of(pipe.packet())), timeout);
        c.status?;
        if c.actual_len == 0 || c.actual_len > left {
            return Err(Error::Protocol(format!("{} bytes of image data where {left} of {len} were left", c.actual_len)));
        }
        into.extend_from_slice(&c.buffer[..c.actual_len]);
        left -= c.actual_len;
    }
    Ok(())
}

/// Read by `read` until nothing comes (or 512 MiB went by): the number of
/// bytes dropped.
pub(crate) fn drain(mut read: impl FnMut() -> Result<Vec<u8>>) -> Result<usize> {
    let mut total = 0;
    loop {
        let got = read()?;
        if got.is_empty() || total > 512 << 20 {
            return Ok(total);
        }
        total += got.len();
    }
}

/// An interface of a device, and its bulk endpoints.
pub(crate) struct Alternate {
    pub number: u8,
    /// Its class, subclass and protocol.
    pub kind: (u8, u8, u8),
    pub bulk: Vec<(Direction, u8)>,
    /// Its interrupt endpoint in: what the device tells by itself.
    pub tells: Option<u8>,
}

pub(crate) fn alternates(config: &ConfigurationDescriptor) -> Vec<Alternate> {
    let bulk = |e: &nusb::descriptors::EndpointDescriptor| (e.transfer_type() == TransferType::Bulk).then(|| (e.direction(), e.address()));
    let tells = |e: &nusb::descriptors::EndpointDescriptor| e.transfer_type() == TransferType::Interrupt && e.direction() == Direction::In;
    config
        .interface_alt_settings()
        .map(|a| Alternate {
            number: a.interface_number(),
            kind: (a.class(), a.subclass(), a.protocol()),
            bulk: a.endpoints().filter_map(|e| bulk(&e)).collect(),
            tells: a.endpoints().find(tells).map(|e| e.address()),
        })
        .collect()
}

/// The first interface of a kind that `fits` with bulk endpoints both ways:
/// its number, its first one in and its first one out.
pub(crate) fn both_ways(all: &[Alternate], fits: impl Fn((u8, u8, u8)) -> bool) -> Option<(u8, u8, u8)> {
    all.iter().filter(|a| fits(a.kind)).find_map(|a| {
        let first = |way| a.bulk.iter().find(|b| b.0 == way).map(|b| b.1);
        Some((a.number, first(Direction::In)?, first(Direction::Out)?))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An endpoint of packets of 4 bytes, and what its transfers come to.
    #[derive(Default)]
    struct Scripted {
        next: VecDeque<std::result::Result<Vec<u8>, TransferError>>,
        /// The bytes sent, or how many were asked.
        sent: Vec<Vec<u8>>,
        asked: Vec<usize>,
        unstalled: usize,
    }

    impl Scripted {
        fn of(next: impl IntoIterator<Item = std::result::Result<Vec<u8>, TransferError>>) -> Scripted {
            Scripted { next: next.into_iter().collect(), ..Default::default() }
        }
    }

    impl Pipe for Scripted {
        fn packet(&self) -> usize {
            4
        }

        fn transfer(&mut self, buffer: Buffer, _: Duration) -> Completion {
            self.sent.push(buffer.to_vec());
            self.asked.push(buffer.requested_len());
            let (data, status) = match self.next.pop_front().expect("a transfer not expected") {
                Ok(d) => (d, Ok(())),
                Err(e) => (Vec::new(), Err(e)),
            };
            Completion { actual_len: data.len(), buffer: data.into(), status }
        }

        fn unstall(&mut self) {
            self.unstalled += 1;
        }
    }

    const SOON: Duration = Duration::from_secs(1);

    #[test]
    fn a_write_is_whole_or_an_error() {
        // What a transfer out comes to: as many bytes as were taken.
        let mut p = Scripted::of([Ok(vec![0; 3]), Ok(vec![0; 2]), Err(TransferError::Stall), Err(TransferError::Cancelled)]);
        write(&mut p, b"abc", SOON).unwrap();
        assert_eq!(p.sent, [b"abc"]);
        assert_eq!(write(&mut p, b"abc", SOON).unwrap_err().to_string(), "protocol error: short write: 2 of 3 bytes");
        let stalled = write(&mut p, b"abc", SOON);
        assert!(matches!(stalled, Err(Error::Transfer(TransferError::Stall))) && p.unstalled == 0);
        assert!(unstalled(&mut p, stalled).is_err() && p.unstalled == 1, "told still, and the pipe works again");
        let late = write(&mut p, b"abc", SOON);
        assert!(matches!(unstalled(&mut p, late), Err(Error::Timeout)) && p.unstalled == 1);
    }

    #[test]
    fn a_read_keeps_what_comes_too_much() {
        let mut p = Scripted::of([Ok(vec![1, 2, 3, 4]), Ok(vec![]), Ok(vec![5, 6, 7])]);
        let mut pending = VecDeque::new();
        assert_eq!(read_exact(&mut p, &mut pending, 6, SOON).unwrap(), [1, 2, 3, 4, 5, 6]);
        assert_eq!(p.asked, [8, 4, 4], "whole packets, and only what is missing");
        assert_eq!(read_exact(&mut p, &mut pending, 1, SOON).unwrap(), [7]);
        assert!(p.asked.len() == 3 && pending.is_empty(), "nothing asked for what was there");
    }

    #[test]
    fn a_read_ends_with_a_device_that_sends_nothing() {
        // Eight empty packets are borne, then something, then nine.
        let empty = |n| std::iter::repeat_n(Ok(vec![]), n);
        let mut p = Scripted::of(empty(8).chain([Ok(vec![1])]).chain(empty(9)));
        let e = read_exact(&mut p, &mut VecDeque::new(), 2, SOON).unwrap_err().to_string();
        assert!(e.ends_with("device sends empty packets (1 of 2 bytes read)"), "{e}");
        assert!(p.next.is_empty());
        let mut p = Scripted::of([Err(TransferError::Stall), Err(TransferError::Disconnected)]);
        assert!(read_exact(&mut p, &mut VecDeque::new(), 2, SOON).is_err() && p.unstalled == 1);
        assert!(read_exact(&mut p, &mut VecDeque::new(), 2, SOON).is_err() && p.unstalled == 1);
    }

    #[test]
    fn a_packet_may_not_come() {
        let mut p = Scripted::of([Ok(vec![9, 8]), Err(TransferError::Cancelled), Err(TransferError::Disconnected)]);
        assert_eq!(read_packet(&mut p, SOON).unwrap(), [9, 8]);
        assert_eq!(read_packet(&mut p, SOON).unwrap(), []);
        assert!(read_packet(&mut p, SOON).is_err());
        assert_eq!(p.asked, [4; 3]);
    }

    #[test]
    fn what_comes_unasked_is_dropped_until_quiet() {
        let mut p = Scripted::of([Ok(vec![1; 4]), Ok(vec![1; 3]), Err(TransferError::Cancelled)]);
        assert_eq!(drain(|| read_packet(&mut p, SOON)).unwrap(), 7);
        let mut p = Scripted::of([Ok(vec![1; 4]), Err(TransferError::Disconnected)]);
        assert!(drain(|| read_packet(&mut p, SOON)).is_err());
    }

    #[test]
    fn an_image_comes_in_pieces() {
        let mut p = Scripted::of([Ok(vec![1; 8]), Ok(vec![2; 3]), Ok(vec![3; 2])]);
        let mut image = vec![0];
        read_image(&mut p, 13, 8, SOON, &mut image).unwrap();
        assert_eq!(image, [&[0][..], &[1; 8], &[2; 3], &[3; 2]].concat(), "after what was there");
        assert_eq!(p.asked, [8, 8, 4]);
        let mut p = Scripted::of([Ok(vec![1; 13])]);
        read_image(&mut p, 13, usize::MAX, SOON, &mut image).unwrap();
        assert_eq!(p.asked, [16]);
        for (wrong, told) in [(0, "0 bytes of image data where 5 of 5"), (6, "6 bytes of image data where 5 of 5")] {
            let e = read_image(&mut Scripted::of([Ok(vec![1; wrong])]), 5, 8, SOON, &mut image).unwrap_err().to_string();
            assert!(e.contains(told), "{e}");
        }
        let late = read_image(&mut Scripted::of([Err(TransferError::Cancelled)]), 5, 8, SOON, &mut image);
        assert!(matches!(late, Err(Error::Timeout)));
    }

    #[test]
    fn the_interface_with_bulk_endpoints_both_ways() {
        use Direction::{In, Out};
        let of = |number, kind, bulk: &[(Direction, u8)]| Alternate { number, kind, bulk: bulk.to_vec(), tells: None };
        let all = [
            of(0, (7, 1, 2), &[(Out, 1), (In, 0x81)]),
            of(1, (0xFF, 0, 0xFF), &[(In, 0x82)]),
            of(2, (0xFF, 0, 0xFF), &[(Out, 3), (In, 0x83), (In, 0x84), (Out, 4)]),
            of(3, (0xFF, 0, 0xFF), &[(Out, 5), (In, 0x85)]),
        ];
        assert_eq!(both_ways(&all, |k| k.0 == 0xFF), Some((2, 0x83, 3)), "not the one that only reads, and the first of each");
        assert_eq!(both_ways(&all, |k| k.0 == 6), None);
    }
}
