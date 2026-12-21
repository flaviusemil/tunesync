//! A fake MixerCoreSG.dll: the seven `*Wrapper` callbacks LV1 hands a surface driver,
//! over three Tune RT instances held in memory, so TuneSync_Control.dll runs (under Wine)
//! without LV1.
//!
//! Like LV1 (rig, 2026-10-20), SetMixerControl is asynchronous: a Control lands ~1 ms
//! later on another thread, so the driver's wait-for-the-value path is exercised.
//!
//! The Tunes (LV1's 0-based track index):
//! - Ch 43 (0, 42) slot 1: A Natural Minor, Rcv, named "Vox 1"
//! - Ch 44 (0, 43) slot 3: Eb Major, Rcv (a flat speller)
//! - Ch 45 (0, 44) slot 1: F# Major, Lock
//!
//! Each slot's bypass is its control 3 at channel -1, as in LV1; all three start "in".
//!
//! `fakecore_*` exports let lv1sim inspect and count.
#![allow(clippy::missing_safety_doc)]
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use lv1_surface::abi::{ctl, param, section, MixerCommand, MixerControl, MixerParamSurfaceStatus, MixerParamSurfacesData, ParamHeader, SurfaceData};

const KEYS: [&str; 17] = ["C", "C#", "Db", "D", "D#", "Eb", "E", "F", "F#", "Gb", "G", "G#", "Ab", "A", "A#", "Bb", "B"];
const SCALES: [&str; 11] = [
    "User Scale",
    "Chromatic",
    "Major",
    "Natural Minor",
    "Harmonic Minor",
    "Melodic Minor (Asc)",
    "Melodic Minor (Asc+Dec)",
    "Major Justonic",
    "Minor Justonic",
    "Dorian",
    "Mixolydian",
];

type Key = (u32, u32, u32); // track type, track index, slot

/// Where a slot's bypass (channel -1, control 3) is kept among its parameters.
const BYPASS: u32 = 1003;

static MODEL: Mutex<BTreeMap<Key, BTreeMap<u32, f64>>> = Mutex::new(BTreeMap::new());
static GETS: AtomicU64 = AtomicU64::new(0);
static SETS: AtomicU64 = AtomicU64::new(0);
static TOUCHES: AtomicU64 = AtomicU64::new(0);
static RELEASES: AtomicU64 = AtomicU64::new(0);
/// The show's surface data rows, as LV1 keeps them: (driver id, mapper id) -> data.
static ROWS: Mutex<BTreeMap<(String, String), Vec<u8>>> = Mutex::new(BTreeMap::new());
/// All host parameter calls, including any not recognized by the fixture.
static PARAM_CALLS: AtomicU64 = AtomicU64::new(0);
#[no_mangle]
pub extern "C" fn fakecore_param_calls() -> u64 {
    PARAM_CALLS.load(Ordering::SeqCst)
}

static TEMPO_BITS: AtomicU64 = AtomicU64::new(120.0f64.to_bits());
static SYNC: AtomicU64 = AtomicU64::new(0);
static SYNC_READS: AtomicU64 = AtomicU64::new(0);

#[no_mangle]
pub extern "C" fn fakecore_sync(mode: u64) -> u64 {
    SYNC.store(mode, Ordering::SeqCst);
    SYNC_READS.load(Ordering::SeqCst)
}

#[no_mangle]
pub extern "C" fn fakecore_bpm() -> f64 {
    f64::from_bits(TEMPO_BITS.load(Ordering::SeqCst))
}

static TEMPO_READS: AtomicU64 = AtomicU64::new(0);
static TEMPO_WRITES: AtomicU64 = AtomicU64::new(0);

#[no_mangle]
pub extern "C" fn fakecore_tempo_calls(writes: u32) -> u64 {
    if writes != 0 { TEMPO_WRITES.load(Ordering::SeqCst) } else { TEMPO_READS.load(Ordering::SeqCst) }
}

static ROW_SETS: AtomicU64 = AtomicU64::new(0);
/// The commands drivers sent: (command, controller).
static COMMANDS: Mutex<Vec<(u32, u64)>> = Mutex::new(Vec::new());
/// The last SurfaceStatus a driver sent: (surface type, status, colour, picture).
static STATUS: Mutex<(String, String, u32, String)> = Mutex::new((String::new(), String::new(), 0, String::new()));

fn model() -> std::sync::MutexGuard<'static, BTreeMap<Key, BTreeMap<u32, f64>>> {
    MODEL.lock().unwrap_or_else(|e| e.into_inner())
}

#[no_mangle]
pub extern "C" fn fakecore_reset() {
    COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    ROWS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    PARAM_CALLS.store(0, Ordering::SeqCst);
    TEMPO_BITS.store(120.0f64.to_bits(), Ordering::SeqCst);
    SYNC.store(0, Ordering::SeqCst);
    SYNC_READS.store(0, Ordering::SeqCst);
    TEMPO_READS.store(0, Ordering::SeqCst);
    TEMPO_WRITES.store(0, Ordering::SeqCst);
    ROW_SETS.store(0, Ordering::SeqCst);
    let mut m = model();
    m.clear();
    for (k, key, scale, rcv) in [((0, 42, 0), 13.0, 3.0, 1.0), ((0, 43, 2), 5.0, 2.0, 1.0), ((0, 44, 0), 8.0, 2.0, 0.0)] {
        m.insert(k, BTreeMap::from([(40, key), (39, scale), (42, rcv), (41, 1.0), (BYPASS, 0.0)]));
    }
}

#[no_mangle]
pub extern "C" fn fakecore_param(tt: u32, ti: u32, slot: u32, param: u32) -> f64 {
    model().get(&(tt, ti, slot)).and_then(|p| p.get(&param)).copied().unwrap_or(-1.0)
}

/// The slot's bypass: 1 = bypassed, 0 = in, -1 = no such slot.
#[no_mangle]
pub extern "C" fn fakecore_bypass(tt: u32, ti: u32, slot: u32) -> f64 {
    fakecore_param(tt, ti, slot, BYPASS)
}

/// gets, sets (Controls), touches, releases
#[no_mangle]
pub unsafe extern "C" fn fakecore_counts(out: *mut u64) {
    for (i, c) in [&GETS, &SETS, &TOUCHES, &RELEASES].iter().enumerate() {
        *out.add(i) = c.load(Ordering::SeqCst);
    }
}

fn text_of(param: u32, v: f64) -> String {
    let i = v as usize;
    match param {
        40 => KEYS.get(i).copied().unwrap_or("?").into(),
        39 => SCALES.get(i).copied().unwrap_or("?").into(),
        42 => (if i == 1 { "Rcv" } else { "Lock" }).into(),
        41 => "Snd".into(),
        _ => format!("{v}"),
    }
}

// Read Studio's wire offsets independently of the driver's conversion. Do
// not infer the host from the incoming size: wrong layouts must fail tests.
fn studio_host() -> bool {
    static STUDIO: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *STUDIO.get_or_init(|| std::env::args().any(|a| a == "--studio"))
}

fn studio_request(b: &[u8]) -> Option<MixerControl> {
    let u = |n: usize| u32::from_le_bytes(b[n..n+4].try_into().unwrap());
    if u(0) != 460 || u(4) != 0 || u(0x18) != 32 || u(0x38) != 0 || u(0x1c4) != u32::MAX || u(0x1c8) != u32::MAX {
        return None;
    }
    let mut c = MixerControl::new(u(0x14), u(0x20), u(0x24), u(0x28), u(0x34));
    c.id.section_index = u(0x2c);
    c.id.channel = u(0x30);
    c.value = f64::from_le_bytes(b[0x3c..0x44].try_into().unwrap());
    c.text.copy_from_slice(&b[0x44..0x1c4]);
    Some(c)
}

#[no_mangle]
pub unsafe extern "C" fn GetMixerControlWrapper(_core: *mut c_void, arg: *mut c_void) -> i32 {
    GETS.fetch_add(1, Ordering::SeqCst);
    if studio_host() {
        let wire = std::slice::from_raw_parts_mut(arg.cast::<u8>(), 460);
        let Some(mut c) = studio_request(wire) else { return 0 }; // real Studio's silent empty read
        let rc = get_reply(&mut c);
        wire[0x3c..0x44].copy_from_slice(&c.value.to_le_bytes());
        wire[0x44..0x1c4].copy_from_slice(&c.text);
        return rc;
    }
    if arg.cast::<u32>().read_unaligned() != 472 { return -1; }
    get_reply(&mut *(arg as *mut MixerControl))
}

fn get_reply(c: &mut MixerControl) -> i32 {
    let id = c.id;
    c.value = 0.0;
    c.set_text("");
    if id.section == section::NAME {
        if (id.track_type, id.track_index) == (0, 42) {
            c.set_text("Vox 1");
        } else {
            c.set_text(&format!("Channel {}", id.track_index + 1)); // LV1's default name
        }
        return 0;
    }
    if id.section != section::PLUGINS {
        return 0;
    }
    let m = model();
    let Some(p) = m.get(&(id.track_type, id.track_index, id.section_index)) else { return 0 }; // empty slot: empty text
    if id.channel == u32::MAX {
        c.set_text(match id.control_id {
            0 => "Tune RT",
            1 => "LVLM",
            _ => "",
        });
        if id.control_id == 3 {
            c.value = p.get(&BYPASS).copied().unwrap_or(0.0);
        }
        return 0;
    }
    if id.control_id == 11 {
        if let Some(v) = p.get(&{ id.channel }) {
            c.value = *v;
            c.set_text(&text_of(id.channel, *v));
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn SetMixerControlWrapper(_core: *mut c_void, arg: *mut c_void) -> i32 {
    let c = if studio_host() {
        let Some(c) = studio_request(std::slice::from_raw_parts(arg.cast::<u8>(), 460)) else { return -1 };
        c
    } else {
        if arg.cast::<u32>().read_unaligned() != 472 { return -1; }
        *(arg as *const MixerControl)
    };
    if { c.struct_type } != 0 {
        return -1;
    }
    let id = c.id;
    match c.ctl_type {
        ctl::TOUCH => {
            TOUCHES.fetch_add(1, Ordering::SeqCst);
        }
        ctl::RELEASE => {
            RELEASES.fetch_add(1, Ordering::SeqCst);
        }
        ctl::CONTROL if id.section == section::PLUGINS && (id.control_id == 11 || (id.channel == u32::MAX && id.control_id == 3)) => {
            SETS.fetch_add(1, Ordering::SeqCst);
            let param = if id.control_id == 3 { BYPASS } else { id.channel };
            let (k, v) = ((id.track_type, id.track_index, id.section_index), c.value);
            // Asynchronous, as LV1 is: the value shows ~1 ms later.
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(1));
                if let Some(p) = model().get_mut(&k) {
                    p.insert(param, v);
                }
            });
        }
        _ => {}
    }
    0
}

#[no_mangle]
pub extern "C" fn SetMixerAssignmentsWrapper(_: *mut c_void, _: *mut c_void) -> i32 {
    0
}
#[no_mangle]
pub extern "C" fn GetMixerAssignmentsWrapper(_: *mut c_void, _: *mut c_void) -> i32 {
    0
}
// Independently parse Studio 14.9 offsets, including the addresses of
// the three self-referential strings. Never treat a legacy frame as LV1.
unsafe fn field<T: Copy>(p: *const c_void, offset: usize) -> T {
    p.cast::<u8>().add(offset).cast::<T>().read_unaligned()
}

unsafe fn param_id(p: *const c_void) -> u32 {
    if p.is_null() || field::<u32>(p, 4) != 2 { return 0; }
    if studio_host() {
        if field::<u32>(p, 0x20) != u32::MAX || field::<u8>(p, 0x28) != 1 { return 0; }
        field(p, 0x1c)
    } else {
        (*(p as *const ParamHeader)).type_
    }
}

unsafe fn studio_string(p: *const c_void, off: usize, len: usize) -> Option<String> {
    let buf = p.cast::<u8>().add(off + 0x18);
    if field::<*const u8>(p, off) != buf || field::<usize>(p, off + 8) != len - 1 { return None; }
    let bytes = std::slice::from_raw_parts(buf, len);
    let n = bytes.iter().position(|&b| b == 0)?;
    if field::<*const u8>(p, off + 16) != buf.add(n) { return None; }
    Some(String::from_utf8_lossy(&bytes[..n]).into_owned())
}

/// Takes a SurfaceStatus the way LV1 does: the strings through their pointers, and -1
/// for an empty surface type. SurfacesData (7040) with merge 1: its rows are added or
/// replaced by (driver id, mapper id), as `WCMixerCore::SetParamSurfaceData` does. Every
/// other param is accepted and ignored.
#[no_mangle]
pub unsafe extern "C" fn SetMixerParamWrapper(_: *mut c_void, p: *mut c_void) -> i32 {
    PARAM_CALLS.fetch_add(1, Ordering::SeqCst);
    let id = param_id(p);
    if id == param::MIXER_SETTING_TEMPO {
        TEMPO_WRITES.fetch_add(1, Ordering::SeqCst);
        let bpm = field::<f64>(p, if studio_host() { 0x29 } else { 0x35 });
        if !bpm.is_finite() || !(1.0..=999.0).contains(&bpm) { return -1; }
        TEMPO_BITS.store(bpm.to_bits(), Ordering::SeqCst);
        return 0;
    }
    if id == param::SURFACES_DATA {
        let e = if studio_host() {
            if field::<u8>(p, 0x29) != 1 || field::<u32>(p, 0x2a) != 1 { return -1; }
            field::<lv1_surface::abi::MemObj>(p, 0x2e)
        } else {
            let d = &*(p as *const MixerParamSurfacesData);
            if { d.merge } != 1 { return -1; }
            d.entries
        };
        let row = std::mem::size_of::<SurfaceData>();
        if e.size != 0x1e0 || e.cap < e.size || e.ptr.is_null() { return -1; }
        let mut rows = ROWS.lock().unwrap_or_else(|e| e.into_inner());
        for i in 0..e.size as usize / row {
            let r = &*(e.ptr.add(i * row) as *const SurfaceData);
            let data = std::slice::from_raw_parts(r.data.ptr, r.data.size as usize).to_vec();
            rows.insert((r.driver_id.text(), r.mapper_id.text()), data);
        }
        ROW_SETS.fetch_add(1, Ordering::SeqCst);
        return 0;
    }
    if id != param::SURFACE_STATUS { return -1; }
    if studio_host() {
        let Some(name) = studio_string(p, 0x29, 0x400) else { return -1 };
        let Some(text) = studio_string(p, 0x449, 0x10) else { return -1 };
        let Some(pic) = studio_string(p, 0x471, 0x400) else { return -1 };
        if field::<u32>(p, 0x441) != u32::MAX { return -1; }
        *STATUS.lock().unwrap_or_else(|e| e.into_inner()) = (name, text, field(p, 0x445), pic);
        return 0;
    }
    let s = &*(p as *const MixerParamSurfaceStatus);
    let ty = s.surface_type.text();
    if ty.is_empty() {
        return -1;
    }
    let status: String = s.status.text().chars().take(12).collect(); // LV1 keeps 12
    *STATUS.lock().unwrap_or_else(|e| e.into_inner()) = (ty, status, s.color as u32, s.extra.text());
    0
}

/// The last SurfaceStatus: the surface type, status text and picture into the buffers
/// (`len` bytes each, NUL-terminated), the colour returned. 0 and "" before any.
#[no_mangle]
pub unsafe extern "C" fn fakecore_status(ty: *mut u8, status: *mut u8, picture: *mut u8, len: usize) -> u32 {
    let st = STATUS.lock().unwrap_or_else(|e| e.into_inner());
    for (dst, src) in [(ty, &st.0), (status, &st.1), (picture, &st.3)] {
        if !dst.is_null() && len > 0 {
            let n = src.len().min(len - 1);
            std::ptr::copy_nonoverlapping(src.as_ptr(), dst, n);
            *dst.add(n) = 0;
        }
    }
    st.2
}
#[no_mangle]
pub unsafe extern "C" fn GetMixerParamWrapper(_: *mut c_void, p: *mut c_void) -> i32 {
    PARAM_CALLS.fetch_add(1, Ordering::SeqCst);
    match param_id(p) {
        param::MIXER_SETTING_TEMPO => {
            TEMPO_READS.fetch_add(1, Ordering::SeqCst);
            let off = if studio_host() { 0x29 } else { 0x35 };
            p.cast::<u8>().add(off).cast::<f64>().write_unaligned(fakecore_bpm());
            0
        }
        4027 if studio_host() => {
            SYNC_READS.fetch_add(1, Ordering::SeqCst);
            let sync = SYNC.load(Ordering::SeqCst);
            if sync == 2 { return -1; } // host refused the query
            if sync < 2 { p.cast::<u8>().add(0x20).cast::<u32>().write_unaligned(sync as u32); }
            0 // 3 means no usable answer
        }
        _ => -1,
    }
}
/// Takes a command as MixerCoreSG 17.3 reads a surface's reply: the command at +0x20 and
/// the surface's controller at +0x449. Shorter than its 0x451 bytes: refused.
#[no_mangle]
pub unsafe extern "C" fn SendMixerCommandWrapper(_: *mut c_void, c: *mut c_void) -> i32 {
    if studio_host() {
        if c.is_null() || field::<u32>(c, 0) != 0x445 || field::<u64>(c, 4) != 3 ||
            field::<u32>(c, 0x14) != 4034 || field::<u32>(c, 0x28) != 1 ||
            field::<u16>(c, 0x2c) != 0x100 || field::<u32>(c, 0x2e) != u32::MAX ||
            field::<u16>(c, 0x32) != 0x100 || field::<u32>(c, 0x34) != u32::MAX { return -1; }
        COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).push((4034, field(c, 0x43d)));
        return 0;
    }
    let Some(cmd) = (c as *const MixerCommand).as_ref() else { return -1 };
    if { cmd.size } < 0x451 {
        return -1;
    }
    COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).push((cmd.command, cmd.controller));
    0
}

/// The row kept for (`driver`, `mapper`) into `out` (`cap` bytes); returns its length, or
/// -1 when there is none.
#[no_mangle]
pub unsafe extern "C" fn fakecore_show_row(driver: *const std::ffi::c_char, mapper: *const std::ffi::c_char, out: *mut u8, cap: usize) -> isize {
    let key = |p: *const std::ffi::c_char| std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned();
    let rows = ROWS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(d) = rows.get(&(key(driver), key(mapper))) else { return -1 };
    std::ptr::copy_nonoverlapping(d.as_ptr(), out, d.len().min(cap));
    d.len() as isize
}

/// How many SurfacesData params drivers sent.
#[no_mangle]
pub extern "C" fn fakecore_show_sets() -> u64 {
    ROW_SETS.load(Ordering::SeqCst)
}

/// The commands sent so far as (command, controller) pairs, up to `max` of them into `out`
/// (2 x u64 each); returns how many there are.
#[no_mangle]
pub unsafe extern "C" fn fakecore_commands(out: *mut u64, max: usize) -> usize {
    let c = COMMANDS.lock().unwrap_or_else(|e| e.into_inner());
    for (i, (cmd, ctrl)) in c.iter().take(max).enumerate() {
        *out.add(2 * i) = u64::from(*cmd);
        *out.add(2 * i + 1) = *ctrl;
    }
    c.len()
}
