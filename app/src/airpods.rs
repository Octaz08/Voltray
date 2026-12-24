//! AirPods and Beats: a level for the left one, the right one and the case.
//!
//! They broadcast these over Bluetooth Low Energy, in steps of 10%, to whoever
//! is around (Apple's "proximity pairing" message). Voltray only listens: it
//! never connects to them, asks them anything or answers. The layout comes
//! from AirPodsDesktop (GPL-3.0, github.com/SpriteOvO/AirPodsDesktop,
//! Source/Core/AppleCP.h).
//!
//! The broadcast doesn't say whose they are, and its address is random and
//! changes. So Voltray listens only while a pair of the user's is connected to
//! this PC, keeps only the same model, and takes the nearest one (`pick`).

use crate::model::{Buds, Side, Status};

/// Apple's Bluetooth company id.
pub const APPLE: u16 = 0x004c;

/// Weaker than this is too far away to be the user's (dBm).
const FAR: i16 = -80;
/// How much weaker the one already followed may get before another takes its place.
const SAME: i16 = 15;
/// Around as near as the nearest one.
const NEAR: i16 = 10;

/// The models with a single battery: over the head, or both sides on a cable.
const ONE_BATTERY: [u16; 13] = [
    0x200a, 0x201f, 0x202d, // AirPods Max
    0x2003, 0x200d, // Powerbeats 3, Powerbeats
    0x2005, 0x2010, // BeatsX, Beats Flex
    0x2006, 0x2009, 0x200c, 0x2017, 0x2025, // Solo3, Studio3, Solo Pro, Studio Pro, Solo 4
    0x2026, // Beats Solo Buds: no battery in the case
];

/// The model of a paired Apple headset or pair of earbuds, from the instance id
/// of one of its sound services: `BTHENUM\{0000110b-...}_VID&0001004C_PID&2014\...`.
pub fn paired_model(id: &str) -> Option<u16> {
    let id = id.to_ascii_uppercase();
    // Hands-free or stereo sound (an iPhone, a keyboard or a mouse has neither of these).
    if !id.starts_with("BTHENUM\\") || !(id.contains("{0000111E-") || id.contains("{0000110B-")) {
        return None;
    }
    // 0001: the number after it is a Bluetooth company id.
    let pid = id.split_once("_VID&0001004C_PID&")?.1;
    u16::from_str_radix(pid.get(..4)?, 16).ok()
}

/// The same from the ids Windows keeps for the paired device itself. Its sound
/// services aren't always listed under it. Apple's headsets and earbuds are
/// 20xx; its phones, keyboards and mice aren't.
pub fn sound_model(vid: u16, pid: u16) -> Option<u16> {
    (vid == APPLE && (0x2000..0x2100).contains(&pid)).then_some(pid)
}

/// What one broadcast says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Message {
    pub model: u16,
    /// Sent by the left one (each has its own radio).
    pub from_left: bool,
    pub buds: Buds,
    /// Where they are, the levels and the lid, as sent: for the report. Nothing
    /// in it says whose they are.
    pub raw: [u8; 4],
}

/// Read Apple's part of a broadcast (what follows the company id).
pub fn parse(d: &[u8]) -> Option<Message> {
    // 07: proximity pairing, then the length of the rest.
    if d.len() != 27 || d[0] != 0x07 || d[1] != 25 {
        return None;
    }
    let from_left = d[5] & 0x20 != 0;
    // Tenths; anything over 10 is "not known".
    let side = |tenths: u8, charging: u8| (tenths <= 10).then_some(Side { level: tenths * 10, charging: d[7] & charging != 0 });
    // The one that speaks comes first, then the other.
    let own = side(d[6] & 0x0f, 0x10);
    let other = side(d[6] >> 4, 0x20);
    let (left, right) = if from_left { (own, other) } else { (other, own) };
    let case = side(d[7] & 0x0f, 0x40);
    Some(Message { model: u16::from_le_bytes([d[3], d[4]]), from_left, buds: Buds { left, right, case }, raw: [d[5], d[6], d[7], d[8]] })
}

/// The last broadcast heard from one address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heard {
    pub from: u64,
    /// The strongest signal it had, in dBm (-127: not measured).
    pub rssi: i16,
    pub message: Message,
}

/// Nothing in one says the other is another pair.
fn agree(a: &Buds, b: &Buds) -> bool {
    let near = |a: Option<Side>, b: Option<Side>| a.zip(b).is_none_or(|(a, b)| a.level.abs_diff(b.level) <= 10);
    near(a.left, b.left) && near(a.right, b.right)
}

/// Both known on some side, and at most one step apart everywhere.
fn close(a: &Buds, b: &Buds) -> bool {
    let gaps: Vec<u8> = [(a.left, b.left), (a.right, b.right)]
        .into_iter()
        .filter_map(|(a, b)| Some(a?.level.abs_diff(b?.level)))
        .collect();
    !gaps.is_empty() && gaps.iter().all(|g| *g <= 10)
}

/// The user's pair among everything heard: the address to follow and its
/// levels. `last` is what this gave the time before.
pub fn pick(heard: &[Heard], model: u16, last: Option<(u64, Buds)>) -> Option<(u64, Buds)> {
    let followed = |h: &Heard| last.is_some_and(|(from, _)| from == h.from);
    let around: Vec<&Heard> = heard
        .iter()
        .filter(|h| h.message.model == model && h.message.buds.known().is_some())
        .filter(|h| h.rssi >= FAR || followed(h))
        .collect();
    let nearest = *around.iter().max_by_key(|h| h.rssi)?;
    let chosen = around
        .iter()
        .find(|h| followed(h) && h.rssi >= nearest.rssi - SAME)
        // Its address changed: the one with nearly the same levels, among the nearest.
        .or_else(|| around.iter().filter(|h| h.rssi >= nearest.rssi - NEAR).find(|h| last.is_some_and(|(_, b)| close(&b, &h.message.buds))))
        .copied()
        .unwrap_or(nearest);

    // Each side speaks for itself: when the other one has its radio on too
    // (one in the ear, one in the case), as near and with levels that agree,
    // its own level and charging come from there.
    let mut buds = chosen.message.buds;
    let other = around
        .iter()
        .filter(|h| h.message.from_left != chosen.message.from_left && (h.rssi - chosen.rssi).abs() <= SAME)
        .filter(|h| agree(&h.message.buds, &chosen.message.buds))
        .max_by_key(|h| h.rssi);
    if let Some(o) = other {
        let theirs = o.message.buds;
        if o.message.from_left {
            buds.left = theirs.left.or(buds.left);
        } else {
            buds.right = theirs.right.or(buds.right);
        }
        // The one that charges is in the case.
        let own = if o.message.from_left { theirs.left } else { theirs.right };
        buds.case = if own.is_some_and(|s| s.charging) { theirs.case.or(buds.case) } else { buds.case.or(theirs.case) };
    }
    Some((chosen.from, buds))
}

/// The last level of each side and of the case, and when it was heard (in
/// seconds): one that says nothing for a moment, or in its closed case, keeps it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Kept([Option<(Side, u64)>; 3]);

impl Kept {
    /// Connected, but not heard: a level stays this long.
    const HOLD: u64 = 10 * 60;

    pub fn hear(&mut self, b: Buds, now: u64) {
        for (kept, heard) in self.0.iter_mut().zip([b.left, b.right, b.case]) {
            if let Some(s) = heard {
                *kept = Some((s, now));
            }
        }
    }

    pub fn buds(&self, now: u64) -> Option<Buds> {
        let [left, right, case] = self.0.map(|k| k.filter(|(_, at)| now.saturating_sub(*at) < Self::HOLD).map(|(s, _)| s));
        Buds { left, right, case }.known()
    }
}

/// How a pair is shown: its lower level, and each side's unless the model has a
/// single battery.
pub fn shown(model: u16, buds: Buds) -> (Status, Option<Buds>) {
    (buds.status(), (!ONE_BATTERY.contains(&model)).then_some(buds))
}

#[cfg(windows)]
pub use io::Ears;

#[cfg(windows)]
mod io {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::{Duration, Instant};
    use windows::Devices::Bluetooth::Advertisement::*;
    use windows::Foundation::TypedEventHandler;
    use windows::Storage::Streams::DataReader;

    /// The first time, wait this long for a level instead of showing it at the
    /// next check. A pair in use speaks several times a second.
    const FIRST_WAIT: Duration = Duration::from_secs(3);
    /// Older broadcasts don't count: an AirPod that went into its case, or one
    /// whose address changed, is silent under the old one.
    const FRESH: Duration = Duration::from_secs(15);
    /// Nothing heard for this long: start again, in case Bluetooth was turned
    /// off and on.
    const AGAIN: Duration = Duration::from_secs(60);
    /// More pairs than there are in a crowded train.
    const HEARD_MAX: usize = 64;

    type Shared = Arc<Mutex<Vec<(Heard, Instant)>>>;

    struct Turn {
        watcher: BluetoothLEAdvertisementWatcher,
        since: Instant,
    }

    impl Drop for Turn {
        fn drop(&mut self) {
            let _ = self.watcher.Stop();
        }
    }

    struct Held {
        from: u64,
        kept: Kept,
    }

    /// Listens only while there is a pair to listen for.
    #[derive(Default)]
    pub struct Ears {
        turn: Option<Turn>,
        heard: Shared,
        /// By the pair's own Bluetooth address.
        held: HashMap<String, Held>,
        since: Option<Instant>,
    }

    fn message(args: &BluetoothLEAdvertisementReceivedEventArgs) -> windows::core::Result<Option<Heard>> {
        let list = args.Advertisement()?.ManufacturerData()?;
        // By place, never with an iterator (see `xbox::by_place`).
        for i in 0..list.Size()?.min(8) {
            let part = list.GetAt(i)?;
            if part.CompanyId()? != APPLE {
                continue;
            }
            let data = part.Data()?;
            let mut bytes = vec![0u8; data.Length()? as usize];
            DataReader::FromBuffer(&data)?.ReadBytes(&mut bytes)?;
            if let Some(message) = parse(&bytes) {
                return Ok(Some(Heard { from: args.BluetoothAddress()?, rssi: args.RawSignalStrengthInDBm()?, message }));
            }
        }
        Ok(None)
    }

    fn note(heard: &Shared, h: Heard) {
        let now = Instant::now();
        let mut list = heard.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((old, at)) = list.iter_mut().find(|(o, _)| o.from == h.from) {
            let rssi = if at.elapsed() < FRESH { old.rssi.max(h.rssi) } else { h.rssi };
            *old = Heard { rssi, ..h };
            *at = now;
            return;
        }
        list.retain(|(_, at)| at.elapsed() < FRESH);
        if list.len() >= HEARD_MAX {
            // A nearer one takes the place of the farthest.
            let Some(i) = (0..list.len()).min_by_key(|i| list[*i].0.rssi).filter(|i| list[*i].0.rssi < h.rssi) else { return };
            list.swap_remove(i);
        }
        list.push((h, now));
    }

    fn listen(heard: &Shared) -> windows::core::Result<Turn> {
        let watcher = BluetoothLEAdvertisementWatcher::new()?;
        // Passive: the PC's radio sends nothing.
        watcher.SetScanningMode(BluetoothLEScanningMode::Passive)?;
        let apple = BluetoothLEManufacturerData::new()?;
        apple.SetCompanyId(APPLE)?;
        watcher.AdvertisementFilter()?.Advertisement()?.ManufacturerData()?.Append(&apple)?;
        let heard = heard.clone();
        watcher.Received(&TypedEventHandler::new(
            move |_, args: windows::core::Ref<'_, BluetoothLEAdvertisementReceivedEventArgs>| {
                if let Some(Ok(Some(h))) = args.as_ref().map(message) {
                    note(&heard, h);
                }
                Ok(())
            },
        ))?;
        watcher.Start()?;
        Ok(Turn { watcher, since: Instant::now() })
    }

    impl Ears {
        fn fresh(&self) -> Vec<Heard> {
            let list = self.heard.lock().unwrap_or_else(PoisonError::into_inner);
            list.iter().filter(|(_, at)| at.elapsed() < FRESH).map(|(h, _)| *h).collect()
        }

        fn start(&mut self, log: &mut Vec<String>) {
            self.heard.lock().unwrap_or_else(PoisonError::into_inner).clear();
            match listen(&self.heard) {
                Ok(t) => self.turn = Some(t),
                Err(e) => log.push(format!("AirPods: this PC can't listen to Bluetooth ({:08x})", e.code().0)),
            }
        }

        /// The levels of the pairs connected to this PC, by their address.
        /// `pairs`: (address, model).
        pub fn poll(&mut self, pairs: &[(String, u16)], log: &mut Vec<String>) -> HashMap<String, (Status, Option<Buds>)> {
            self.held.retain(|addr, _| pairs.iter().any(|(a, _)| a == addr));
            if pairs.is_empty() {
                self.turn = None;
                return HashMap::new();
            }
            if self.turn.as_ref().is_some_and(|t| t.since.elapsed() >= AGAIN) && self.fresh().is_empty() {
                self.turn = None;
            }
            let started = self.turn.is_none();
            if started {
                self.start(log);
            }
            let missing = |heard: &[Heard], held: &HashMap<String, Held>| {
                pairs.iter().any(|(a, m)| !held.contains_key(a) && pick(heard, *m, None).is_none())
            };
            while started && self.turn.as_ref().is_some_and(|t| t.since.elapsed() < FIRST_WAIT) && missing(&self.fresh(), &self.held) {
                std::thread::sleep(Duration::from_millis(100));
            }

            let now = self.since.get_or_insert_with(Instant::now).elapsed().as_secs();
            let heard = self.fresh();
            for (addr, model) in pairs {
                let last = self.held.get(addr).and_then(|h| Some((h.from, h.kept.buds(now)?)));
                if let Some((from, buds)) = pick(&heard, *model, last) {
                    let held = self.held.entry(addr.clone()).or_insert(Held { from, kept: Kept::default() });
                    held.from = from;
                    held.kept.hear(buds, now);
                }
                // No address: the log goes in the report people share.
                let same = heard.iter().filter(|h| h.message.model == *model);
                let (count, best) = (same.clone().count(), same.map(|h| h.rssi).max());
                let best = best.map_or_else(String::new, |r| format!(", nearest at {r} dBm"));
                log.push(format!("AirPods {model:04x}: {count} heard{best}"));
                for h in heard.iter().filter(|h| h.message.model == *model).take(6) {
                    let [place, own, case, lid] = h.message.raw;
                    log.push(format!("  {} dBm: {place:02x} {own:02x} {case:02x} {lid:02x}", h.rssi));
                }
            }
            pairs.iter().filter_map(|(a, m)| Some((a.clone(), shown(*m, self.held.get(a)?.kept.buds(now)?)))).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AirPods Pro 2: the levels in tenths as they are sent, own one first.
    fn sent(from_left: bool, own: u8, other: u8, case: u8, charging: u8) -> Vec<u8> {
        let mut d = vec![0x07, 25, 0x01, 0x14, 0x20, if from_left { 0x2b } else { 0x0b }, other << 4 | own, charging << 4 | case, 0x01, 0x00, 0x05];
        d.resize(27, 0xee);
        d
    }

    fn side(level: u8, charging: bool) -> Option<Side> {
        Some(Side { level, charging })
    }

    fn heard(from: u64, rssi: i16, from_left: bool, own: u8, other: u8) -> Heard {
        Heard { from, rssi, message: parse(&sent(from_left, own, other, 15, 0)).unwrap() }
    }

    fn levels(b: Buds) -> (Option<u8>, Option<u8>) {
        (b.left.map(|s| s.level), b.right.map(|s| s.level))
    }

    #[test]
    fn a_broadcast() {
        // In use: the left one speaks, the case is out of reach.
        let m = parse(&sent(true, 7, 5, 15, 0)).unwrap();
        assert_eq!((m.model, m.from_left), (0x2014, true));
        assert_eq!(m.buds, Buds { left: side(70, false), right: side(50, false), case: None });
        // The right one speaks: its own level comes first.
        let m = parse(&sent(false, 7, 5, 15, 0)).unwrap();
        assert_eq!(levels(m.buds), (Some(50), Some(70)));
        // The right one speaks from the case, where it charges.
        let m = parse(&sent(false, 10, 5, 4, 0b001)).unwrap();
        assert_eq!(m.buds, Buds { left: side(50, false), right: side(100, true), case: side(40, false) });
        // The case is charging too, the other one isn't there.
        let m = parse(&sent(true, 0, 15, 9, 0b101)).unwrap();
        assert_eq!(m.buds, Buds { left: side(0, true), right: None, case: side(90, true) });
    }

    #[test]
    fn other_broadcasts_are_ignored() {
        let good = sent(true, 7, 5, 15, 0);
        assert!(parse(&[]).is_none());
        assert!(parse(&good[..26]).is_none());
        // An iPhone's "nearby" message.
        assert!(parse(&[0x10, 0x05, 0x01, 0x98, 0x12, 0x34, 0x56]).is_none());
        let mut other = good;
        other[0] = 0x10;
        assert!(parse(&other).is_none());
    }

    #[test]
    fn paired_with_this_pc() {
        let id = |uuid: &str, tail: &str| format!(r"BTHENUM\{{{uuid}-0000-1000-8000-00805f9b34fb}}_{tail}\7&2a2b3c&0&A1B2C3D4E5F6_C00000000");
        assert_eq!(paired_model(&id("0000110b", "VID&0001004c_PID&2014")), Some(0x2014));
        assert_eq!(paired_model(&id("0000111e", "VID&0001004C_PID&200E")), Some(0x200e));
        // An iPhone's sound source, a Sony headset, another numbering, nothing to go by.
        assert_eq!(paired_model(&id("0000110a", "VID&0001004c_PID&7805")), None);
        assert_eq!(paired_model(&id("0000110b", "VID&0001054c_PID&0d58")), None);
        assert_eq!(paired_model(&id("0000110b", "VID&0002004c_PID&2014")), None);
        assert_eq!(paired_model(&id("0000110b", "LOCALMFG&0002")), None);
        // The device itself: AirPods Pro, an iPhone, a keyboard, another brand.
        assert_eq!(sound_model(APPLE, 0x200e), Some(0x200e));
        assert_eq!(sound_model(APPLE, 0x7805), None);
        assert_eq!(sound_model(APPLE, 0x0267), None);
        assert_eq!(sound_model(0x054c, 0x200e), None);
        assert_eq!(paired_model(r"BTHENUM\DEV_A1B2C3D4E5F6\7&2a2b3c&0&BLUETOOTHDEVICE_A1B2C3D4E5F6"), None);
    }

    #[test]
    fn the_nearest_pair_of_the_same_model() {
        let mine = heard(1, -50, true, 7, 6);
        let next_desk = heard(2, -68, true, 3, 3);
        assert_eq!(pick(&[next_desk, mine], 0x2014, None), Some((1, mine.message.buds)));
        // Another model, however near; one that's too far away; a signal not measured.
        assert_eq!(pick(&[mine], 0x200e, None), None);
        assert_eq!(pick(&[heard(1, -85, true, 7, 6)], 0x2014, None), None);
        assert_eq!(pick(&[heard(1, -127, true, 7, 6)], 0x2014, None), None);
        assert_eq!(pick(&[], 0x2014, None), None);
    }

    #[test]
    fn a_neighbour_does_not_take_over() {
        let last = Some((1, heard(1, -50, true, 7, 6).message.buds));
        // Followed by its address, even when the other is a bit nearer, or when it's far.
        assert_eq!(pick(&[heard(2, -55, true, 3, 3), heard(1, -65, true, 7, 6)], 0x2014, last).unwrap().0, 1);
        assert_eq!(pick(&[heard(1, -88, true, 7, 6)], 0x2014, last).unwrap().0, 1);
        // Its address changed: the levels tell it from the other.
        assert_eq!(pick(&[heard(2, -55, true, 3, 3), heard(9, -60, true, 6, 6)], 0x2014, last).unwrap().0, 9);
        // Much nearer than the one followed: that was the wrong one.
        assert_eq!(pick(&[heard(1, -78, true, 7, 6), heard(3, -45, true, 2, 9)], 0x2014, last).unwrap().0, 3);
    }

    #[test]
    fn each_side_from_its_own_radio() {
        let left = heard(1, -50, true, 7, 15);
        let right = heard(2, -58, false, 4, 15);
        assert_eq!(levels(pick(&[left, right], 0x2014, None).unwrap().1), (Some(70), Some(40)));
        // Not from someone's whole pair, nor from far behind.
        assert_eq!(levels(pick(&[left, heard(2, -58, false, 4, 4)], 0x2014, None).unwrap().1), (Some(70), None));
        // The right one went into the case and says so itself; the left one hasn't noticed.
        let in_ear = heard(1, -50, true, 10, 10);
        let in_case = Heard { from: 2, rssi: -60, message: parse(&sent(false, 10, 10, 8, 0b001)).unwrap() };
        let both = Buds { left: side(100, false), right: side(100, true), case: side(80, false) };
        assert_eq!(pick(&[in_ear, in_case], 0x2014, None).unwrap().1, both);
        assert_eq!(pick(&[in_ear, in_case], 0x2014, Some((2, both))).unwrap().1, both);
        assert_eq!(levels(pick(&[left, heard(2, -75, false, 4, 15)], 0x2014, None).unwrap().1), (Some(70), None));
    }

    #[test]
    fn real_airpods_pro_2() {
        // Sent by a real pair: the right one in the ear, the left one in its case.
        let real = |from, rssi, raw: [u8; 4]| {
            let mut d = sent(true, 0, 0, 0, 0);
            d[5..9].copy_from_slice(&raw);
            Heard { from, rssi, message: parse(&d).unwrap() }
        };
        let right = real(1, -48, [0x13, 0x9a, 0xa3, 0x11]);
        let left = real(2, -50, [0x73, 0xa9, 0x93, 0x31]);
        let both = Buds { left: side(90, true), right: side(100, false), case: side(30, false) };
        for h in [right, left] {
            assert_eq!(h.message.buds, both);
        }
        assert_eq!((right.message.from_left, left.message.from_left), (false, true));
        // Once, the left one didn't know about the right one: that one says it itself.
        let alone = real(2, -56, [0x24, 0xf9, 0x93, 0x31]);
        assert_eq!(alone.message.buds, Buds { right: None, ..both });
        assert_eq!(pick(&[alone, right], 0x2014, Some((2, both))).unwrap().1, both);
        // Or it was heard a moment ago.
        let mut kept = Kept::default();
        assert_eq!(kept.buds(0), None);
        kept.hear(both, 0);
        kept.hear(alone.message.buds, 300);
        assert_eq!(kept.buds(300), Some(both));
        assert_eq!(kept.buds(700), Some(Buds { right: None, ..both }));
        assert_eq!(kept.buds(2000), None);
    }

    #[test]
    fn one_battery_or_two() {
        let both = Buds { left: side(70, false), right: side(20, false), case: None };
        assert_eq!(shown(0x2014, both), (Status::Online { level: 20, charging: false }, Some(both)));
        let max = Buds { left: side(60, true), right: None, case: None };
        assert_eq!(shown(0x200a, max), (Status::Online { level: 60, charging: true }, None));
    }
}
