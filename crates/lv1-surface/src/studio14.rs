//! Windows SoundGrid Studio 14.9 mixer parameters. Studio uses the same IDs
//! as LV1 but a shorter header. Keep self-referential strings in final storage.
//! Layout checked against Studio MyMon and MixerCoreSG, independently of the
//! 460-byte plug-in controls. No LV1 mixer-start acknowledgement in this ABI.
use std::ffi::c_void;

use crate::abi::{command, param, FixedStr, MemObj};

pub(crate) const SYNC_TEMPO: u32 = 4027;

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub(crate) struct Header {
    size: u32,
    kind: u32,
    pub flags: u32,
    reserved: [u8; 16],
    pub id: u32,
    pub index: u32,
    zero: u32,
    enabled: u8,
}

impl Header {
    pub fn new(id: u32) -> Self {
        Self { size: 0, kind: 2, flags: 0, reserved: [0; 16], id, index: u32::MAX, zero: 0, enabled: 1 }
    }
}

// Read requests have spare space as on the LV1 path. 4027 returns the sync
// switch in the header's integer slot. Its initial -1 means "unknown".
#[repr(C, packed)]
pub(crate) struct Scalar {
    pub head: Header,
    pub bpm: f64,
    spare: [u8; 0x100 - 0x31],
}

impl Scalar {
    pub fn new(id: u32, bpm: f64) -> Self {
        Self { head: Header::new(id), bpm, spare: [0; 0x100 - 0x31] }
    }

    pub fn manual_tempo(&self) -> bool {
        self.head.id == SYNC_TEMPO && self.head.index == 0
    }
}

#[repr(C, packed)]
pub(crate) struct Status {
    head: Header,
    name: FixedStr<0x400>,
    index: u32,
    color: u32,
    text: FixedStr<0x10>,
    picture: FixedStr<0x400>,
}

impl Status {
    pub fn new(name: &str, text: &str, color: u32, picture: &str) -> Box<Self> {
        let mut s = Box::new(Self {
            head: Header::new(param::SURFACE_STATUS),
            name: FixedStr::empty(),
            index: u32::MAX,
            color,
            text: FixedStr::empty(),
            picture: FixedStr::empty(),
        });
        s.name.set(name);
        s.text.set(text);
        s.picture.set(picture);
        s
    }
}

#[repr(C, packed)]
pub(crate) struct Session {
    pub head: Header,
    pub valid: u8,
    pub merge: u32,
    pub entries: MemObj,
}

// MyMon's response to a loaded surface_data table, consumed by MixerCoreSG.
// The controller pointer must be the one returned to Studio at creation.
#[repr(C, packed)]
pub(crate) struct Ack {
    size: u32,
    kind: u64,
    reserved: u64,
    command: u32,
    zero: [u8; 16],
    enabled: u32,
    a: u16,
    ia: u32,
    b: u16,
    ib: u32,
    tail: [u8; 0x405],
    controller: u64,
}

impl Ack {
    pub fn new(controller: u64) -> Self {
        Self {
            size: std::mem::size_of::<Self>() as u32, kind: 3, reserved: 0,
            command: command::SURFACE_DATA_PROCESSED, zero: [0; 16], enabled: 1,
            a: 0x100, ia: u32::MAX, b: 0x100, ib: u32::MAX,
            tail: [0; 0x405], controller,
        }
    }
}

pub(crate) fn ptr<T>(v: &mut T) -> *mut c_void {
    std::ptr::from_mut(v).cast()
}

const _: () = {
    use std::mem::{offset_of, size_of};
    assert!(size_of::<Header>() == 0x29);
    assert!(offset_of!(Header, id) == 0x1c);
    assert!(offset_of!(Header, index) == 0x20);
    assert!(offset_of!(Scalar, bpm) == 0x29);
    assert!(size_of::<Status>() == 0x889);
    assert!(offset_of!(Status, color) == 0x445);
    assert!(offset_of!(Status, text) == 0x449);
    assert!(offset_of!(Status, picture) == 0x471);
    assert!(size_of::<Session>() == 0x46);
    assert!(offset_of!(Session, entries) == 0x2e);
    assert!(size_of::<Ack>() == 0x445);
    assert!(offset_of!(Ack, command) == 0x14);
    assert!(offset_of!(Ack, controller) == 0x43d);
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studio_pointers_are_owned_by_the_box_and_survive_a_move() {
        let status = Status::new("TuneSync", "ON", 0x00ff00, "icon.png");
        let s = status;
        let base = (&*s as *const Status) as usize;
        assert_eq!(s.name.begin as usize, base + 0x41);
        assert_eq!(s.text.begin as usize, base + 0x461);
        assert_eq!(s.picture.begin as usize, base + 0x489);
        assert_eq!(s.picture.text(), "icon.png");
    }

    #[test]
    fn only_a_confirmed_sync_off_permits_midi_writes() {
        let mut p = Scalar::new(SYNC_TEMPO, f64::NAN);
        assert!(!p.manual_tempo());
        p.head.index = 1;
        assert!(!p.manual_tempo());
        p.head.index = 0;
        assert!(p.manual_tempo());
        p.head.id = param::MIXER_SETTING_TEMPO;
        assert!(!p.manual_tempo());
    }
}
