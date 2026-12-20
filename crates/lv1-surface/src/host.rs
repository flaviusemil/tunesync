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
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use crate::abi::{CoreCallbacks, HostFn, MixerCommand, MixerControl, MixerParamDouble, MixerParamSurfaceStatus, ShowData, CALLBACK_EXPORTS};
use crate::driver::ShowDataKey;
use crate::os;

/// A call into LV1 faulted (the exception code on Windows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault(pub u32);

pub struct Lv1 {
    core: *mut c_void,
    cb: CoreCallbacks,
    faulted: AtomicBool,
    fault_code: AtomicU32,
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
        Lv1 { core, cb, faulted: AtomicBool::new(false), fault_code: AtomicU32::new(0), shut: AtomicBool::new(false), calls: AtomicU64::new(0) }
    }

    fn call(&self, f: Option<HostFn>, arg: *mut c_void) -> Result<i32, Fault> {
        if self.faulted.load(Ordering::SeqCst) {
            return Err(Fault(self.fault_code.load(Ordering::SeqCst)));
        }
        if self.shut.load(Ordering::SeqCst) || self.core.is_null() {
            return Err(Fault(0));
        }
        let Some(f) = f else { return Err(Fault(0)) };
        self.calls.fetch_add(1, Ordering::Relaxed);
        match unsafe { os::guarded_call(f, self.core, arg) } {
            Ok(rc) => Ok(rc),
            Err(code) => {
                self.fault_code.store(code, Ordering::SeqCst);
                self.faulted.store(true, Ordering::SeqCst);
                Err(Fault(code))
            }
        }
    }

    /// GetMixerControl: fills `c` in place. Ok(LV1's return code; 0 = answered).
    pub fn get_control(&self, c: &mut MixerControl) -> Result<i32, Fault> {
        self.call(self.cb.get_mixer_control, c as *mut MixerControl as *mut c_void)
    }

    /// SetMixerControl. Asynchronous on LV1's side: read back to see it land.
    pub fn set_control(&self, c: &MixerControl) -> Result<i32, Fault> {
        let mut copy = *c; // LV1 takes a const pointer; never hand it our caller's memory
        self.call(self.cb.set_mixer_control, &mut copy as *mut MixerControl as *mut c_void)
    }

    /// GetMixerParam of a double-valued param ([`crate::abi::param`]). LV1 writes the whole
    /// struct for the type with no size check, so it gets room to spare.
    pub fn get_param_double(&self, type_: u32) -> Result<Option<f64>, Fault> {
        #[repr(C, packed)]
        struct Roomy {
            p: MixerParamDouble,
            spare: [u8; 0xC3],
        }
        let mut b = Roomy { p: MixerParamDouble::new(type_, f64::NAN), spare: [0; 0xC3] };
        let rc = self.call(self.cb.get_mixer_param, &mut b as *mut Roomy as *mut c_void)?;
        let v = b.p.value;
        Ok((rc == 0 && v.is_finite()).then_some(v))
    }

    /// SetMixerParam of a double-valued param. Ok(LV1's return code; 0 = taken).
    pub fn set_param_double(&self, type_: u32, value: f64) -> Result<i32, Fault> {
        let mut p = MixerParamDouble::new(type_, value);
        self.call(self.cb.set_mixer_param, &mut p as *mut MixerParamDouble as *mut c_void)
    }

    /// SetMixerParam SurfaceStatus: the status Setup > Control Surfaces shows beside this
    /// surface (Mackie: "ON" in 0xFF00, "N/A" in 0xFF0000) and the picture on its tile
    /// (`picture`: an absolute path to a file that exists, or "" for LV1's own). Send the
    /// picture every time: an empty one brings LV1's back. `surface_type` is the type
    /// `WMSD_GetAvailableControllerInfo` gave. Ok(0) = LV1 found the surface.
    pub fn set_surface_status(&self, surface_type: &str, status: &str, color: u32, picture: &str) -> Result<i32, Fault> {
        let mut p = MixerParamSurfaceStatus::new(surface_type, status, color, picture);
        self.call(self.cb.set_mixer_param, &mut *p as *mut MixerParamSurfaceStatus as *mut c_void)
    }

    /// SetMixerParam SurfacesData (7040, merged into LV1's rows): this surface's row in the
    /// show file. LV1 writes it into the open show at once; the show file has it once saved.
    /// Ok(LV1's return code; 0 = taken).
    pub fn set_show_data(&self, key: &ShowDataKey, data: &[u8]) -> Result<i32, Fault> {
        let mut d = ShowData::new(key.driver_id, key.mapper_id, key.version, data);
        self.call(self.cb.set_mixer_param, d.param_ptr())
    }

    /// SendMixerCommand. Ok(LV1's return code).
    pub fn send_command(&self, c: &MixerCommand) -> Result<i32, Fault> {
        let mut copy = Box::new(*c); // 0x451 bytes, and never our caller's memory
        self.call(self.cb.send_mixer_command, &mut *copy as *mut MixerCommand as *mut c_void)
    }

    /// The first fault's code, if a call ever faulted.
    pub fn fault(&self) -> Option<u32> {
        self.faulted.load(Ordering::SeqCst).then(|| self.fault_code.load(Ordering::SeqCst))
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
