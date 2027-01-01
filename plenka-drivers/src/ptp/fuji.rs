// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A Fujifilm in "USB tether shooting" (`docs/fuji.md`; tried on an X-T3): the standard's
//! operations, and the maker's settings. Its pictures stay in its own memory once read, and
//! it takes back its settings only without them: those released from here are deleted
//! there once safe on the computer, and nothing else ever is.
//!
//! The order of a live view's picture (described, read, deleted) and of a release is
//! libgphoto2's (LGPL-2.1-or-later, `camlibs/ptp2`, by Marcus Meissner and others).

use super::*;

const GET_STORE_INFO: u16 = 0x1005;
const LIST_OBJECTS: u16 = 0x1007;
const DELETE_OBJECT: u16 = 0x100B;
const CAPTURE: u16 = 0x100E;
const END_LIVE_VIEW: u16 = 0x1018;
const START_LIVE_VIEW: u16 = 0x101C;

const FOCUS_MODE: u16 = 0x500A;
const QUALITY: u16 = 0xD018;
const MAGNIFIER: u16 = 0xD01B;
/// The apertures of the lens mounted, a text: `200,220,250`.
pub(super) const LENS_APERTURES: u16 = 0xD38D;
/// The live view as bright as the picture: 1, as an X-T3 has it.
const EXPOSURE_PREVIEW: u16 = 0xD359;
const FOCUS_PLACE: u16 = 0xD171;
/// Who has the settings: 1 the camera, 2 the computer.
const PRIORITY: u16 = 0xD207;
/// What [`CAPTURE`] does.
const ACTION: u16 = 0xD208;
const FOCUSED: u16 = 0xD209;
/// 4: nothing on the card.
const ON_CARD: u16 = 0xD20C;

/// The live view's picture, always this one.
const LIVE: u32 = 0x8000_0001;
/// The kind of a store that is the camera's memory, not a card.
const FIXED_RAM: u16 = 3;
const NO_OBJECT: u16 = 0x2009;

/// The longest a setting takes.
const SOON: Duration = Duration::from_secs(5);
/// The longest a picture takes to be there, beyond its exposure.
const COMES: Duration = Duration::from_secs(15);

/// An X-T3's pictures; what a part shows is told in its pixels.
const WHOLE: (u32, u32) = (6240, 4160);

/// Exposure times by thirds of a stop from 60 s, as cameras write them.
const TIMES: [(u16, u16); 64] = [
    (60, 1), (50, 1), (40, 1), (30, 1), (25, 1), (20, 1), (15, 1), (13, 1), (10, 1), (8, 1), (6, 1), (5, 1), (4, 1), (16, 5), (5, 2), (2, 1),
    (8, 5), (13, 10), (1, 1), (4, 5), (3, 5), (1, 2), (2, 5), (3, 10), (1, 4), (1, 5), (1, 6), (1, 8), (1, 10), (1, 13), (1, 15), (1, 20),
    (1, 25), (1, 30), (1, 40), (1, 50), (1, 60), (1, 80), (1, 100), (1, 125), (1, 160), (1, 200), (1, 250), (1, 320), (1, 400), (1, 500), (1, 640), (1, 800),
    (1, 1000), (1, 1250), (1, 1600), (1, 2000), (1, 2500), (1, 3200), (1, 4000), (1, 5000), (1, 6400), (1, 8000), (1, 10000), (1, 13000), (1, 16000), (1, 20000), (1, 25000), (1, 32000),
];
/// The place of 1 s there.
const SECOND: i32 = 18;

/// The camera's microseconds as [`Dial::Shutter`] has them; none: bulb, and the minutes.
fn time(micros: u32) -> Option<u32> {
    // Those over a minute are codes from there on, not microseconds.
    if micros > 60 << 20 && micros != 64_000_000 {
        return None;
    }
    let thirds = (f64::from(micros.max(1)) / 1e6).log2() * 3.0;
    let at = usize::try_from(SECOND - thirds.round() as i32).ok()?;
    TIMES.get(at).map(|&(n, d)| u32::from(n) << 16 | u32::from(d))
}

const BULB: u32 = 0xFFFF_0000;

pub struct Fuji<B: Bus> {
    ptp: Ptp<B>,
    info: DeviceInfo,
    /// The settings changed and what they were, put back at the end.
    before: Before,
    /// The transaction that started the live view.
    live: Option<u32>,
    /// It is to start again once the picture just taken is no longer there.
    resume: bool,
    /// The picture of the live view waiting there is from before a change.
    stale: bool,
    magnified: u8,
    /// The apertures the lens has, once asked; none: it does not say.
    apertures: Option<Vec<u32>>,
    /// The lens' travel and where it was put.
    travel: Option<(i32, i32)>,
    place: i32,
    /// The pictures told, and those of them released from here.
    told: Vec<u32>,
    ours: Vec<u32>,
    open: bool,
}

impl<B: Bus> Fuji<B> {
    /// Open a session; no setting is changed.
    pub fn open(bus: B) -> Result<Fuji<B>> {
        let (ptp, info) = present(bus)?;
        Fuji::start(ptp, info)
    }

    /// [`Fuji::open`], once the camera has said what it is.
    pub(super) fn start(mut ptp: Ptp<B>, info: DeviceInfo) -> Result<Fuji<B>> {
        ptp.start()?;
        Ok(Fuji { ptp, info, before: Before::default(), live: None, resume: false, stale: false, magnified: 1, apertures: None, travel: None, place: 0, told: Vec::new(), ours: Vec::new(), open: true })
    }

    fn write(&mut self, what: &'static str, property: u16, to: &[u8]) -> Result<()> {
        /// Enough for what the live view does not stop.
        const SHORT: Duration = Duration::from_millis(300);
        self.stale = true;
        let live = self.live.is_some();
        match self.ptp.patiently(what, SET_VALUE, &[property.into()], Some(to), if live { SHORT } else { SOON }) {
            // Refused as long as the live view is on (its magnifier, the focus' mode).
            Err(Error::Refused { code: BUSY, .. }) if live => {
                self.live_view(false)?;
                let written = self.ptp.patiently(what, SET_VALUE, &[property.into()], Some(to), SOON).map(drop);
                written.and(self.live_view(true))
            }
            other => other.map(drop),
        }
    }

    /// Write a setting, and keep what it was to put it back at the end.
    fn change(&mut self, what: &'static str, property: u16, to: &[u8]) -> Result<()> {
        let Some(was) = self.ptp.other_than(what, property, to)? else { return Ok(()) };
        let written = self.write(what, property, to);
        self.ptp.keep(&mut self.before, property, was, &written);
        written
    }

    /// The settings obey the computer from now on: nothing else is accepted without it.
    fn priority(&mut self) -> Result<()> {
        self.change("giving its settings to the computer", PRIORITY, &[2, 0])
    }

    /// The focus from here: its magnifier and the lens' place need it.
    fn by_hand(&mut self) -> Result<()> {
        self.priority()?;
        self.change("focusing by hand", FOCUS_MODE, &MANUAL)
    }

    /// What it writes for `dial`, beside what it stands for.
    fn values(&mut self, dial: Dial) -> Result<(Choices, Vec<(u32, u32)>)> {
        let mut c = self.ptp.describe(property(dial))?;
        if dial == Dial::Aperture {
            // The camera's own list is the same with any lens.
            let lens = self.lens_apertures()?;
            if !lens.is_empty() {
                c.all = lens;
            }
        }
        let known = |v: u32| match dial {
            Dial::Shutter => time(v),
            // Beyond: automatic, or the extended ones.
            Dial::Iso => (1..1 << 24).contains(&v).then_some(v),
            Dial::Aperture => (1..0xFFFF).contains(&v).then_some(v),
        };
        let mut all: Vec<(u32, u32)> = Vec::new();
        for &v in &c.all {
            if let Some(k) = known(v).filter(|k| all.iter().all(|a| a.1 != *k)) {
                all.push((v, k));
            }
        }
        let now = known(c.now).unwrap_or(if dial == Dial::Shutter { BULB } else { 0 });
        Ok((Choices { now, free: c.free, all: all.iter().map(|a| a.1).collect() }, all))
    }

    /// The apertures of the lens; none if it does not tell them, as one without contacts.
    fn lens_apertures(&mut self) -> Result<Vec<u32>> {
        if let Some(a) = &self.apertures {
            return Ok(a.clone());
        }
        let a = match self.ptp.run(GET_VALUE, &[LENS_APERTURES.into()], None)? {
            (OK, data) => Reader(&data).text().ok().and_then(|t| t.split(',').map(|v| v.trim().parse::<u16>().ok().filter(|v| *v > 0).map(u32::from)).collect::<Option<Vec<u32>>>()).unwrap_or_default(),
            // Asked again later.
            (BUSY, _) => return Ok(Vec::new()),
            _ => Vec::new(),
        };
        self.apertures = Some(a.clone());
        Ok(a)
    }

    /// The pictures it holds; the live view's is not one.
    fn held(&mut self) -> Result<Vec<u32>> {
        let data = self.ptp.patiently("asking what is new", LIST_OBJECTS, &[0xFFFF_FFFF, 0, 0], None, SOON)?;
        let mut r = Reader(&data);
        let all = (0..r.u32()?).map(|_| r.u32()).collect::<Result<Vec<u32>>>()?;
        Ok(all.into_iter().filter(|&n| n != LIVE).collect())
    }

    /// The lens' travel, told only some time after the focus is manual.
    fn travel(&mut self) -> Result<(i32, i32)> {
        const WHAT: &str = "moving the focus";
        if let Some(t) = self.travel {
            return Ok(t);
        }
        self.by_hand()?;
        for _ in 0..100 {
            let c = self.ptp.describe(FOCUS_PLACE)?;
            if let [near, far, ..] = c.all[..] {
                let (from, to) = (near as i32, far as i32);
                if from < to {
                    self.place = (c.now as i32).clamp(from, to);
                    self.travel = Some((from, to));
                    return Ok((from, to));
                }
            }
            self.ptp.bus.sleep(PAUSE);
        }
        Err(Error::Refused { what: WHAT, code: 0xA004 })
    }

    fn act(&mut self, what: &'static str, action: u16) -> Result<()> {
        self.write(what, ACTION, &action.to_le_bytes())?;
        self.ptp.patiently(what, CAPTURE, &[0, 0], None, SOON).map(drop)
    }

    fn release(&mut self) -> Result<()> {
        const WHAT: &str = "releasing the shutter";
        const HALF: u16 = 0x0200;
        const LET_GO: u16 = 0x0004;
        const RELEASE: u16 = 0x0304;
        /// [`FOCUSED`]: at work, in focus, focused by hand.
        const BUSY_WITH_IT: u16 = 1;
        const WELL: [u16; 2] = [2, 4];
        let held = self.held()?;
        let micros = Reader(&self.ptp.value(property(Dial::Shutter))?).u32()?;
        // Refused without it, by hand too.
        self.act(WHAT, HALF)?;
        let mut waited = Duration::ZERO;
        let focused = loop {
            match Reader(&self.ptp.value(FOCUSED)?).u16()? {
                BUSY_WITH_IT if waited < SOON => {
                    self.ptp.bus.sleep(PAUSE);
                    waited += PAUSE;
                }
                v => break v,
            }
        };
        if !WELL.contains(&focused) {
            self.act(WHAT, LET_GO)?;
            return Err(Error::Refused { what: WHAT, code: 0xA002 });
        }
        self.act(WHAT, RELEASE)?;
        // A long exposure may be followed by a dark one as long.
        let limit = COMES + 2 * Duration::from_micros(micros.min(3_600_000_000).into());
        let mut waited = Duration::ZERO;
        while waited < limit {
            let new: Vec<u32> = self.held()?.into_iter().filter(|n| !held.contains(n)).collect();
            if !new.is_empty() {
                self.ours.extend(new);
                break;
            }
            self.ptp.bus.sleep(5 * PAUSE);
            waited += 5 * PAUSE;
        }
        Ok(())
    }

    fn end(&mut self) -> Result<()> {
        if !std::mem::take(&mut self.open) {
            return Ok(());
        }
        let mut back = self.live_view(false);
        if self.magnified != 1 {
            back = back.and(self.magnify(None));
        }
        for (property, was) in self.before.take() {
            back = back.and(self.write("putting its settings back", property, &was));
        }
        self.ptp.ask("ending the session", CLOSE_SESSION, &[], None)?;
        back
    }
}

fn property(dial: Dial) -> u16 {
    match dial {
        Dial::Aperture => 0x5007,
        Dial::Shutter => 0x500D,
        Dial::Iso => 0x500F,
    }
}

impl<B: Bus> Tethered for Fuji<B> {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn can_shoot(&self) -> bool {
        self.info.operations.contains(&CAPTURE) && [PRIORITY, ACTION].iter().all(|p| self.info.properties.contains(p))
    }

    fn abilities(&self) -> Abilities {
        // Not all it has is in its list of settings.
        let live_view = self.info.operations.contains(&START_LIVE_VIEW);
        Abilities { live_view, magnifier: live_view, focus: live_view.then_some(Steps::SMALL) }
    }

    fn settings(&mut self) -> Result<Vec<Setting>> {
        let mut all = Vec::new();
        let has = |c: &Self, p: u16| c.info.properties.contains(&p);
        if has(self, EXPOSURE_MODE) {
            let v = Reader(&self.ptp.value(EXPOSURE_MODE)?).u16()?;
            // Its own number for P.
            all.push(Setting { name: "mode", value: mode(if v == 6 { 2 } else { v }) });
        }
        for (dial, name) in [(Dial::Shutter, "shutter"), (Dial::Aperture, "aperture"), (Dial::Iso, "ISO")] {
            // Not all are in its list, though it has them.
            match self.values(dial) {
                Ok((c, _)) => all.push(Setting { name, value: if c.now == 0 { "automatic".into() } else { dial.told(c.now) } }),
                Err(Error::Refused { .. }) => {}
                Err(e) => return Err(e),
            }
        }
        if has(self, FOCUS_MODE) {
            let v = Reader(&self.ptp.value(FOCUS_MODE)?).u16()?;
            let value = match v {
                1 => "manual".into(),
                0x8001 => "AF-S".into(),
                0x8002 => "AF-C".into(),
                v => format!("{v:#06x}"),
            };
            all.push(Setting { name: "focus", value });
        }
        Ok(all)
    }

    fn to_memory(&mut self) -> Result<()> {
        self.priority()?;
        if self.info.properties.contains(&ON_CARD) {
            self.change("sending the pictures to its memory", ON_CARD, &[4, 0])?;
        }
        Ok(())
    }

    fn raw_only(&mut self) -> Result<()> {
        const RAW: u8 = 1;
        if !self.info.properties.contains(&QUALITY) || !self.ptp.describe(QUALITY)?.all.contains(&RAW.into()) {
            return Ok(());
        }
        self.priority()?;
        self.change("asking for raw files", QUALITY, &[RAW, 0])
    }

    fn take_control(&mut self) -> Result<()> {
        const WHAT: &str = "giving its settings to the computer";
        self.priority()?;
        self.change(WHAT, EXPOSURE_MODE, &MANUAL)?;
        self.by_hand()?;
        // An automatic ISO would undo the exposure.
        let iso = self.values(Dial::Iso)?.0;
        if iso.now == 0
            && let Some(&v) = iso.all.iter().min_by_key(|v| v.abs_diff(160))
        {
            self.set(Dial::Iso, v)?;
        }
        Ok(())
    }

    fn unsure(&self) -> &'static [(u16, &'static str)] {
        &[(EXPOSURE_PREVIEW, "exposure preview"), (LENS_APERTURES, "the lens' apertures"), (0x5007, "aperture"), (0x500D, "time"), (0x500B, "metering"), (0xD177, "live view's exposure"), (0xD01A, "live view's brightness"), (0xD212, "state")]
    }

    fn raw(&mut self, property: u16) -> Result<String> {
        self.ptp.raw(property)
    }

    fn preview_exposure(&mut self) -> Result<bool> {
        match self.change("the live view as the picture", EXPOSURE_PREVIEW, &[1, 0]) {
            Ok(()) => Ok(true),
            Err(Error::Refused { .. }) => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn choices(&mut self, dial: Dial) -> Result<Choices> {
        Ok(self.values(dial)?.0)
    }

    fn set(&mut self, dial: Dial, to: u32) -> Result<()> {
        let all = self.values(dial)?.1;
        let Some(&(v, _)) = all.iter().find(|a| a.1 == to) else {
            return Err(Error::Refused { what: dial.what(), code: 0xA005 });
        };
        self.change(dial.what(), property(dial), &v.to_le_bytes()[..if dial == Dial::Aperture { 2 } else { 4 }])?;
        // Told some time after it is written.
        let mut now = to;
        for _ in 0..25 {
            now = self.values(dial)?.0.now;
            if now == to {
                return Ok(());
            }
            self.ptp.bus.sleep(PAUSE);
        }
        Err(Error::Protocol(format!("{}: on {} still", dial.what(), dial.told(now))))
    }

    fn live_view(&mut self, on: bool) -> Result<()> {
        const WHAT: &str = "live view";
        self.resume = false;
        match (on, self.live) {
            (true, None) => {
                // Refused once it is on.
                self.by_hand()?;
                // The number of the last try, not of the first.
                let mut waited = Duration::ZERO;
                loop {
                    let id = self.ptp.transaction;
                    match self.ptp.run(START_LIVE_VIEW, &[0, 0], None)?.0 {
                        OK => {
                            self.live = Some(id);
                            break;
                        }
                        BUSY if waited < SOON => {
                            self.ptp.bus.sleep(PAUSE);
                            waited += PAUSE;
                        }
                        code => return Err(Error::Refused { what: WHAT, code }),
                    }
                }
                // Asked at once for its first picture, the camera stops answering.
                self.ptp.bus.sleep(Duration::from_millis(300));
            }
            (false, Some(id)) => {
                self.live = None;
                self.ptp.patiently(WHAT, END_LIVE_VIEW, &[id], None, SOON)?;
                self.ptp.bus.sleep(Duration::from_millis(100));
            }
            _ => {}
        }
        Ok(())
    }

    fn seen(&mut self) -> Result<Option<View>> {
        const WHAT: &str = "live view";
        if self.resume {
            if !self.ours.is_empty() {
                return Ok(None);
            }
            self.live_view(true)?;
        }
        if self.live.is_none() {
            return Err(Error::Refused { what: WHAT, code: 0xA00B });
        }
        loop {
            match self.ptp.run(GET_OBJECT_INFO, &[LIVE], None)?.0 {
                OK => {}
                BUSY | NO_OBJECT => return Ok(None),
                code => return Err(Error::Refused { what: WHAT, code }),
            }
            let (code, jpeg) = self.ptp.run(GET_OBJECT, &[LIVE], None)?;
            if code != OK {
                return Ok(None);
            }
            // The next one comes only once this one is gone: the live view's, never another.
            self.ptp.patiently(WHAT, DELETE_OBJECT, &[LIVE, 0], None, SOON)?;
            if std::mem::take(&mut self.stale) {
                continue;
            }
            if !jpeg.starts_with(&[0xFF, 0xD8, 0xFF]) {
                return Ok(None);
            }
            let part = WIDTHS[usize::from(self.magnified.clamp(1, 3)) - 1];
            let shown = (part, part * 2 / 3);
            return Ok(Some(View { jpeg, whole: WHOLE, shown, center: (WHOLE.0 / 2, WHOLE.1 / 2) }));
        }
    }

    fn magnify(&mut self, wide: Option<u32>) -> Result<()> {
        let level = wide.map_or(1, |w| (2..=3u8).min_by_key(|&l| WIDTHS[usize::from(l) - 1].abs_diff(w)).unwrap());
        if level != self.magnified {
            self.by_hand()?;
            self.write("magnifying the live view", MAGNIFIER, &[level, 0])?;
            self.magnified = level;
        }
        Ok(())
    }

    fn move_focus(&mut self, steps: i32) -> Result<bool> {
        if steps == 0 {
            return Ok(true);
        }
        let (from, to) = self.travel()?;
        let asked = self.place.saturating_add(steps);
        let place = asked.clamp(from, to);
        self.write("moving the focus", FOCUS_PLACE, &(place as i16).to_le_bytes())?;
        self.place = place;
        Ok(place == asked)
    }

    /// Its own fails in the live view, then leaves it silent: never asked.
    fn autofocus(&mut self) -> Result<()> {
        Err(Error::Refused { what: "focusing", code: 0x2005 })
    }

    fn shoot(&mut self) -> Result<()> {
        self.to_memory()?;
        // Taken as it was focused, whatever the camera's switch says.
        self.by_hand()?;
        let live = self.live.is_some() || self.resume;
        self.live_view(false)?;
        let released = self.release();
        if released.is_err() {
            return released.and(self.live_view(live));
        }
        // Refused while the picture is in its memory: `seen` starts it again.
        self.resume = live;
        Ok(())
    }

    fn arrived(&mut self) -> Result<Vec<u32>> {
        let mut new = self.held()?;
        new.retain(|n| !self.told.contains(n));
        self.told.extend(&new);
        Ok(new)
    }

    fn fetch(&mut self, number: u32) -> Result<Picture> {
        let info = ObjectInfo::parse(&self.ptp.patiently("describing the picture", GET_OBJECT_INFO, &[number], None, SOON)?)?;
        let data = self.ptp.patiently("sending the picture", GET_OBJECT, &[number], None, SOON)?;
        Picture::whole(info, data)
    }

    fn saved(&mut self, number: u32) -> Result<bool> {
        const WHAT: &str = "freeing its memory";
        if !self.ours.contains(&number) {
            return Ok(false);
        }
        let info = self.ptp.patiently(WHAT, GET_OBJECT_INFO, &[number], None, SOON)?;
        let store = Reader(&info).u32()?;
        let of = self.ptp.patiently(WHAT, GET_STORE_INFO, &[store], None, SOON)?;
        if Reader(&of).u16()? != FIXED_RAM {
            return Ok(false);
        }
        self.ptp.patiently(WHAT, DELETE_OBJECT, &[number, 0], None, SOON)?;
        // Its number may serve again.
        self.ours.retain(|&n| n != number);
        self.told.retain(|&n| n != number);
        Ok(true)
    }

    fn close(&mut self) -> Result<()> {
        self.end()
    }
}

/// How much of the picture's width the live view shows, by its magnifier.
const WIDTHS: [u32; 3] = [WHOLE.0, 2496, 1024];

impl<B: Bus> Drop for Fuji<B> {
    fn drop(&mut self) {
        let _ = self.end();
    }
}

#[cfg(test)]
mod tests {
    use super::super::simulator::{FujiCamera, RAF};
    use super::*;

    #[test]
    fn times_are_those_of_cameras() {
        let told = |v| time(v).map(|t| Dial::Shutter.told(t));
        for (micros, as_written) in [(9843, "1/100 s"), (12401, "1/80 s"), (15625, "1/60 s"), (1_000_000, "1 s"), (500_000, "1/2 s"), (2_519_842, "2.5 s"), (30, "1/32000 s"), (32_000_000, "30 s"), (64_000_000, "60 s")] {
            assert_eq!(told(micros).as_deref(), Some(as_written), "{micros}");
        }
        assert_eq!([told(64_000_030), told(64_000_120), told(u32::MAX), told(0)], [const { None }; 4]);
    }

    #[test]
    fn what_it_says_changes_nothing() {
        let mut c = Fuji::open(FujiCamera::default()).unwrap();
        assert!(c.can_shoot());
        let all: Vec<String> = c.settings().unwrap().iter().map(|s| format!("{} {}", s.name, s.value)).collect();
        assert_eq!(all, ["mode P", "shutter 1/100 s", "aperture f/2.2", "ISO automatic", "focus AF-C"]);
        c.close().unwrap();
        assert!(c.ptp.bus.written.is_empty());
    }

    #[test]
    fn its_settings_are_set_then_put_back() {
        let mut c = Fuji::open(FujiCamera::default()).unwrap();
        let start = c.ptp.bus.settings.clone();
        c.take_control().unwrap();
        c.live_view(true).unwrap();
        c.set(Dial::Shutter, 1 << 16 | 60).unwrap();
        c.set(Dial::Aperture, 800).unwrap();
        let iso = c.choices(Dial::Iso).unwrap();
        assert_eq!((iso.now, iso.all), (160, vec![160, 200, 1600]));
        assert_eq!(c.choices(Dial::Shutter).unwrap().now, 1 << 16 | 60);
        assert!(matches!(c.set(Dial::Shutter, 7 << 16 | 9), Err(Error::Refused { code: 0xA005, .. })));
        c.magnify(Some(640)).unwrap();
        c.close().unwrap();
        assert_eq!((&c.ptp.bus.settings, c.ptp.bus.session, c.ptp.bus.live), (&start, false, false));
        // The priority after all the others.
        assert_eq!(c.ptp.bus.written.last(), Some(&u32::from(PRIORITY)));
    }

    /// The camera proposes the same apertures whatever the lens; one that says nothing has them.
    #[test]
    fn the_apertures_are_the_lens_s() {
        let of = |lens: Option<&str>| {
            let mut c = Fuji::open(FujiCamera::with(|c| c.lens = lens.map(String::from))).unwrap();
            c.take_control().unwrap();
            c.choices(Dial::Aperture).unwrap().all
        };
        assert_eq!(of(Some("280,800,2600")), [280, 800, 2600]);
        for silent in [None, Some(""), Some("f/2,f/8"), Some("0")] {
            assert_eq!(of(silent), [200, 220, 560, 800], "{silent:?}");
        }
        let mut c = Fuji::open(FujiCamera::with(|c| c.lens = Some("200,800,3200".into()))).unwrap();
        c.take_control().unwrap();
        c.set(Dial::Aperture, 3200).unwrap();
        assert!(c.set(Dial::Aperture, 560).is_err());
        assert_eq!(c.raw(LENS_APERTURES).unwrap(), "\"200,800,3200\"");
        assert_eq!(c.raw(0x500B).unwrap(), "code 0x200a");
        assert!(c.preview_exposure().unwrap());
    }

    #[test]
    fn its_live_view_and_its_focus() {
        let mut c = Fuji::open(FujiCamera::default()).unwrap();
        assert!(matches!(c.seen(), Err(Error::Refused { code: 0xA00B, .. })));
        c.take_control().unwrap();
        c.live_view(true).unwrap();
        let place = |c: &mut Fuji<FujiCamera>| c.seen().unwrap().unwrap().jpeg[4..6].to_vec();
        assert_eq!(place(&mut c), 480i16.to_le_bytes());
        assert!(c.move_focus(100).unwrap());
        // Not the one waiting there from before.
        assert_eq!(place(&mut c), 580i16.to_le_bytes());
        assert!(!c.move_focus(5000).unwrap(), "the end of its travel");
        assert_eq!(place(&mut c), 1364i16.to_le_bytes());
        assert!(c.move_focus(-1000).unwrap());
        c.ptp.bus.none = true;
        assert_eq!(c.seen().unwrap(), None);
        assert!(c.autofocus().is_err());
    }

    #[test]
    fn only_a_picture_of_ours_once_safe_is_deleted() {
        let mut c = Fuji::open(FujiCamera::default()).unwrap();
        // One left there, one of its button.
        c.ptp.bus.press();
        c.live_view(true).unwrap();
        assert_eq!(c.arrived().unwrap(), [1]);
        c.take_control().unwrap();
        c.shoot().unwrap();
        assert_eq!((c.seen().unwrap(), c.ptp.bus.live), (None, false), "its picture is still there");
        c.ptp.bus.press();
        assert_eq!(c.arrived().unwrap(), [2, 3]);
        assert!(c.arrived().unwrap().is_empty());
        assert_eq!(c.fetch(2).unwrap().data.len(), RAF);
        assert_eq!([c.saved(1).unwrap(), c.saved(2).unwrap(), c.saved(3).unwrap(), c.saved(LIVE).unwrap()], [false, true, false, false]);
        c.ptp.bus.pictures.retain(|&n, _| n != 3);
        assert!(c.seen().unwrap().is_some(), "shown again");
        c.ptp.bus.press();
        assert_eq!(c.ptp.bus.pictures.keys().copied().collect::<Vec<_>>(), [1, 4]);
        // Its priority is refused with pictures left: told, and the session ended all the same.
        assert!(matches!(c.close(), Err(Error::Refused { code: BUSY, .. })));
        assert!(!c.ptp.bus.session);
    }

    #[test]
    fn nothing_is_deleted_on_a_card() {
        let mut c = Fuji::open(FujiCamera::with(|c| c.store = 4)).unwrap();
        c.shoot().unwrap();
        assert_eq!(c.arrived().unwrap(), [1]);
        assert!(!c.saved(1).unwrap());
        assert_eq!(c.ptp.bus.pictures.len(), 1);
    }

    /// Busy a moment, it is asked again; busy for good, the picture stays where it is.
    #[test]
    fn a_busy_camera_is_waited_for() {
        let mut c = Fuji::open(FujiCamera::default()).unwrap();
        c.shoot().unwrap();
        c.ptp.bus.busy = 3;
        assert_eq!(c.arrived().unwrap(), [1]);
        c.ptp.bus.busy = 3;
        assert_eq!(c.fetch(1).unwrap().data.len(), RAF);
        c.ptp.bus.busy = u32::MAX;
        assert!(c.saved(1).unwrap_err().is_busy());
        assert_eq!(c.ptp.bus.pictures.len(), 1);
        c.ptp.bus.busy = 2;
        assert!(c.saved(1).unwrap() && c.ptp.bus.pictures.is_empty());
        c.live_view(true).unwrap();
        c.ptp.bus.busy = 1;
        assert!(c.seen().unwrap().is_none(), "no picture yet, no error");
        assert!(c.seen().unwrap().is_some());
    }

    #[test]
    fn not_focused_it_lets_go() {
        let mut c = Fuji::open(FujiCamera::with(|c| c.blurred = true)).unwrap();
        assert!(matches!(c.shoot(), Err(Error::Refused { code: 0xA002, .. })));
        assert_eq!(c.ptp.bus.settings[&u32::from(ACTION)], [4, 0]);
        assert!(c.arrived().unwrap().is_empty());
    }

    #[test]
    fn modes_in_words() {
        let of = |property: u32, v: u16, name: &str| {
            let mut c = Fuji::open(FujiCamera::with(|c| drop(c.settings.insert(property, v.to_le_bytes().to_vec())))).unwrap();
            c.settings().unwrap().into_iter().find(|s| s.name == name).unwrap().value
        };
        assert_eq!([1, 0x8001, 0x8002, 0x8005].map(|v| of(FOCUS_MODE.into(), v, "focus")), ["manual", "AF-S", "AF-C", "0x8005"]);
        assert_eq!([6, 4].map(|v| of(EXPOSURE_MODE.into(), v, "mode")), ["P", "S"]);
    }

    /// Settings it does not have are left out, and nothing is asked of them.
    #[test]
    fn a_camera_with_fewer_settings() {
        let without = [0x500F, u32::from(QUALITY), u32::from(EXPOSURE_PREVIEW)];
        let mut c = Fuji::open(FujiCamera::with(|c| c.settings.retain(|p, _| !without.contains(p)))).unwrap();
        let names: Vec<&str> = c.settings().unwrap().iter().map(|s| s.name).collect();
        assert_eq!(names, ["mode", "shutter", "aperture", "focus"]);
        c.raw_only().unwrap();
        assert!(!c.preview_exposure().unwrap());
        assert!(c.ptp.bus.written.is_empty());
    }

    #[test]
    fn the_focus_is_waited_for() {
        let mut c = Fuji::open(FujiCamera::with(|c| c.focusing = 3)).unwrap();
        c.shoot().unwrap();
        assert_eq!((c.ptp.bus.focusing, c.arrived().unwrap().len()), (0, 1));
        // The lens never tells its travel.
        let mut c = Fuji::open(FujiCamera::with(|c| c.lost = true)).unwrap();
        c.live_view(true).unwrap();
        assert!(c.move_focus(0).unwrap(), "no move, nothing asked");
        assert!(matches!(c.move_focus(10), Err(Error::Refused { code: 0xA004, .. })));
    }

    #[test]
    fn damaged_answers_are_errors() {
        for cut in 0..600 {
            let _ = Fuji::open(FujiCamera::with(|c| c.wire.cut = Some(cut))).and_then(|mut c| {
                c.take_control()?;
                c.shoot()?;
                c.arrived()?.into_iter().try_for_each(|n| c.fetch(n).and_then(|_| c.saved(n)).map(drop))
            });
        }
    }

    #[test]
    fn a_setting_that_does_not_take_is_told() {
        let mut c = Fuji::open(FujiCamera::with(|c| c.deaf = vec![property(Dial::Aperture).into()])).unwrap();
        c.take_control().unwrap();
        let e = c.set(Dial::Aperture, 560).unwrap_err().to_string();
        assert!(e.contains("on f/2.2 still"), "{e}");
    }

    #[test]
    fn a_live_view_refused_or_without_a_picture() {
        let mut c = Fuji::open(FujiCamera::with(|c| c.refuse = Some((START_LIVE_VIEW, 0xA00B, 1)))).unwrap();
        assert!(matches!(c.live_view(true), Err(Error::Refused { code: 0xA00B, .. })));
        assert!(c.live.is_none());
        // Busy a moment, it starts.
        let mut c = Fuji::open(FujiCamera::with(|c| c.refuse = Some((START_LIVE_VIEW, BUSY, 3)))).unwrap();
        c.live_view(true).unwrap();
        assert!(c.seen().unwrap().is_some());
        // Its answers: a failure is told, what is not there yet or not a picture waited for.
        for (operation, code, wrong) in [(GET_OBJECT_INFO, 0x2002, true), (GET_OBJECT_INFO, NO_OBJECT, false), (GET_OBJECT, 0x2002, false)] {
            c.ptp.bus.refuse = Some((operation, code, 1));
            assert_eq!(c.seen().map(|v| v.is_some()).map_err(drop), if wrong { Err(()) } else { Ok(false) }, "{operation:#x} {code:#x}");
        }
        c.ptp.bus.refuse = None;
        let mut c = Fuji::open(FujiCamera::with(|c| c.view = Some(|_| vec![0; 64]))).unwrap();
        c.live_view(true).unwrap();
        assert!(c.seen().unwrap().is_none());
    }
}
