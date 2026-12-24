//! Runs every device provider and collects their readings.

use crate::model::{Kind, Reading};
use crate::{bluetooth, catalog, curve, gg, ghub, logitech, playstation, razer, scan, steelseries, winutil, xbox};
use hidapi::HidApi;
use std::panic::{catch_unwind, AssertUnwindSafe};

#[derive(Default)]
pub struct State {
    pub logitech: logitech::Cache,
    pub bluetooth: bluetooth::BtState,
    pub razer: razer::Cache,
    pub playstation: playstation::Cache,
    /// Every brand in `catalog.rs` and `models.rs`.
    pub catalog: catalog::Cache,
    /// Devices learned in "Add a device", each read by its own listener.
    pub learned: scan::Learned,
    /// G HUB's curve for mice that only report a voltage, learned while G HUB
    /// runs (loaded from the registry on the first poll).
    curves: Option<curve::Store>,
    /// Readings learned since the curves were last saved.
    unsaved: u32,
}

impl State {
    /// Wireless devices seen lately (keys of the history) are listed as off
    /// from the start, until they connect again.
    pub fn remember(&mut self, keys: &[String]) {
        self.bluetooth.remember(keys);
        self.playstation.remember(keys);
    }
}

/// Where the learned curves are kept, under HKCU\Software\Voltray.
const CURVES: &str = "LogitechCurves";

/// Run one provider; a bug in it must not take the others (or the app) down.
fn guarded<T: Default>(name: &str, log: &mut Vec<String>, f: impl FnOnce(&mut Vec<String>) -> T) -> T {
    let mut local = Vec::new();
    let result = catch_unwind(AssertUnwindSafe(|| f(&mut local)));
    log.extend(local);
    result.unwrap_or_else(|_| {
        log.push(format!("{name}: provider crashed"));
        T::default()
    })
}

/// Note G HUB's percentage next to each voltage; saved when a new voltage
/// step shows up, or every 15 readings (about 5 minutes).
fn learn(state: &mut State, pairs: Vec<(String, u16, u8)>) {
    let Some(curves) = state.curves.as_mut() else { return };
    let mut new_step = false;
    for (name, mv, pct) in pairs {
        new_step |= curves.entry(name).or_default().add(mv, pct);
        state.unsaved += 1;
    }
    if state.unsaved > 0 && (new_step || state.unsaved >= 15) {
        winutil::set_text(CURVES, &curve::encode_store(curves));
        state.unsaved = 0;
    }
}

pub fn poll_all(api: &HidApi, state: &mut State) -> (Vec<Reading>, Vec<String>) {
    let mut log = Vec::new();
    let mut out = Vec::new();
    // SteelSeries: GG's own numbers when GG is open, checked against the dongle.
    let dongle = guarded("SteelSeries", &mut log, |l| steelseries::poll(api, l));
    let pids: Vec<u16> =
        dongle.iter().filter_map(|r| r.key.strip_prefix("ss:").and_then(|p| u16::from_str_radix(p, 16).ok())).collect();
    let from_gg = if pids.is_empty() { None } else { guarded("SteelSeries GG", &mut log, |l| gg::poll(&pids, l)) };
    out.extend(gg::follow(dongle, from_gg.as_deref(), &mut log));
    // Logitech: G HUB's own numbers when it's running, HID++ otherwise.
    let curves = state.curves.get_or_insert_with(|| {
        winutil::get_text(CURVES).map(|t| curve::decode_store(&t)).unwrap_or_default()
    });
    let from_ghub = catch_unwind(AssertUnwindSafe(|| ghub::poll(&mut log))).unwrap_or(None);
    match from_ghub {
        Some(r) if !r.is_empty() => {
            // Meanwhile, learn G HUB's curve for mice that only report a voltage.
            let (receiver, samples, missing) =
                guarded("Logitech", &mut log, |l| logitech::poll(api, &mut state.logitech, curves, Some(&r), l));
            let pairs = curve::pair(&r, &samples);
            learn(state, pairs);
            // And double-check G HUB against the receiver's own estimate.
            out.extend(ghub::check(r, &receiver, &mut log));
            // The ones G HUB doesn't have (an MX keyboard) come from their receiver.
            out.extend(missing);
        }
        _ => out.extend(guarded("Logitech", &mut log, |l| logitech::poll(api, &mut state.logitech, curves, None, l).0)),
    }
    out.extend(guarded("Razer", &mut log, |l| razer::poll(api, &mut state.razer, l)));
    // A headset G HUB already gives isn't asked a second time.
    let ghub_headset = out.iter().any(|r| r.source == "Logitech G HUB" && r.kind == Kind::Headset);
    let skip = ghub_headset.then_some(logitech::VID);
    out.extend(guarded("Other brands", &mut log, |l| catalog::poll(api, &mut state.catalog, skip, l)));
    out.extend(guarded("PlayStation", &mut log, |l| playstation::poll(api, &mut state.playstation, l)));
    let learned = guarded("Learned", &mut log, |l| scan::poll(api, &mut state.learned, l));
    let learned: Vec<Reading> = learned.into_iter().filter(|r| scan::still_needed(r, &out)).collect();
    out.extend(learned);
    out.extend(guarded("Bluetooth", &mut log, |l| bluetooth::poll(&mut state.bluetooth, l)));
    // Xbox controllers last: one on Bluetooth keeps the icon it already has.
    let pads = guarded("Xbox", &mut log, xbox::poll);
    xbox::merge(&mut out, pads);
    (out, log)
}
