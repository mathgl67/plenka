//! Minimal baseline TIFF writer: uncompressed, little-endian, one strip.
//! Enough for 8/16-bit gray and RGB. Files over 4 GiB would need BigTIFF.

use std::io::{self, Write};

use escil::esci::job::Image;

fn entry(out: &mut Vec<u8>, tag: u16, kind: u16, count: u32, value: u32) {
    out.extend_from_slice(&tag.to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&value.to_le_bytes());
}

const SHORT: u16 = 3;
const LONG: u16 = 4;
const RATIONAL: u16 = 5;

pub fn write(mut w: impl Write, img: &Image) -> io::Result<()> {
    let spp = img.color.samples_per_pixel();
    let bps = img.color.bits_per_sample();
    let data_len = u32::try_from(img.data.len()).map_err(|_| io::Error::other("image too large for TIFF"))?;

    // Layout: header (8) | extra values | IFD | pixel data.
    let mut extra = Vec::new();
    let bps_offset = 8 + extra.len() as u32;
    for _ in 0..spp {
        extra.extend_from_slice(&(bps as u16).to_le_bytes());
    }
    let res_offset = 8 + extra.len() as u32;
    extra.extend_from_slice(&img.resolution.to_le_bytes());
    extra.extend_from_slice(&1u32.to_le_bytes());

    const ENTRIES: u16 = 13;
    let ifd_offset = 8 + extra.len() as u32;
    let ifd_len = 2 + ENTRIES as u32 * 12 + 4;
    let data_offset = ifd_offset + ifd_len;

    let mut ifd = Vec::new();
    ifd.extend_from_slice(&ENTRIES.to_le_bytes());
    entry(&mut ifd, 256, LONG, 1, img.width);
    entry(&mut ifd, 257, LONG, 1, img.height);
    if spp == 1 {
        entry(&mut ifd, 258, SHORT, 1, bps);
    } else {
        entry(&mut ifd, 258, SHORT, spp, bps_offset);
    }
    entry(&mut ifd, 259, SHORT, 1, 1); // no compression
    entry(&mut ifd, 262, SHORT, 1, if spp == 1 { 1 } else { 2 }); // BlackIsZero / RGB
    entry(&mut ifd, 273, LONG, 1, data_offset);
    entry(&mut ifd, 277, SHORT, 1, spp);
    entry(&mut ifd, 278, LONG, 1, img.height);
    entry(&mut ifd, 279, LONG, 1, data_len);
    entry(&mut ifd, 282, RATIONAL, 1, res_offset);
    entry(&mut ifd, 283, RATIONAL, 1, res_offset);
    entry(&mut ifd, 284, SHORT, 1, 1); // chunky
    entry(&mut ifd, 296, SHORT, 1, 2); // inches
    ifd.extend_from_slice(&0u32.to_le_bytes());

    w.write_all(b"II*\0")?;
    w.write_all(&ifd_offset.to_le_bytes())?;
    w.write_all(&extra)?;
    w.write_all(&ifd)?;
    w.write_all(&img.data)?;
    w.flush()
}
