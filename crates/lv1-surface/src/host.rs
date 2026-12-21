//! The way back into LV1: the `core` pointer and the callback table it handed the driver,
//! with every call behind the crash guard.
//!
//! Rules (each learned on the rig, see Headlink's LV1-SURFACE-DRIVER.md and
//! SPIKE-FADER-SURFACE.md):
//! - Call LV1 from the driver's OWN threads, never from inside a broadcast LV1 is making.
//! - SetMixerControl is asynchronous: it returns at once, and a read straight after still
//!   shows the old value. Wait for the value to show before judging.
//! - Trust no pointer LV1 hands over: [`safe_copy`] reads through ReadProcessMemory, which
//!   fails cleanly on an unmapped address (a `__try` around memcpy does not: clang-cl drops
//!   the SEH scope around it, which crashed LV1 in the fader spike).
//! - After the first fault, every later call is refused: the driver stays
//!   passive rather than poke a core that just faulted.
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::OnceLock;

use crate::abi::{param, ControlId, CoreCallbacks, HostFn, MixerCommand, MixerControl, MixerParamDouble, MixerParamSurfaceStatus, ShowData, CALLBACK_EXPORTS};
use crate::abi::Studio14Control;
use crate::driver::ShowDataKey;
use crate::{os, studio14};

/// A call into LV1 faulted (the exception code on Windows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault(pub u32);

// Keep only the operation and numeric identifiers. Never copy plug-in text,
// session data, pointers or audio into a fault report.
#[derive(Clone, Copy)]
enum Operation {
    Control(&'static str, u32, ControlId),
    Param(&'static str, u32),
    Command(u32),
}

impl std::fmt::Display for Operation {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Self::Control(name, kind, id) => {
                let ControlId { track_type, track_index, section, section_index, channel, control_id, .. } = id;
                write!(out, "{name} kind={kind} track_type={track_type} track_index={track_index} section={section} section_index={} channel={} control_id={}",
                    section_index as i32, channel as i32, control_id as i32)
            }
            Self::Param(name, id) => write!(out, "{name} param={id}"),
            Self::Command(id) => write!(out, "SendMixerCommand command={id}"),
        }
    }
}

struct CallFault {
    code: u32,
    number: u64,
    operation: Operation,
}

// Per controller. Messages are inspected passively, never by trying
// both formats on a live mixer. A conflict stays passive until restart.
const WAITING: u8 = 0;
const CONFIRMED: u8 = 1;
const MISMATCH: u8 = 2;

pub struct Lv1 {
    core: *mut c_void,
    cb: CoreCallbacks,
    studio14: bool,
    layout: AtomicU8,
    first_fault: OnceLock<CallFault>,
    shut: AtomicBool,
    calls: AtomicU64,
}

// The pointers belong to LV1 and stay valid while the surface exists; LV1's callbacks are
// made to be called from a driver's own threads (the probes and Mackie_Control do).
unsafe impl Send for Lv1 {}
unsafe impl Sync for Lv1 {}

impl Lv1 {
    /// # Safety
    /// `core` and `cb` must be what LV1 passed to `WMSD_CreateControllerForType`.
    pub unsafe fn new(core: *mut c_void, cb: CoreCallbacks) -> Lv1 {
        Lv1 { core, cb, studio14: false, layout: AtomicU8::new(CONFIRMED), first_fault: OnceLock::new(), shut: AtomicBool::new(false), calls: AtomicU64::new(0) }
    }

    pub(crate) fn with_studio14_controls(mut self, enabled: bool) -> Self {
        self.studio14 = enabled;
        if enabled || cfg!(windows) {
            self.layout = AtomicU8::new(WAITING);
        }
        self
    }

    pub fn controls_ready(&self) -> bool {
        self.layout.load(Ordering::Acquire) == CONFIRMED
    }

    pub(crate) fn waiting_for_layout(&self) -> bool {
        self.layout.load(Ordering::Acquire) == WAITING
    }

    // The parameter constructor writes zero in its size field. Infer the
    // family from the actual control size plus its nested address size.
    pub(crate) fn observe_display(&self, bytes: &[u8; 40]) {
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        if word(4) != 0 { return; }
        let short = match word(0) as usize {
            n if n == std::mem::size_of::<Studio14Control>() && word(0x18) == 32 => true,
            n if n == std::mem::size_of::<MixerControl>() && word(0x24) == 32 => false,
            _ => return,
        };
        let state = if short == self.studio14 { CONFIRMED } else { MISMATCH };
        let _ = self.layout.compare_exchange(WAITING, state, Ordering::AcqRel, Ordering::Acquire);
    }

    // Only the control API changes here. Never use this layout for a mixer
    // parameter or command. Keep the allocation at least as large as LV1's.
    fn studio14_call(&self, callback: Option<HostFn>, c: &mut MixerControl, op: Operation, reading: bool) -> Result<i32, Fault> {
        #[repr(C)]
        struct Buffer { control: Studio14Control, spare: [u8; 12] }
        let mut buffer = Buffer { control: Studio14Control::encode(c), spare: [0; 12] };
        let rc = self.call(callback, (&mut buffer as *mut Buffer).cast(), op)?;
        if reading && rc == 0 && !buffer.control.read_into(c) {
            return Ok(-1);
        }
        Ok(rc)
    }

    fn call(&self, f: Option<HostFn>, arg: *mut c_void, operation: Operation) -> Result<i32, Fault> {
        if let Some(first) = self.first_fault.get() {
            return Err(Fault(first.code));
        }
        let layout = self.layout.load(Ordering::Acquire);
        if layout == MISMATCH || (layout == WAITING && !matches!(operation, Operation::Command(_))) {
            return Ok(-1);
        }
        if self.shut.load(Ordering::SeqCst) || self.core.is_null() {
            return Err(Fault(0));
        }
        let Some(f) = f else { return Err(Fault(0)) };
        let number = self.calls.fetch_add(1, Ordering::Relaxed) + 1;
        match unsafe { os::guarded_call(f, self.core, arg) } {
            Ok(rc) => Ok(rc),
            Err(code) => {
                let first = self.first_fault.get_or_init(|| CallFault { code, number, operation });
                Err(Fault(first.code))
            }
        }
    }

    /// GetMixerControl: fills `c` in place. Ok(LV1's return code; 0 = answered).
    pub fn get_control(&self, c: &mut MixerControl) -> Result<i32, Fault> {
        let operation = Operation::Control("GetMixerControl", c.ctl_type, c.id);
        if !self.controls_ready() {
            return Ok(-1);
        }
        if self.studio14 {
            return self.studio14_call(self.cb.get_mixer_control, c, operation, true);
        }
        self.call(self.cb.get_mixer_control, c as *mut MixerControl as *mut c_void, operation)
    }

    /// SetMixerControl. Asynchronous on LV1's side: read back to see it land.
    pub fn set_control(&self, c: &MixerControl) -> Result<i32, Fault> {
        let mut copy = *c; // LV1 takes a const pointer; never hand it our caller's memory
        if !self.controls_ready() {
            return Ok(-1);
        }
        if self.studio14 {
            let operation = Operation::Control("SetMixerControl", c.ctl_type, c.id);
            return self.studio14_call(self.cb.set_mixer_control, &mut copy, operation, false);
        }
        self.call(self.cb.set_mixer_control, &mut copy as *mut MixerControl as *mut c_void, Operation::Control("SetMixerControl", c.ctl_type, c.id))
    }

    /// GetMixerParam of a double-valued param ([`crate::abi::param`]). LV1 writes the whole
    /// struct for the type with no size check, so it gets room to spare.
    pub fn get_param_double(&self, type_: u32) -> Result<Option<f64>, Fault> {
        if self.studio14 {
            if !self.controls_ready() || type_ != param::MIXER_SETTING_TEMPO {
                return Ok(None);
            }
            let mut p = studio14::Scalar::new(type_, f64::NAN);
            let rc = self.call(self.cb.get_mixer_param, studio14::ptr(&mut p), Operation::Param("GetMixerParam", type_))?;
            let bpm = p.bpm;
            return Ok((rc == 0 && p.head.id == type_ && bpm.is_finite() && bpm > 0.0).then_some(bpm));
        }
        #[repr(C, packed)]
        struct Roomy {
            p: MixerParamDouble,
            spare: [u8; 0xC3],
        }
        let mut b = Roomy { p: MixerParamDouble::new(type_, f64::NAN), spare: [0; 0xC3] };
        let rc = self.call(self.cb.get_mixer_param, &mut b as *mut Roomy as *mut c_void, Operation::Param("GetMixerParam", type_))?;
        let v = b.p.value;
        Ok((rc == 0 && v.is_finite()).then_some(v))
    }

    /// SetMixerParam of a double-valued param. Ok(LV1's return code; 0 = taken).
    pub fn set_param_double(&self, type_: u32, value: f64) -> Result<i32, Fault> {
        if self.studio14 {
            if !self.controls_ready() || type_ != param::MIXER_SETTING_TEMPO || !value.is_finite() || value <= 0.0 {
                return Ok(-1);
            }
            // Never disable Studio DAW sync. Re-check immediately before a write.
            let mut sync = studio14::Scalar::new(studio14::SYNC_TEMPO, f64::NAN);
            let rc = self.call(self.cb.get_mixer_param, studio14::ptr(&mut sync),
                Operation::Param("GetMixerParam", studio14::SYNC_TEMPO))?;
            if rc != 0 || !sync.manual_tempo() {
                return Ok(-1);
            }
            let mut p = studio14::Scalar::new(type_, value);
            return self.call(self.cb.set_mixer_param, studio14::ptr(&mut p), Operation::Param("SetMixerParam", type_));
        }
        let mut p = MixerParamDouble::new(type_, value);
        self.call(self.cb.set_mixer_param, &mut p as *mut MixerParamDouble as *mut c_void, Operation::Param("SetMixerParam", type_))
    }

    /// SetMixerParam SurfaceStatus: the status Setup > Control Surfaces shows beside this
    /// surface (Mackie: "ON" in 0xFF00, "N/A" in 0xFF0000) and the picture on its tile
    /// (`picture`: an absolute path to a file that exists, or "" for LV1's own). Send the
    /// picture every time: an empty one brings LV1's back. `surface_type` is the type
    /// `WMSD_GetAvailableControllerInfo` gave. Ok(0) = LV1 found the surface.
    pub fn set_surface_status(&self, surface_type: &str, status: &str, color: u32, picture: &str) -> Result<i32, Fault> {
        if self.studio14 {
            if !self.controls_ready() {
                return Ok(-1);
            }
            let mut p = studio14::Status::new(surface_type, status, color, picture);
            return self.call(self.cb.set_mixer_param, studio14::ptr(&mut *p), Operation::Param("SetMixerParam", param::SURFACE_STATUS));
        }
        let mut p = MixerParamSurfaceStatus::new(surface_type, status, color, picture);
        self.call(self.cb.set_mixer_param, &mut *p as *mut MixerParamSurfaceStatus as *mut c_void, Operation::Param("SetMixerParam", param::SURFACE_STATUS))
    }

    /// SetMixerParam SurfacesData (7040, merged into LV1's rows): this surface's row in the
    /// show file. LV1 writes it into the open show at once; the show file has it once saved.
    /// Ok(LV1's return code; 0 = taken).
    pub fn set_show_data(&self, key: &ShowDataKey, data: &[u8]) -> Result<i32, Fault> {
        let mut d = ShowData::new(key.driver_id, key.mapper_id, key.version, data);
        if self.studio14 {
            if !self.controls_ready() {
                return Ok(-1);
            }
            let mut session = d.studio_session();
            return self.call(self.cb.set_mixer_param, studio14::ptr(&mut session), Operation::Param("SetMixerParam", param::SURFACES_DATA));
        }
        self.call(self.cb.set_mixer_param, d.param_ptr(), Operation::Param("SetMixerParam", param::SURFACES_DATA))
    }

    /// SendMixerCommand. Ok(LV1's return code).
    pub fn send_command(&self, c: &MixerCommand) -> Result<i32, Fault> {
        if self.studio14 {
            // A load may precede the first display update. Studio waits for
            // this reply even while its plug-in controls are unavailable.
            if c.command != crate::abi::command::SURFACE_DATA_PROCESSED || c.controller == 0 {
                return Ok(-1);
            }
            let mut ack = studio14::Ack::new(c.controller);
            return self.call(self.cb.send_mixer_command, studio14::ptr(&mut ack), Operation::Command(c.command));
        }
        let mut copy = Box::new(*c); // 0x451 bytes, and never our caller's memory
        self.call(self.cb.send_mixer_command, &mut *copy as *mut MixerCommand as *mut c_void, Operation::Command(c.command))
    }

    /// The first fault's code, if a call ever faulted.
    pub fn fault(&self) -> Option<u32> {
        self.first_fault.get().map(|f| f.code)
    }

    /// Format once on the worker, outside the host callback.
    pub fn fault_report(&self) -> Option<String> {
        if self.layout.load(Ordering::Acquire) == MISMATCH {
            return Some("Unexpected Waves control format. TuneSync is passive until restart.".to_string());
        }
        self.first_fault.get().map(|f| {
            format!("Host call #{} failed (0x{:08X}) in {}. TuneSync is passive until restart.", f.number, f.code, f.operation)
        })
    }

    /// Refuse every later call (the surface is being destroyed).
    pub fn shut(&self) {
        self.shut.store(true, Ordering::SeqCst);
    }

    pub fn calls(&self) -> u64 {
        self.calls.load(Ordering::Relaxed)
    }
}

/// Require all seven pointers to come from the same mixer. Trying both
/// libraries per entry would accidentally accept a mixed callback table.
pub fn verify_callbacks(cb: &CoreCallbacks) -> Result<(), String> {
    let table: [Option<HostFn>; 7] = [
        cb.set_mixer_control,
        cb.get_mixer_control,
        cb.set_mixer_assignments,
        cb.get_mixer_assignments,
        cb.set_mixer_param,
        cb.get_mixer_param,
        cb.send_mixer_command,
    ];
    let addresses = table.map(|f| f.map(|func| func as usize));
    if matches_core(&addresses, os::MIXER_CORES, |module, name| {
        os::mixer_core_export(module, name).map(|p| p as usize)
    }) {
        Ok(())
    } else {
        Err("no loaded mixer matches all seven control callbacks".into())
    }
}

fn matches_core(table: &[Option<usize>; 7], modules: &[&str], export: impl Fn(&str, &str) -> Option<usize>) -> bool {
    modules.iter().any(|module| {
        table.iter().zip(CALLBACK_EXPORTS).all(|(&ptr, name)| {
            ptr.is_some() && ptr == export(module, name)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_fault_keeps_the_request_and_stops_later_host_calls() {
        unsafe extern "C" fn unused(_: *mut c_void, _: *mut c_void) -> i32 { 0 }
        let cb = CoreCallbacks {
            get_mixer_control: Some(unused), set_mixer_control: Some(unused),
            get_mixer_assignments: None, set_mixer_assignments: None,
            get_mixer_param: Some(unused), set_mixer_param: Some(unused), send_mixer_command: Some(unused),
        };
        let mut core = 0u32;
        let lv1 = unsafe { Lv1::new((&mut core as *mut u32).cast(), cb) };
        let mut c = MixerControl::new(0, 0, 32, 4, 1);
        c.id.section_index = 2;
        c.set_text("private");
        let operation = Operation::Control("GetMixerControl", c.ctl_type, c.id);
        c.id.track_index = 0;
        assert!(lv1.fault_report().is_none());
        lv1.first_fault.get_or_init(|| CallFault { number: 260, code: 0xc0000005, operation });
        assert_eq!(lv1.get_control(&mut c), Err(Fault(0xc0000005)));
        assert_eq!(lv1.set_control(&c), Err(Fault(0xc0000005)));
        assert_eq!(lv1.get_param_double(param::MIXER_SETTING_TEMPO), Err(Fault(0xc0000005)));
        assert_eq!(lv1.calls(), 0);
        let report = lv1.fault_report().unwrap();
        assert!(report.contains("#260 failed (0xC0000005) in GetMixerControl"));
        assert!(report.contains("track_index=32 section=4 section_index=2 channel=-1 control_id=1"));
        assert!(!report.contains("private"));
    }

    #[test]
    fn param_diagnostics_distinguish_tempo_from_status() {
        assert_eq!(Operation::Param("GetMixerParam", param::MIXER_SETTING_TEMPO).to_string(), "GetMixerParam param=4019");
        assert_eq!(Operation::Param("SetMixerParam", param::SURFACE_STATUS).to_string(), "SetMixerParam param=7031");
    }

    #[test]
    fn only_a_complete_table_from_one_mixer_is_accepted() {
        let modules = ["MixerCoreSG.dll", "MixerCore.dll"];
        let resolve = |module: &str, name: &str| {
            let index = CALLBACK_EXPORTS.iter().position(|&n| n == name)?;
            Some(index + if module == modules[0] { 100 } else { 200 })
        };
        let sg = CALLBACK_EXPORTS.map(|name| resolve(modules[0], name));
        let native = CALLBACK_EXPORTS.map(|name| resolve(modules[1], name));
        assert!(matches_core(&sg, &modules, resolve));
        assert!(matches_core(&native, &modules, resolve));
        assert!(!matches_core(&native, &modules[..1], resolve));
        let mut mixed = sg;
        mixed[6] = native[6];
        assert!(!matches_core(&mixed, &modules, resolve));
        mixed[6] = None;
        assert!(!matches_core(&mixed, &modules, |_, name| {
            if name == CALLBACK_EXPORTS[6] { None } else { resolve(modules[0], name) }
        }));
    }
}

/// Copies `n` bytes from a pointer LV1 handed us without trusting it.
///
/// # Safety
/// `dst` must be valid for `n` bytes.
pub unsafe fn safe_copy(dst: *mut u8, src: *const u8, n: usize) -> bool {
    !src.is_null() && os::read_memory(dst, src, n)
}
