//! The settings window (docs/settings-hybrid.html): one page, touch-first. Every tap
//! target is at least 44 DIP, there are no small dropdowns and no tabs, and details open
//! as sheets inside the window. The page answers "is it working?" from the top: the
//! inputs, the last change, the Tunes (which scroll), the log, and More… for the
//! set-once settings.
//!
//! [`layout`] turns a [`Model`] and the window's own [`View`] state into a [`Frame`];
//! the shell paints its items and feeds pointer events back to [`View`], which answers
//! with [`Command`]s for the shell to carry out.
use tunesync::log::Level;
use tunesync::midi_map::{Intent, TEMPO_CC, TEMPO_HIGH_CC};
use tunesync::settings::is_ipv4;
use tunesync::tune::{pitch_class_name, scale_name, Spelling, NUM_SCALES};

use crate::draw::theme::*;
use crate::draw::{fit, Align, Color, Font, Item, Rect};
use crate::model::{brief_line, pretty_key, Model, PeerRow};

pub const WIDTH: f32 = 480.0;
pub const MIN_HEIGHT: f32 = 560.0;
pub const DEFAULT_HEIGHT: f32 = 700.0;
const PAD: f32 = 14.0;
const GAP: f32 = 12.0;
const TILE_H: f32 = 60.0;
const ROW_GAP: f32 = 6.0;
const OPT_H: f32 = 48.0;
/// Buttons on the page (Apply now…, Rescan, Full log) and in sheets.
const BTN_H: f32 = 44.0;
/// The last change, and the Tempo tile beside it.
const HERO_H: f32 = 92.0;
const TEMPO_W: f32 = 110.0;
/// Row 1: MIDI in takes what RTP-MIDI and Channel leave.
const RTP_W: f32 = 120.0;
const CHANNEL_W: f32 = 92.0;
/// A Tune's row.
const TUNE_H: f32 = 46.0;
/// The page's log: one line of text, and the time column before it.
const LOG_LINE: f32 = 18.0;
const LOG_STAMP_W: f32 = 66.0;
/// The log's monospace size (the design's 12.5 px Consolas).
const LOG_SIZE: f32 = 12.5;
const MORE_H: f32 = 48.0;
/// Status dots.
const DOT_R: f32 = 4.5;
/// A sheet pulled down this far (DIP) closes when let go...
const DISMISS_PULL: f32 = 90.0;
/// ...or pulled a little and flicked down at least this fast (DIP per ms).
const DISMISS_FLICK: f32 = 0.6;
/// A forgotten peer's row offers Undo this long.
const FORGOT_MS: u64 = 8000;
/// A connected peer's dot breathes once in this time...
const BREATH_MS: u64 = 2400;
/// ...and MIDI from it sends a ripple out for this long.
const RIPPLE_MS: u64 = 900;

/// What the shell must do.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    SetMidiPort(String),
    SetRtpEnabled(bool),
    SetRtpName(String),
    SetRtpPort(u16),
    SetChannel(u8),
    SetScaleCc(u8),
    SetSpelling(Spelling),
    ApplyNow(Intent),
    Rescan,
    CopyLog,
    ClearLog,
    Connect { ip: String, port: u16, name: String },
    Forget { ip: String, port: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberField {
    ScaleCc,
    RtpPort,
    /// An RTP-MIDI peer's IPv4 address, and ":port" when it is not 5004: for an iPad or Mac
    /// on another VLAN, which discovery can't see.
    Peer,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Sheet {
    MidiIn,
    Rtp,
    Channel,
    /// A keypad; the digits typed so far.
    Number(NumberField, String),
    /// Apply now: a key and a scale for the Rcv Tunes, and a button that says what it does.
    Apply,
    /// The set-once settings and the cue table.
    More,
    /// LV1's tempo, and how the tracks set it.
    Tempo,
    Log,
}

/// Something that can be tapped.
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    MidiTile,
    RtpTile,
    ChannelTile,
    TempoTile,
    Spelling(Spelling),
    Rescan,
    /// The page's Apply now…: opens the Apply sheet.
    ApplyNowOpen,
    /// The Apply sheet's button.
    ApplyNow,
    FullLog,
    /// The page's More… row.
    MoreRow,
    /// More's rows: the Scale CC keypad, the Tempo sheet.
    ScaleCcRow,
    TempoCues,
    Done,
    /// A sheet's Cancel: closes it (or goes back) and sets nothing.
    Cancel,
    Scrim,
    MidiPort(String),
    RtpSwitch,
    RtpPortField,
    Forget(String, u16),
    /// A forgotten peer's Undo: invites it again.
    Undo,
    Connect(String, u16, String),
    Channel(u8),
    Digit(u8),
    /// The address keypad's "." and ":".
    Dot,
    Colon,
    /// The RTP sheet's "Add by address".
    AddPeer,
    Backspace,
    PickKey(Option<u8>),
    PickScale(Option<u8>),
    CopyLog,
    ClearLog,
    /// A list that scrolls when dragged.
    TunesList,
    SheetList,
    /// A sheet's grab bar and title: dragged down, the sheet follows and closes.
    SheetGrab,
}

impl Hit {
    fn scrolls(&self) -> Option<Scroller> {
        match self {
            Hit::TunesList => Some(Scroller::Tunes),
            Hit::SheetList => Some(Scroller::Sheet),
            Hit::SheetGrab => Some(Scroller::Grab),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scroller {
    Tunes,
    /// A sheet's rows; pulled down past their top, the sheet itself.
    Sheet,
    /// The sheet itself.
    Grab,
}

/// One painted frame: items in paint order, tap regions (later ones are on top), and the
/// text field the shell overlays with a native edit control (the RTP session name).
#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub items: Vec<Item>,
    pub hits: Vec<(Rect, Hit)>,
    pub edit: Option<(Rect, String)>,
    /// Something on it moves: lay out and paint again in a frame's time (about 30 ms).
    pub animating: bool,
    /// How far each list can scroll, for clamping.
    tunes_max: f32,
    sheet_max: f32,
}

impl Frame {
    pub fn hit_at(&self, x: f32, y: f32) -> Option<&Hit> {
        self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, h)| h)
    }

    /// How far the open sheet's rows can scroll; 0 when they all fit.
    pub fn sheet_max(&self) -> f32 {
        self.sheet_max
    }
}

#[derive(Clone, Debug)]
struct Drag {
    hit: Hit,
    x: f32,
    y: f32,
    scroll0: f32,
    moved: bool,
    /// The last move and the speed down to it (DIP per ms), for a flick.
    last_y: f32,
    last_ms: u64,
    vy: f32,
}

/// The window's own state: the open sheet, scroll positions, what is pressed, and the
/// key and scale picked for Apply now.
#[derive(Clone, Debug, Default)]
pub struct View {
    pub sheet: Option<Sheet>,
    /// The sheet the open one was opened from (More, RTP-MIDI): Done, Set, Cancel and
    /// Escape go back to it.
    parent: Option<Sheet>,
    pub pick_key: Option<u8>,
    pub pick_scale: Option<u8>,
    pub tunes_scroll: f32,
    pub sheet_scroll: f32,
    /// How far the open sheet is pulled down by a finger (0 = in place).
    pub sheet_pull: f32,
    /// The peer just forgotten, shown where it was with Undo for a few seconds.
    pub forgot: Option<Forgot>,
    /// The host's clock, set before each layout: what moves is drawn for this moment, and
    /// the model's times (`PeerRow::midi_at_ms`) are on it. 0 = nothing moves (previews, tests).
    pub now_ms: u64,
    drag: Option<Drag>,
    /// The scrolling list under a press on one of its rows.
    list_under: Option<Hit>,
    tunes_max: f32,
    sheet_max: f32,
}

/// A forgotten RTP-MIDI peer: its row, its section and place there, and when.
#[derive(Clone, Debug, PartialEq)]
pub struct Forgot {
    pub peer: PeerRow,
    pub connected: bool,
    pub index: usize,
    pub at_ms: u64,
}

/// A tap moves less than this; more is a drag.
const SLOP: f32 = 8.0;

impl View {
    pub fn new() -> View {
        View { pick_key: Some(9), pick_scale: Some(3), ..Default::default() }
    }

    /// The forgotten peer still offered with Undo: not after [`FORGOT_MS`] (when the clock
    /// runs), nor once it is a peer again.
    fn forgot_live(&self, m: &Model) -> Option<&Forgot> {
        self.forgot
            .as_ref()
            .filter(|f| self.now_ms == 0 || self.now_ms.saturating_sub(f.at_ms) < FORGOT_MS)
            .filter(|f| !m.rtp.peers.iter().any(|p| p.ip == f.peer.ip && p.port == f.peer.port))
    }

    /// The hit under the finger, drawn pressed until it lifts.
    pub fn pressed(&self) -> Option<&Hit> {
        self.drag.as_ref().filter(|d| !d.moved && d.hit.scrolls().is_none()).map(|d| &d.hit)
    }

    pub fn pointer_down(&mut self, f: &Frame, x: f32, y: f32) {
        self.tunes_max = f.tunes_max;
        self.sheet_max = f.sheet_max;
        // A press inside a list may still be a tap on one of its rows: keep the row, and
        // remember the list's scroll for a drag.
        let hit = f.hit_at(x, y).cloned();
        let list = f.hits.iter().rev().find(|(r, h)| r.contains(x, y) && h.scrolls().is_some()).map(|(_, h)| h.clone());
        let scroll0 = match list.as_ref().and_then(|h| h.scrolls()) {
            Some(Scroller::Tunes) => self.tunes_scroll,
            Some(Scroller::Sheet) => self.sheet_scroll,
            Some(Scroller::Grab) | None => 0.0,
        };
        self.sheet_pull = 0.0;
        let now = self.now_ms;
        self.drag = hit.map(|h| Drag { hit: h, x, y, scroll0, moved: false, last_y: y, last_ms: now, vy: 0.0 });
        if let (Some(d), Some(l)) = (self.drag.as_mut(), list) {
            if d.hit.scrolls().is_none() {
                // Remember the list too: a row press that moves becomes a scroll.
                d.scroll0 = scroll0;
                self.list_under = Some(l);
            }
        }
    }

    pub fn pointer_move(&mut self, x: f32, y: f32) {
        let Some(d) = self.drag.as_mut() else { return };
        if !d.moved && ((x - d.x).abs() > SLOP || (y - d.y).abs() > SLOP) {
            d.moved = true;
        }
        if self.now_ms > d.last_ms {
            d.vy = (y - d.last_y) / (self.now_ms - d.last_ms) as f32;
            d.last_ms = self.now_ms;
        }
        d.last_y = y;
        if !d.moved {
            return;
        }
        let target = d.hit.scrolls().or_else(|| self.list_under.as_ref().and_then(|h| h.scrolls()));
        let s = d.scroll0 - (y - d.y);
        match target {
            Some(Scroller::Tunes) => self.tunes_scroll = s.clamp(0.0, self.tunes_max),
            // past the top of its rows, the sheet itself comes down with the finger
            Some(Scroller::Sheet) => {
                self.sheet_scroll = s.clamp(0.0, self.sheet_max);
                self.sheet_pull = (-s).max(0.0);
            }
            Some(Scroller::Grab) => self.sheet_pull = (y - d.y).max(0.0),
            None => {}
        }
    }

    /// The finger lifted: a tap on the hit it went down on (and still is over) acts.
    pub fn pointer_up(&mut self, f: &Frame, x: f32, y: f32, m: &Model) -> Vec<Command> {
        self.list_under = None;
        let pull = std::mem::take(&mut self.sheet_pull);
        let Some(d) = self.drag.take() else { return Vec::new() };
        if d.moved && pull > 0.0 {
            // A finger that stopped before lifting is not a flick.
            let flick = d.vy >= DISMISS_FLICK && self.now_ms.saturating_sub(d.last_ms) < 100;
            if pull >= DISMISS_PULL || (flick && pull >= 16.0) {
                self.close_sheet(); // as a tap on the scrim: nothing set
            }
            return Vec::new(); // else it springs back
        }
        if d.moved || f.hit_at(x, y) != Some(&d.hit) {
            return Vec::new();
        }
        self.tap(&d.hit, m)
    }

    /// A mouse wheel or touchpad scroll over (x, y), in DIPs (positive = down).
    pub fn wheel(&mut self, f: &Frame, x: f32, y: f32, dy: f32) {
        let list = f.hits.iter().rev().find(|(r, h)| r.contains(x, y) && h.scrolls().is_some()).map(|(_, h)| h.clone());
        match list.and_then(|h| h.scrolls()) {
            Some(Scroller::Tunes) => self.tunes_scroll = (self.tunes_scroll + dy).clamp(0.0, f.tunes_max),
            // over the title too: a wheel never closes a sheet
            Some(Scroller::Sheet | Scroller::Grab) => self.sheet_scroll = (self.sheet_scroll + dy).clamp(0.0, f.sheet_max),
            None => {}
        }
    }

    /// The window closes (or hides): every sheet closes, so it opens on the page again.
    pub fn close(&mut self) {
        self.close_sheet();
    }

    /// Escape while a sheet is open: back one sheet.
    pub fn back(&mut self) -> bool {
        if self.sheet.is_some() {
            self.go_back();
            return true;
        }
        false
    }

    fn open(&mut self, s: Sheet) {
        self.sheet = Some(s);
        self.parent = None;
        self.sheet_scroll = 0.0;
    }

    /// Opens `s` over the open sheet, which it comes back to.
    fn open_child(&mut self, s: Sheet) {
        self.parent = self.sheet.take();
        self.sheet = Some(s);
        self.sheet_scroll = 0.0;
    }

    /// To the sheet this one came from, or closed.
    fn go_back(&mut self) {
        match self.parent.take() {
            Some(p) => {
                self.sheet = Some(p);
                self.sheet_scroll = 0.0;
                self.sheet_pull = 0.0;
            }
            None => self.close_sheet(),
        }
    }

    /// The scrim, a pull: every sheet closes.
    fn close_sheet(&mut self) {
        self.sheet = None;
        self.parent = None;
        self.sheet_scroll = 0.0;
        self.sheet_pull = 0.0;
    }

    /// What a tap on `h` does.
    pub fn tap(&mut self, h: &Hit, m: &Model) -> Vec<Command> {
        let s = &m.settings;
        let mut out = Vec::new();
        match h {
            Hit::MidiTile => self.open(Sheet::MidiIn),
            Hit::RtpTile => self.open(Sheet::Rtp),
            Hit::ChannelTile => self.open(Sheet::Channel),
            Hit::TempoTile => self.open(Sheet::Tempo),
            Hit::FullLog => self.open(Sheet::Log),
            Hit::ApplyNowOpen => {
                // it opens on what is playing
                (self.pick_key, self.pick_scale) = now_pick(m);
                self.open(Sheet::Apply);
            }
            Hit::MoreRow => self.open(Sheet::More),
            Hit::ScaleCcRow => self.open_child(Sheet::Number(NumberField::ScaleCc, String::new())),
            Hit::TempoCues => self.open_child(Sheet::Tempo),
            Hit::Spelling(sp) => {
                if *sp != s.spelling {
                    out.push(Command::SetSpelling(*sp));
                }
            }
            Hit::Rescan => out.push(Command::Rescan),
            Hit::ApplyNow => {
                let i = Intent { pitch_class: self.pick_key, scale: self.pick_scale, ..Default::default() };
                if !i.is_empty() && rcv_count(m) > 0 {
                    out.push(Command::ApplyNow(i));
                    self.close_sheet();
                }
            }
            Hit::Scrim => self.close_sheet(),
            Hit::Cancel => self.go_back(),
            Hit::Done => {
                if let Some(Sheet::Number(field, buf)) = &self.sheet {
                    let c = number_command(*field, buf);
                    // typed but not valid (out of range, not an address yet): keep it, shown
                    // in orange; Cancel leaves it
                    if !buf.is_empty() && c.is_none() {
                        return out;
                    }
                    out.extend(c);
                }
                // a keypad goes back to the sheet it came from (RTP-MIDI, More)
                self.go_back();
            }
            Hit::MidiPort(name) => {
                if *name != s.midi_port {
                    out.push(Command::SetMidiPort(name.clone()));
                }
                self.close_sheet();
            }
            Hit::RtpSwitch => out.push(Command::SetRtpEnabled(!s.rtp_enabled)),
            Hit::RtpPortField => self.open_child(Sheet::Number(NumberField::RtpPort, String::new())),
            Hit::AddPeer => self.open_child(Sheet::Number(NumberField::Peer, String::new())),
            Hit::Forget(ip, port) => {
                // remember where its row was, for Undo
                if let Some(p) = m.rtp.peers.iter().find(|p| p.ip == *ip && p.port == *port) {
                    let index = m.rtp.peers.iter().filter(|q| q.connected == p.connected).position(|q| q.ip == *ip && q.port == *port).unwrap_or(0);
                    self.forgot = Some(Forgot { peer: p.clone(), connected: p.connected, index, at_ms: self.now_ms });
                }
                out.push(Command::Forget { ip: ip.clone(), port: *port });
            }
            Hit::Undo => {
                if let Some(f) = self.forgot.take() {
                    out.push(Command::Connect { ip: f.peer.ip, port: f.peer.port, name: f.peer.name });
                }
            }
            Hit::Connect(ip, port, name) => out.push(Command::Connect { ip: ip.clone(), port: *port, name: name.clone() }),
            Hit::Channel(c) => {
                if *c != s.channel {
                    out.push(Command::SetChannel(*c));
                }
                self.close_sheet();
            }
            Hit::Digit(d) => {
                if let Some(Sheet::Number(field, buf)) = &mut self.sheet {
                    // "255.255.255.255:65534" is 21
                    if buf.len() < if *field == NumberField::Peer { 21 } else { 5 } {
                        buf.push(char::from(b'0' + d));
                    }
                }
            }
            Hit::Dot | Hit::Colon => {
                if let Some(Sheet::Number(NumberField::Peer, buf)) = &mut self.sheet {
                    // after a digit only: a dot between the address's four parts, then one colon
                    let after_digit = buf.ends_with(|c: char| c.is_ascii_digit());
                    let dots = buf.matches('.').count();
                    let ok = if *h == Hit::Dot { dots < 3 && !buf.contains(':') } else { dots == 3 && !buf.contains(':') };
                    if after_digit && ok {
                        buf.push(if *h == Hit::Dot { '.' } else { ':' });
                    }
                }
            }
            Hit::Backspace => {
                if let Some(Sheet::Number(_, buf)) = &mut self.sheet {
                    buf.pop();
                }
            }
            Hit::PickKey(k) => self.pick_key = *k,
            Hit::PickScale(sc) => self.pick_scale = *sc,
            Hit::CopyLog => out.push(Command::CopyLog),
            Hit::ClearLog => out.push(Command::ClearLog),
            Hit::TunesList | Hit::SheetList | Hit::SheetGrab => {}
        }
        out
    }
}

/// What is playing: the most common key and scale among the Tunes that receive (the lower
/// number on a tie). Apply now opens on it.
pub fn now_pick(m: &Model) -> (Option<u8>, Option<u8>) {
    let most = |vals: Vec<u8>| -> Option<u8> {
        let mut counts = [0usize; 256];
        for v in &vals {
            counts[*v as usize] += 1;
        }
        let best = *counts.iter().max()?;
        (best > 0).then(|| counts.iter().position(|c| *c == best).unwrap() as u8)
    };
    let rcv = || m.tunes.iter().filter(|t| t.ok && t.receive);
    (most(rcv().filter_map(|t| t.pc).collect()), most(rcv().filter_map(|t| t.scale_no).collect()))
}

/// The Tunes Apply now sets: the well-formed ones that receive.
pub fn rcv_count(m: &Model) -> usize {
    m.tunes.iter().filter(|t| t.ok && t.receive).count()
}

/// The Apply sheet's button: what it will do, and whether it can.
fn apply_label(m: &Model, v: &View) -> (String, bool) {
    let n = rcv_count(m);
    let tunes = format!("{n} Rcv Tune{}", if n == 1 { "" } else { "s" });
    let key = v.pick_key.map(|k| key_label(Some(k)));
    let scale = v.pick_scale.and_then(scale_name);
    match (key, scale) {
        _ if n == 0 => ("No Rcv Tunes to set".into(), false),
        (None, None) => ("Pick a key or a scale".into(), false),
        (Some(k), Some(sc)) => (format!("Set {k} {sc} on {tunes}"), true),
        (Some(k), None) => (format!("Set key {k} on {tunes}"), true),
        (None, Some(sc)) => (format!("Set {sc} on {tunes}"), true),
    }
}

/// How the Tempo sheet's readout is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// A cue or the clock set it (green).
    Set,
    /// LV1's own tempo: nothing has set it.
    Plain,
    /// The last set didn't land (orange).
    Warn,
    /// Tempo unavailable.
    Unread,
}

/// The Tempo sheet's readout: the tempo, where it came from (or why it isn't what was
/// asked for), and its tone.
pub fn tempo_readout(m: &Model) -> (String, String, Tone) {
    let t = &m.tempo;
    if t.bpm.is_empty() {
        return ("—".into(), "Tempo unavailable".into(), Tone::Unread);
    }
    let big = format!("{} BPM", t.bpm);
    if t.problem {
        let cue = if t.clock || t.cue.is_empty() { "MIDI clock" } else { t.cue.as_str() };
        let mut line = format!("{} BPM ({cue}) at {} didn't land", t.requested, t.stamp);
        if m.lv1_problem.is_some() {
            line += ": Host stopped responding";
        }
        return (big, line, Tone::Warn);
    }
    if t.stamp.is_empty() {
        return (big, "Host tempo. No cue received yet.".into(), Tone::Plain);
    }
    if t.clock {
        let from = t.source.strip_prefix("MIDI ").unwrap_or(&t.source);
        return (big, format!("following MIDI clock from {from}"), Tone::Set);
    }
    (big, format!("set {} by {} · {}", t.stamp, t.cue, t.source), Tone::Set)
}

/// The port a peer typed without one is invited on: RTP-MIDI's usual control port.
pub const PEER_PORT: u16 = 5004;

/// The keypad's value, when it is in range: for an address, "a.b.c.d" or "a.b.c.d:port"
/// (port 1..65534: its data port is the next one up).
pub fn number_command(field: NumberField, buf: &str) -> Option<Command> {
    if field == NumberField::Peer {
        let (ip, port) = match buf.split_once(':') {
            Some((ip, p)) => (ip, p.parse::<u16>().ok().filter(|p| (1..=65534).contains(p))?),
            None => (buf, PEER_PORT),
        };
        return is_ipv4(ip).then(|| Command::Connect { ip: ip.to_string(), port, name: String::new() });
    }
    let n: u32 = buf.parse().ok()?;
    match field {
        NumberField::ScaleCc if n <= 119 => Some(Command::SetScaleCc(n as u8)),
        NumberField::RtpPort if (1024..=65534).contains(&n) => Some(Command::SetRtpPort(n as u16)),
        _ => None,
    }
}

// ---------------------------------------------------------------- building a frame

struct B<'a> {
    f: Frame,
    v: &'a View,
}

impl B<'_> {
    fn bx(&mut self, r: Rect, radius: f32, fill: Color, stroke: Option<Color>) {
        self.f.items.push(Item::Box { r, radius, fill, stroke });
    }
    fn text(&mut self, r: Rect, t: &str, size: f32, weight: u16, color: Color, align: Align) {
        self.f.items.push(Item::Text { r, text: t.to_string(), size, weight, color, align, font: Font::Ui });
    }
    fn mono(&mut self, r: Rect, t: &str, size: f32, color: Color) {
        self.f.items.push(Item::Text { r, text: t.to_string(), size, weight: 400, color, align: Align::Left, font: Font::Mono });
    }
    /// A box filled from `from` to `to`, left to right (or top to bottom), as opaque bands
    /// over `under`, the colour it sits on: renderers fill flat, and opaque bands that
    /// overlap a little show no seams.
    #[allow(clippy::too_many_arguments)]
    fn gradient(&mut self, r: Rect, radius: f32, from: Color, to: Color, under: Color, vertical: bool, stroke: Option<Color>) {
        let at = |t: f32| {
            let a = from.a() as f32 + (to.a() as f32 - from.a() as f32) * t;
            from.with_alpha(a.round() as u8).over(under)
        };
        let len = if vertical { r.h } else { r.w };
        let along = |p0: f32, l: f32| if vertical { Rect::new(r.x, r.y + p0, r.w, l) } else { Rect::new(r.x + p0, r.y, l, r.h) };
        // the rounded ends, and the bands between them
        self.bx(along(0.0, 2.0 * radius), radius, at(0.0), None);
        let inner = len - 2.0 * radius;
        let n = (inner / 6.0).ceil().max(1.0) as usize;
        for i in 0..n {
            let p0 = radius + inner * i as f32 / n as f32;
            let p1 = radius + inner * (i + 1) as f32 / n as f32;
            let l = if i + 1 < n { p1 - p0 + 1.0 } else { p1 - p0 };
            self.bx(along(p0, l), 0.0, at((p0 + p1) / 2.0 / len), None);
        }
        self.bx(along(len - 2.0 * radius, 2.0 * radius), radius, at(1.0), None);
        if let Some(c) = stroke {
            self.bx(r, radius, Color::rgba(0), Some(c));
        }
    }
    fn label(&mut self, r: Rect, t: &str) {
        self.text(r, &t.to_uppercase(), 12.0, 400, DIM, Align::Left);
    }
    fn dot(&mut self, cx: f32, cy: f32, color: Color, glow: bool) {
        self.f.items.push(Item::Dot { cx, cy, radius: DOT_R, color, glow });
    }
    fn hit(&mut self, r: Rect, h: Hit) {
        self.f.hits.push((r, h));
    }
    fn is_pressed(&self, h: &Hit) -> bool {
        self.v.pressed() == Some(h)
    }
    /// A tappable tile: a label over a value, a chevron at the right. The dot: its colour,
    /// whether it glows, and when MIDI last came (a ripple goes out of it then; 0 = never).
    /// The label and value sit centred in the tile; a value too long keeps its last two
    /// words ("MIDISPORT 4x4…In A").
    fn tile(&mut self, r: Rect, label: &str, value: &str, value_color: Color, dot: Option<(Color, bool, u64)>, h: Hit) {
        self.tile_unit(r, label, value, "", value_color, dot, h);
    }
    /// A tile whose value has a small unit after it ("121.4" "BPM").
    #[allow(clippy::too_many_arguments)]
    fn tile_unit(&mut self, r: Rect, label: &str, value: &str, unit: &str, value_color: Color, dot: Option<(Color, bool, u64)>, h: Hit) {
        let fill = if self.is_pressed(&h) { PRESSED } else { PANEL };
        self.bx(r, 10.0, fill, Some(LINE));
        let top = r.y + (r.h - 40.0) / 2.0;
        self.label(Rect::new(r.x + 12.0, top, r.w - 30.0, 16.0), label);
        let mut vx = r.x + 12.0;
        let vy = top + 18.0;
        if let Some((c, glow, midi_at_ms)) = dot {
            self.ripple(vx + 4.5, vy + 11.0, midi_at_ms);
            self.dot(vx + 4.5, vy + 11.0, c, glow);
            vx += 15.0;
        }
        let vw = r.right() - vx - 22.0;
        // "128 BPM" at one size, as the design draws it, when it fits; else the number and
        // a small unit right after it as a real font may draw it (up to 1/HEADROOM wider
        // than the estimate), so the two never meet ("121.4" "BPM")
        let whole = format!("{value} {unit}");
        let (value, unit) = if unit.is_empty() {
            (value, "")
        } else if fit::width(&whole, 16.0, 400, Font::Ui) <= fit::room(vw, Font::Ui) {
            (whole.as_str(), "")
        } else {
            (value, unit)
        };
        let unit_w = if unit.is_empty() { 0.0 } else { fit::width(unit, 11.0, 400, Font::Ui) / fit::HEADROOM + 4.0 };
        let shown = fit::keep_end(value, vw - unit_w, 16.0, 400, Font::Ui, 2);
        self.text(Rect::new(vx, vy, vw - unit_w, 22.0), &shown, 16.0, 400, value_color, Align::Left);
        if !unit.is_empty() {
            let ux = vx + fit::width(&shown, 16.0, 400, Font::Ui) / fit::HEADROOM + 4.0;
            self.text(Rect::new(ux, vy + 2.0, r.right() - 22.0 - ux, 20.0), unit, 11.0, 400, DIM, Align::Left);
        }
        self.text(Rect::new(r.right() - 21.0, r.y, 16.0, r.h), "›", 16.0, 400, DIM, Align::Center);
        self.hit(r, h);
    }
    /// A small button (Rescan, Full log, Copy).
    fn button(&mut self, r: Rect, t: &str, h: Hit, accent: bool) {
        self.button_in(r, r, t, h, accent);
    }
    /// A button that can't be used now: greyed, and not tappable.
    fn button_off(&mut self, r: Rect, t: &str) {
        self.bx(r, 8.0, PANEL2, Some(LINE));
        self.text(r, t, 14.5, 500, DIM, Align::Center);
    }
    /// A button drawn at `r` that takes taps anywhere in the larger `tap`.
    fn button_in(&mut self, r: Rect, tap: Rect, t: &str, h: Hit, accent: bool) {
        let fill = if self.is_pressed(&h) { PRESSED } else if accent { ACCD } else { PANEL2 };
        self.bx(r, 8.0, fill, Some(if accent { ACC } else { LINE }));
        self.text(r, t, 14.5, if accent { 600 } else { 400 }, FG, Align::Center);
        self.hit(tap, h);
    }
    /// A peer's status dot. Connected, it breathes, and each MIDI message from the peer
    /// sends a ripple out of it.
    fn peer_dot(&mut self, cx: f32, cy: f32, connected: bool, midi_at_ms: u64) {
        let now = self.v.now_ms;
        if !connected || now == 0 {
            self.dot(cx, cy, if connected { ACC } else { IDLE_DOT }, connected);
            return;
        }
        let tau = std::f32::consts::TAU;
        let b = 0.5 - 0.5 * ((now % BREATH_MS) as f32 / BREATH_MS as f32 * tau).cos(); // 0 -> 1 -> 0
        let halo = Item::Dot { cx, cy, radius: DOT_R * (1.45 + 0.55 * b), color: ACC.with_alpha((0x1c as f32 + 0x44 as f32 * b) as u8), glow: false };
        self.f.items.push(halo);
        self.ripple(cx, cy, midi_at_ms);
        self.f.items.push(Item::Dot { cx, cy, radius: DOT_R, color: ACC, glow: false });
        self.f.animating = true;
    }
    /// A ring going out of a dot for a moment after MIDI came at `midi_at_ms`.
    fn ripple(&mut self, cx: f32, cy: f32, midi_at_ms: u64) {
        let now = self.v.now_ms;
        let age = now.saturating_sub(midi_at_ms);
        if now == 0 || midi_at_ms == 0 || age >= RIPPLE_MS {
            return;
        }
        let t = age as f32 / RIPPLE_MS as f32;
        let out = 1.0 - (1.0 - t).powi(3); // fast, then settling
        self.f.items.push(Item::Ring { cx, cy, radius: DOT_R + 10.0 * out, width: 1.5, color: ACC.with_alpha((0xd0 as f32 * (1.0 - t)) as u8) });
        self.f.animating = true;
    }
    /// A 48 DIP option row in a sheet.
    fn option(&mut self, r: Rect, t: &str, sub: &str, on: bool, h: Hit) {
        let fill = if self.is_pressed(&h) { PRESSED } else if on { ACC_TINT } else { PANEL };
        self.bx(r, 8.0, fill, Some(if on { ACC } else { LINE }));
        self.text(Rect::new(r.x + 12.0, r.y, r.w - 120.0, r.h), t, 15.0, 400, FG, Align::Left);
        if !sub.is_empty() {
            self.text(Rect::new(r.right() - 220.0, r.y, 180.0, r.h), sub, 14.0, 400, DIM, Align::Right);
        }
        if on {
            self.text(Rect::new(r.right() - 34.0, r.y, 24.0, r.h), "✓", 16.0, 700, ACC, Align::Center);
        }
        self.hit(r, h);
    }
}

/// A key by its sharp name, "C♯" (pitch_class_name gives "C#/Db").
fn key_label(pc: Option<u8>) -> String {
    pc.map(|p| pretty_key(pitch_class_name(p).split('/').next().unwrap_or("?"))).unwrap_or_else(|| "Keep".into())
}


/// Lays out the whole window, `w` x `h` DIPs.
pub fn layout(m: &Model, v: &View, w: f32, h: f32) -> Frame {
    let mut b = B { f: Frame::default(), v };
    let s = &m.settings;
    let cw = w - 2.0 * PAD;
    b.bx(Rect::new(0.0, 0.0, w, h), 0.0, BG, None);
    let mut y = PAD;

    // ---- row 1: MIDI in, RTP-MIDI, Channel
    let midi_w = cw - RTP_W - CHANNEL_W - 20.0;
    let (midi_val, midi_col, midi_dot) = if s.midi_port.is_empty() {
        ("None".to_string(), DIM, None)
    } else if m.midi_open == s.midi_port {
        // open = green; MIDI arriving makes it glow and ripple
        (s.midi_port.clone(), FG, Some((ACC, m.midi_active, m.midi_at_ms)))
    } else {
        // gone: its name in orange, with an orange dot
        (s.midi_port.clone(), WARN, Some((WARN, false, 0)))
    };
    b.tile(Rect::new(PAD, y, midi_w, TILE_H), "MIDI in", &midi_val, midi_col, midi_dot, Hit::MidiTile);
    let connected = m.rtp.peers.iter().filter(|p| p.connected).count();
    let (rtp_val, rtp_col, rtp_dot) = if !s.rtp_enabled {
        ("Off".to_string(), DIM, None)
    } else if !m.rtp.open {
        ("Not open".to_string(), WARN, Some((WARN, false, 0)))
    } else if connected == 0 {
        ("No peers".to_string(), FG, Some((IDLE_DOT, false, 0)))
    } else {
        // a peer connected = green; MIDI from one makes it glow and ripple
        let midi_at = m.rtp.peers.iter().filter(|p| p.connected).map(|p| p.midi_at_ms).max().unwrap_or(0);
        (format!("{connected} peer{}", if connected == 1 { "" } else { "s" }), FG, Some((ACC, m.rtp.active, midi_at)))
    };
    b.tile(Rect::new(PAD + midi_w + 10.0, y, RTP_W, TILE_H), "RTP-MIDI", &rtp_val, rtp_col, rtp_dot, Hit::RtpTile);
    let ch = if s.channel == 0 { "Omni".to_string() } else { s.channel.to_string() };
    b.tile(Rect::new(w - PAD - CHANNEL_W, y, CHANNEL_W, TILE_H), "Channel", &ch, FG, None, Hit::ChannelTile);
    y += TILE_H + GAP;

    // ---- row 2: the last change (or what is wrong), LV1's tempo beside it
    if m.controls_only {
        hero(&mut b, m, Rect::new(PAD, y, cw, HERO_H));
    } else {
        hero(&mut b, m, Rect::new(PAD, y, cw - TEMPO_W - 10.0, HERO_H));
        let t = &m.tempo;
        // the number and a small "BPM": "121.4 BPM" at 16 DIP doesn't fit the tile
        let (tempo, unit, tempo_col) = if t.bpm.is_empty() { ("—", "", DIM) } else { (t.bpm.as_str(), "BPM", if t.problem { WARN } else { FG }) };
        b.tile_unit(Rect::new(w - PAD - TEMPO_W, y, TEMPO_W, HERO_H), "Tempo", tempo, unit, tempo_col, None, Hit::TempoTile);
    }
    y += HERO_H + GAP;

    // ---- the Tunes header: Apply now… acts on them, so it sits here
    b.label(Rect::new(PAD, y, 160.0, BTN_H), &format!("Tunes · {}", m.tunes.len()));
    let rescan = Rect::new(w - PAD - 96.0, y, 96.0, BTN_H);
    let apply = Rect::new(rescan.x - 12.0 - 124.0, y, 124.0, BTN_H);
    if m.tunes.is_empty() {
        b.button_off(apply, "Apply now…");
    } else {
        b.button(apply, "Apply now…", Hit::ApplyNowOpen, false);
    }
    b.button(rescan, "Rescan", Hit::Rescan, false);
    y += BTN_H + GAP;

    // ---- the bottom: More…, and the log above it
    let more = Rect::new(PAD, h - PAD - MORE_H, cw, MORE_H);
    // the Tunes take what they need, the log keeps at least two lines and gets the rest
    let log_fixed = GAP + BTN_H + 6.0;
    let room = more.y - GAP - y;
    let rows_h = m.tunes.len().max(1) as f32 * (TUNE_H + ROW_GAP) - ROW_GAP;
    let tunes_h = rows_h.min(room - log_fixed - 2.0 * LOG_LINE).max(TUNE_H);
    let mut lines_left = ((room - tunes_h - log_fixed) / LOG_LINE).floor().max(1.0) as usize;
    let mut entries: Vec<(&tunesync::log::LogLine, Vec<String>)> = Vec::new();
    for l in m.log.iter().rev() {
        if lines_left == 0 {
            break;
        }
        let lines = fit::wrap(&l.text, cw - LOG_STAMP_W, LOG_SIZE, 400, Font::Mono, lines_left.min(2));
        lines_left -= lines.len().max(1);
        entries.push((l, lines));
    }
    let log_h = entries.iter().map(|(_, ls)| ls.len().max(1) as f32 * LOG_LINE).sum::<f32>();

    // ---- the Tunes list: it scrolls
    let list = Rect::new(PAD, y, cw, tunes_h);
    b.f.tunes_max = (rows_h - list.h).max(0.0);
    let scroll = v.tunes_scroll.clamp(0.0, b.f.tunes_max);
    b.f.items.push(Item::Clip { r: list });
    b.hit(list, Hit::TunesList);
    if m.tunes.is_empty() {
        let r = Rect::new(list.x, list.y, list.w, TUNE_H);
        b.bx(r, 9.0, PANEL, Some(LINE));
        b.text(r.inset(12.0), "No Tune RT in this session", 15.0, 400, DIM, Align::Left);
    }
    for (i, t) in m.tunes.iter().enumerate() {
        let r = Rect::new(list.x, list.y + i as f32 * (TUNE_H + ROW_GAP) - scroll, list.w, TUNE_H);
        if r.intersects(&list) {
            tune_row(&mut b, r, t);
        }
    }
    b.f.items.push(Item::Unclip);

    // ---- the log: the newest entries first, a long one on two lines under its time
    let mut ly = more.y - GAP - log_h - 6.0 - BTN_H;
    b.label(Rect::new(PAD, ly, 200.0, BTN_H), "Log");
    b.button(Rect::new(w - PAD - 110.0, ly, 110.0, BTN_H), "Full log  ›", Hit::FullLog, false);
    ly += BTN_H + 6.0;
    for (l, lines) in &entries {
        log_entry(&mut b, Rect::new(PAD, ly, cw, LOG_LINE), l, lines);
        ly += lines.len().max(1) as f32 * LOG_LINE;
    }

    // ---- More…
    b.bx(more, 9.0, if b.is_pressed(&Hit::MoreRow) { PRESSED } else { PANEL }, Some(LINE));
    b.text(Rect::new(more.x + 14.0, more.y + 5.0, more.w - 50.0, 20.0), "More…", 15.0, 400, FG, Align::Left);
    let spelling = if s.spelling == Spelling::Flat { "♭ flats" } else { "♯ sharps" };
    b.text(Rect::new(more.x + 14.0, more.y + 25.0, more.w - 50.0, 17.0), &format!("Scale CC {} · {spelling} · the cue table", s.scale_cc), 13.0, 400, DIM, Align::Left);
    b.text(Rect::new(more.right() - 30.0, more.y, 16.0, more.h), "›", 15.0, 400, DIM, Align::Center);
    b.hit(more, Hit::MoreRow);

    if let Some(sheet) = &v.sheet {
        draw_sheet(&mut b, m, v, sheet, w, h);
    }
    b.f
}

/// The last change, or what is wrong: a label, a title and up to two lines of detail, in
/// green after a change, grey before the first, orange for a problem.
fn hero(b: &mut B, m: &Model, r: Rect) {
    let stamp_label = |stamp: &str| if stamp.is_empty() { "Last change".to_string() } else { format!("Last change · {stamp}") };
    let (label, title, meta, accent) = match (&m.lv1_problem, &m.last) {
        (Some(p), last) => (stamp_label(last.as_ref().map_or("", |l| l.stamp.as_str())), "Host stopped responding".to_string(), p.clone(), WARN),
        (None, Some(l)) => {
            let mut meta = brief_line(&l.brief);
            if !l.source.is_empty() {
                meta += &format!(" · from {}", l.source);
            }
            (stamp_label(&l.stamp), l.label.clone(), meta, if l.problem { WARN } else { ACC })
        }
        (None, None) => {
            let on = if m.settings.channel == 0 { "any channel".to_string() } else { format!("channel {}", m.settings.channel) };
            let found = match m.tunes.len() {
                0 => "no Tune RT found".to_string(),
                1 => "1 Tune found".to_string(),
                n => format!("{n} Tunes found"),
            };
            ("Last change".to_string(), "No change yet".to_string(), format!("Waiting for a cue on {on} · {found}"), IDLE_DOT)
        }
    };
    // the design's fades: green after a change, orange for a problem, flat grey before
    if accent == WARN {
        b.gradient(r, 8.0, Color::rgba(0xe3a33c33), Color::rgba(0xe3a33c10), BG, false, None);
    } else if accent == ACC {
        b.gradient(r, 8.0, Color::rgba(0x2b7d5940), Color::rgba(0x2b7d5914), BG, false, None);
    } else {
        b.bx(r, 8.0, PANEL, None);
    }
    b.bx(Rect::new(r.x, r.y, 4.0, r.h), 2.0, accent, None);
    let tw = r.w - 28.0;
    let lines = fit::wrap(&meta, tw, 13.5, 400, Font::Ui, 2);
    let block = 16.0 + 3.0 + 26.0 + 3.0 + lines.len() as f32 * 19.0;
    let mut y = r.y + (r.h - block) / 2.0;
    b.label(Rect::new(r.x + 14.0, y, tw, 16.0), &label);
    y += 19.0;
    let title_col = if accent == WARN { WARN } else if accent == ACC { FG } else { DIM };
    let title_w = if accent == ACC || accent == WARN { 700 } else { 600 };
    let title = fit::ellipsize(&title, tw, 23.0, title_w, Font::Ui);
    b.text(Rect::new(r.x + 14.0, y, tw, 27.0), &title, 23.0, title_w, title_col, Align::Left);
    y += 29.0;
    for l in &lines {
        b.text(Rect::new(r.x + 14.0, y, tw, 19.0), l, 13.5, 400, META, Align::Left);
        y += 19.0;
    }
}

/// A Tune: its track, name, key and scale, and Rcv/Lock (a bypassed one says so and greys
/// its key, as LV1 greys its slot).
fn tune_row(b: &mut B, r: Rect, t: &crate::model::TuneRow) {
    b.bx(r, 9.0, PANEL, Some(LINE));
    let x0 = r.x + 12.0;
    let status_w = 128.0;
    let free = r.w - 24.0 - status_w - 4.0 * 8.0 - 50.0 - 30.0;
    let (name_w, scale_w) = (free / 2.6, free * 1.6 / 2.6);
    let name_x = x0 + 50.0 + 8.0;
    let key_x = name_x + name_w + 8.0;
    let scale_x = key_x + 30.0 + 8.0;
    b.text(Rect::new(x0, r.y, 50.0, r.h), &t.label, 15.0, 400, FG, Align::Left);
    b.text(Rect::new(name_x, r.y, name_w, r.h), &fit::ellipsize(&t.name, name_w, 15.0, 400, Font::Ui), 15.0, 400, DIM, Align::Left);
    b.text(Rect::new(key_x, r.y, 30.0, r.h), &t.key, 18.0, 700, if t.bypassed { DIM } else { FG }, Align::Left);
    b.text(Rect::new(scale_x, r.y, scale_w, r.h), &fit::ellipsize(&t.scale, scale_w, 14.0, 400, Font::Ui), 14.0, 400, DIM, Align::Left);
    let (badge, fg, bg) = if !t.ok {
        ("Skipped", WARN, WARN_TINT)
    } else if t.receive {
        ("Rcv", ACC, RCV_TINT)
    } else {
        ("Lock", WARN, WARN_TINT)
    };
    // a pill 12 DIP either side of its word, as the design's badge
    let bw = (fit::width(badge, 13.0, 400, Font::Ui) / fit::HEADROOM + 24.0).round();
    let br = Rect::new(r.right() - 12.0 - bw, r.y + (r.h - 25.0) / 2.0, bw, 25.0);
    if t.bypassed {
        b.text(Rect::new(br.x - 6.0 - 70.0, r.y, 70.0, r.h), "Bypassed", 13.0, 400, DIM, Align::Right);
    }
    b.bx(br, 12.5, bg, None);
    b.text(br, badge, 13.0, 400, fg, Align::Center);
}

/// A log entry: its time, then its text on as many lines as `lines` holds.
fn log_entry(b: &mut B, r: Rect, l: &tunesync::log::LogLine, lines: &[String]) {
    let color = match l.level {
        Level::Ok => OK_TEXT,
        Level::Warn => WARN,
        Level::Info => FG,
    };
    b.mono(Rect::new(r.x, r.y, LOG_STAMP_W - 4.0, r.h), &l.stamp, LOG_SIZE, DIM);
    for (i, t) in lines.iter().enumerate() {
        b.mono(Rect::new(r.x + LOG_STAMP_W, r.y + i as f32 * r.h, r.w - LOG_STAMP_W, r.h), t, LOG_SIZE, color);
    }
}


/// A sheet over the page: a scrim, then a panel from the bottom with a grab bar, a title
/// and Done, and its rows (which scroll when they do not fit). Pulled down by the grab bar,
/// or by its rows past their top, it follows the finger and closes when let go far enough.
fn draw_sheet(b: &mut B, m: &Model, v: &View, sheet: &Sheet, w: f32, h: f32) {
    // Everything under the sheet stops being tappable.
    b.f.hits.clear();
    b.f.edit = None;
    let pull = v.sheet_pull.max(0.0);
    let s = &m.settings;
    let cw = w - 2.0 * PAD;

    // Rows first (into a scratch frame), so the panel can be sized to them.
    let mut rows = B { f: Frame::default(), v };
    let mut y = 0.0f32;
    let title: String;
    let mut done = "Done";
    // Cancel at the left (the title then sits in the middle), Done at the right or nothing,
    // and a button pinned under the rows
    let mut cancel = false;
    let mut right = true;
    let mut foot: Option<(String, bool)> = None;
    match sheet {
        Sheet::MidiIn => {
            title = "MIDI in".into();
            rows.option(Rect::new(0.0, y, cw, OPT_H), "None", "", s.midi_port.is_empty(), Hit::MidiPort(String::new()));
            y += OPT_H + ROW_GAP;
            let mut names = m.midi_ports.clone();
            if !s.midi_port.is_empty() && !names.contains(&s.midi_port) {
                names.push(s.midi_port.clone());
            }
            for n in &names {
                let sub = if !m.midi_ports.contains(n) {
                    "not connected"
                } else if *n == m.midi_open {
                    "open"
                } else {
                    ""
                };
                rows.option(Rect::new(0.0, y, cw, OPT_H), n, sub, *n == s.midi_port, Hit::MidiPort(n.clone()));
                y += OPT_H + ROW_GAP;
            }
            rows.text(Rect::new(0.0, y, cw, 36.0), "The port is reopened by name when it comes back.", 13.0, 400, DIM, Align::Left);
            y += 36.0;
        }
        Sheet::Rtp => {
            title = "RTP-MIDI".into();
            // the switch
            let r = Rect::new(0.0, y, cw, OPT_H);
            rows.bx(r, 8.0, PANEL, Some(LINE));
            rows.text(Rect::new(12.0, y, cw - 90.0, OPT_H), "Network session", 15.0, 400, FG, Align::Left);
            let sw = Rect::new(cw - 64.0, y + 9.0, 52.0, 30.0);
            rows.bx(sw, 15.0, if s.rtp_enabled { ACCD } else { PANEL2 }, Some(LINE));
            let knob = if s.rtp_enabled { sw.right() - 15.0 } else { sw.x + 15.0 };
            rows.f.items.push(Item::Dot { cx: knob, cy: sw.y + 15.0, radius: 12.0, color: FG, glow: false });
            rows.hit(r, Hit::RtpSwitch);
            y += OPT_H + ROW_GAP;
            // name (a native edit control sits here) and port
            let nr = Rect::new(0.0, y, cw, 44.0);
            rows.bx(nr, 8.0, PANEL, Some(LINE));
            rows.text(Rect::new(12.0, y, 110.0, 44.0), "Session name", 15.0, 400, DIM, Align::Left);
            // drawn too, for previews; on Windows the edit control covers it
            rows.text(Rect::new(130.0, y, cw - 142.0, 44.0), &s.rtp_name, 15.0, 400, FG, Align::Left);
            rows.f.edit = Some((Rect::new(124.0, y + 7.0, cw - 136.0, 30.0), s.rtp_name.clone()));
            y += 44.0 + ROW_GAP;
            let pr = Rect::new(0.0, y, cw, 44.0);
            rows.bx(pr, 8.0, if rows.is_pressed(&Hit::RtpPortField) { PRESSED } else { PANEL }, Some(LINE));
            rows.text(Rect::new(12.0, y, 110.0, 44.0), "UDP port", 15.0, 400, DIM, Align::Left);
            // a port taken by another session: the pair it moved to, and why
            let shown = if m.rtp.open && m.rtp.port != 0 && m.rtp.port != s.rtp_port {
                format!("{}  (and {})  ·  {} was taken", m.rtp.port, m.rtp.port as u32 + 1, s.rtp_port)
            } else {
                format!("{}  (and {})", s.rtp_port, s.rtp_port as u32 + 1)
            };
            rows.text(Rect::new(124.0, y, cw - 160.0, 44.0), &shown, 15.0, 400, FG, Align::Left);
            rows.text(Rect::new(cw - 24.0, y, 16.0, 44.0), "›", 15.0, 400, DIM, Align::Center);
            rows.hit(pr, Hit::RtpPortField);
            y += 44.0 + ROW_GAP;
            if s.rtp_enabled && !m.rtp.open && !m.rtp.error.is_empty() {
                rows.text(Rect::new(0.0, y, cw, 22.0), &m.rtp.error, 13.0, 400, WARN, Align::Left);
                y += 26.0;
            }
            let forgot = v.forgot_live(m);
            for connected in [true, false] {
                let peers: Vec<&PeerRow> = m.rtp.peers.iter().filter(|p| p.connected == connected).collect();
                let undo = forgot.filter(|f| f.connected == connected);
                if !connected && peers.is_empty() && undo.is_none() {
                    continue; // no remembered peers: no section
                }
                rows.label(Rect::new(0.0, y, cw, 26.0), if connected { "Connected" } else { "Remembered" });
                y += 26.0;
                if peers.is_empty() && undo.is_none() {
                    rows.text(Rect::new(0.0, y, cw, 30.0), if s.rtp_enabled { "No one yet" } else { "Off" }, 13.0, 400, DIM, Align::Left);
                    y += 30.0 + ROW_GAP;
                }
                let at = undo.map(|f| f.index.min(peers.len()));
                for i in 0..=peers.len() {
                    if at == Some(i) {
                        let f = undo.unwrap();
                        let r = Rect::new(0.0, y, cw, OPT_H);
                        rows.bx(r, 9.0, FORGOT, Some(FORGOT_LINE));
                        rows.text(Rect::new(12.0, y, cw - 100.0, OPT_H), &format!("Forgot {}", f.peer.name), 15.0, 400, FG, Align::Left);
                        let ur = Rect::new(cw - 76.0, y + 2.0, 64.0, OPT_H - 4.0);
                        rows.text(ur, "Undo", 15.0, 600, if rows.is_pressed(&Hit::Undo) { FG } else { ACC }, Align::Center);
                        rows.hit(ur, Hit::Undo);
                        y += OPT_H + ROW_GAP;
                    }
                    if let Some(p) = peers.get(i) {
                        peer_row(&mut rows, Rect::new(0.0, y, cw, OPT_H), p);
                        y += OPT_H + ROW_GAP;
                    }
                }
            }
            rows.label(Rect::new(0.0, y, cw, 26.0), "Found on the network");
            y += 26.0;
            let found: Vec<_> = m.rtp.found.iter().filter(|f| !f.joined).collect();
            if found.is_empty() {
                let t = if !s.rtp_enabled { "Off" } else if m.rtp.advert.starts_with("not available") { "Browsing needs Windows 10 1809 or later" } else { "Looking…" };
                rows.text(Rect::new(0.0, y, cw, 30.0), t, 13.0, 400, DIM, Align::Left);
                y += 30.0 + ROW_GAP;
            }
            for f in found {
                let r = Rect::new(0.0, y, cw, OPT_H);
                rows.bx(r, 8.0, PANEL, Some(LINE));
                rows.text(Rect::new(12.0, y, cw - 140.0, OPT_H), &f.name, 15.0, 400, FG, Align::Left);
                let h = Hit::Connect(f.ip.clone(), f.port, f.name.clone());
                // a compact button; the whole right end of the row takes the tap
                let br = Rect::new(cw - 96.0, y + (OPT_H - 30.0) / 2.0, 86.0, 30.0);
                rows.button_in(br, Rect::new(cw - 112.0, y, 112.0, OPT_H), "Connect", h, true);
                y += OPT_H + ROW_GAP;
            }
            // an iPad or Mac on another VLAN: discovery can't see it, its address can
            let ar = Rect::new(0.0, y, cw, 44.0);
            rows.bx(ar, 8.0, if rows.is_pressed(&Hit::AddPeer) { PRESSED } else { PANEL }, Some(LINE));
            rows.text(Rect::new(12.0, y, cw - 48.0, 44.0), "Add by address (another VLAN)", 15.0, 400, FG, Align::Left);
            rows.text(Rect::new(cw - 24.0, y, 16.0, 44.0), "›", 15.0, 400, DIM, Align::Center);
            rows.hit(ar, Hit::AddPeer);
            y += 44.0 + ROW_GAP + 6.0;
            // a Mac finds it by itself, or takes one of this PC's addresses by hand
            let port = if m.rtp.open && m.rtp.port != 0 { m.rtp.port } else { s.rtp_port };
            let ips = match m.local_ips.as_slice() {
                [] => "this PC's address".to_string(),
                [one] => one.clone(),
                [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
            };
            let help = format!("Macs find \"{}\" in Audio MIDI Setup → MIDI Network Setup. By hand: {ips}, port {port}.", s.rtp_name);
            for l in fit::wrap(&help, cw, 13.0, 400, Font::Ui, 4) {
                rows.text(Rect::new(0.0, y, cw, 20.0), &l, 13.0, 400, DIM, Align::Left);
                y += 20.0;
            }
            y += 6.0;
        }
        Sheet::Channel => {
            title = "MIDI channel".into();
            let bw = (cw - 3.0 * 8.0) / 4.0;
            for c in 1..=16u8 {
                let (col, row) = ((c - 1) % 4, (c - 1) / 4);
                let r = Rect::new(col as f32 * (bw + 8.0), y + row as f32 * (OPT_H + 8.0), bw, OPT_H);
                grid_button(&mut rows, r, &c.to_string(), s.channel == c, Hit::Channel(c));
            }
            y += 4.0 * (OPT_H + 8.0);
            grid_button(&mut rows, Rect::new(0.0, y, cw, OPT_H), "Omni (any channel)", s.channel == 0, Hit::Channel(0));
            y += OPT_H + 8.0;
            rows.text(Rect::new(0.0, y, cw, 22.0), "Omni also reacts to a keyboard on the same port.", 13.0, 400, DIM, Align::Left);
            y += 28.0;
        }
        Sheet::Number(field, buf) => {
            let (t, cur, hint) = match field {
                NumberField::ScaleCc => ("Scale CC", s.scale_cc.to_string(), "0 to 119. Its value picks the scale, numbered as in the cue table."),
                NumberField::RtpPort => ("UDP port", s.rtp_port.to_string(), "1024 to 65534. The next port up is used too."),
                NumberField::Peer => ("Connect by address", "192.0.2.42".to_string(), "Port 5004 unless you add :port. Remembered and re-invited."),
            };
            let peer = *field == NumberField::Peer;
            title = t.into();
            done = if peer { "Connect" } else { "Set" };
            cancel = true;
            let shown = if buf.is_empty() { cur } else { buf.clone() };
            // an address is half typed most of the time: not a mistake
            let valid = buf.is_empty() || peer || number_command(*field, buf).is_some();
            let d = Rect::new(0.0, y, cw, 52.0);
            rows.bx(d, 8.0, PANEL, Some(if valid { LINE } else { WARN }));
            rows.text(d, &shown, 24.0, 700, if buf.is_empty() { DIM } else if valid { FG } else { WARN }, Align::Center);
            y += 52.0 + 8.0;
            let bw = (cw - 2.0 * 8.0) / 3.0;
            let keys: [(&str, Hit); 12] = [
                ("1", Hit::Digit(1)),
                ("2", Hit::Digit(2)),
                ("3", Hit::Digit(3)),
                ("4", Hit::Digit(4)),
                ("5", Hit::Digit(5)),
                ("6", Hit::Digit(6)),
                ("7", Hit::Digit(7)),
                ("8", Hit::Digit(8)),
                ("9", Hit::Digit(9)),
                if peer { (".", Hit::Dot) } else { ("", Hit::SheetList) },
                ("0", Hit::Digit(0)),
                ("⌫", Hit::Backspace),
            ];
            for (i, (k, h)) in keys.into_iter().enumerate() {
                if k.is_empty() {
                    continue;
                }
                let r = Rect::new((i % 3) as f32 * (bw + 8.0), y + (i / 3) as f32 * (OPT_H + 8.0), bw, OPT_H);
                grid_button(&mut rows, r, k, false, h);
            }
            y += 4.0 * (OPT_H + 8.0);
            if peer {
                grid_button(&mut rows, Rect::new(0.0, y, cw, OPT_H), ":  port", false, Hit::Colon);
                y += OPT_H + 8.0;
            }
            rows.text(Rect::new(0.0, y, cw, 22.0), hint, 13.0, 400, DIM, Align::Left);
            y += 28.0;
        }
        Sheet::Apply => {
            title = "Apply now".into();
            cancel = true;
            right = false;
            foot = Some(apply_label(m, v));
            let (now_k, now_s) = now_pick(m);
            rows.label(Rect::new(0.0, y, cw, 26.0), "Key");
            y += 26.0;
            let kw = (cw - 5.0 * 6.0) / 6.0;
            for pc in 0..12u8 {
                let r = Rect::new((pc % 6) as f32 * (kw + 6.0), y + (pc / 6) as f32 * (46.0 + 6.0), kw, 46.0);
                let h = Hit::PickKey(Some(pc));
                let on = v.pick_key == Some(pc);
                let black = matches!(pc, 1 | 3 | 6 | 8 | 10);
                let fill = if rows.is_pressed(&h) { PRESSED } else if on { ACCD } else if black { BLACK_KEY } else { PANEL };
                rows.bx(r, 9.0, fill, Some(if on { ACC } else { LINE }));
                let name = key_label(Some(pc));
                if now_k == Some(pc) {
                    rows.text(Rect::new(r.x, r.y + 4.0, r.w, 24.0), &name, 16.0, 700, FG, Align::Center);
                    rows.text(Rect::new(r.x, r.y + 27.0, r.w, 14.0), "now", 11.5, 600, if on { FG } else { ACC }, Align::Center);
                } else {
                    rows.text(r, &name, 16.0, 700, FG, Align::Center);
                }
                rows.hit(r, h);
            }
            y += 2.0 * 46.0 + 6.0 + 8.0;
            pick_button(&mut rows, Rect::new(0.0, y, cw, 44.0), "Keep each Tune's key", v.pick_key.is_none(), Hit::PickKey(None), Align::Center);
            y += 44.0 + 8.0;
            rows.label(Rect::new(0.0, y, cw, 26.0), "Scale");
            y += 26.0;
            let colw = (cw - 6.0) / 2.0;
            let cells: Vec<Option<u8>> = std::iter::once(None).chain((0..NUM_SCALES).map(Some)).collect();
            for (i, sc) in cells.iter().enumerate() {
                let r = Rect::new((i % 2) as f32 * (colw + 6.0), y + (i / 2) as f32 * (44.0 + 6.0), colw, 44.0);
                let h = Hit::PickScale(*sc);
                let on = v.pick_scale == *sc;
                let Some(n) = sc else {
                    pick_button(&mut rows, r, "Keep each Tune's scale", on, h, Align::Left);
                    continue;
                };
                let fill = if rows.is_pressed(&h) { PRESSED } else if on { ACCD } else { PANEL };
                rows.bx(r, 9.0, fill, Some(if on { ACC } else { LINE }));
                rows.text(Rect::new(r.x + 12.0, r.y, 22.0, r.h), &n.to_string(), 13.0, 400, if on { FG } else { DIM }, Align::Left);
                let name = scale_name(*n).unwrap_or("?");
                rows.text(Rect::new(r.x + 38.0, r.y, r.w - 46.0, r.h), name, 14.0, 400, FG, Align::Left);
                if now_s == Some(*n) {
                    let nx = r.x + 38.0 + fit::width(name, 14.0, 400, Font::Ui) + 6.0;
                    rows.text(Rect::new(nx, r.y, r.right() - nx - 4.0, r.h), "now", 11.5, 600, if on { FG } else { ACC }, Align::Left);
                }
                rows.hit(r, h);
            }
            y += cells.len().div_ceil(2) as f32 * (44.0 + 6.0) - 6.0;
        }
        Sheet::More => {
            title = "More".into();
            let r = Rect::new(0.0, y, cw, OPT_H);
            rows.bx(r, 9.0, if rows.is_pressed(&Hit::ScaleCcRow) { PRESSED } else { PANEL }, Some(LINE));
            rows.text(Rect::new(12.0, y + 5.0, cw - 110.0, 20.0), "Scale CC", 15.0, 400, FG, Align::Left);
            rows.text(Rect::new(12.0, y + 25.0, cw - 110.0, 17.0), "Its value picks the scale", 13.0, 400, DIM, Align::Left);
            rows.text(Rect::new(cw - 90.0, y, 76.0, OPT_H), &format!("{} ›", s.scale_cc), 14.0, 400, DIM, Align::Right);
            rows.hit(r, Hit::ScaleCcRow);
            y += OPT_H + ROW_GAP;

            // black keys: a ♯/♭ switch, said in words
            let seg_w = 160.0;
            let tw = cw - 12.0 - seg_w - 20.0;
            let sub = fit::wrap("How a cue's black key is named (A♯ or B♭) when the Tune's key doesn't decide", tw, 13.0, 400, Font::Ui, 3);
            let bk_h = (6.0 + 20.0 + sub.len() as f32 * 17.0 + 8.0).max(64.0);
            rows.bx(Rect::new(0.0, y, cw, bk_h), 9.0, PANEL, Some(LINE));
            rows.text(Rect::new(12.0, y + 6.0, tw, 20.0), "Black keys", 15.0, 400, FG, Align::Left);
            for (i, l) in sub.iter().enumerate() {
                rows.text(Rect::new(12.0, y + 26.0 + i as f32 * 17.0, tw, 17.0), l, 13.0, 400, DIM, Align::Left);
            }
            let seg = Rect::new(cw - 10.0 - seg_w, y + (bk_h - 44.0) / 2.0, seg_w, 44.0);
            rows.bx(seg, 9.0, PANEL2, Some(LINE));
            for (i, (label, which)) in [("♯ Sharps", Spelling::Sharp), ("♭ Flats", Spelling::Flat)].into_iter().enumerate() {
                let r = Rect::new(seg.x + i as f32 * seg_w / 2.0, seg.y, seg_w / 2.0, seg.h);
                let on = s.spelling == which;
                if on {
                    rows.bx(r.inset(2.0), 7.0, ACCD, None);
                }
                rows.text(r, label, 14.5, if on { 600 } else { 400 }, if on { FG } else { DIM }, Align::Center);
                rows.hit(r, Hit::Spelling(which));
            }
            y += bk_h + 8.0;

            // the cue table: what the tracks can send
            let ch = if s.channel == 0 { "any channel".to_string() } else { format!("channel {}", s.channel) };
            rows.label(Rect::new(0.0, y, cw, 26.0), &format!("Cues · {ch}"));
            y += 26.0;
            let scales = (0..NUM_SCALES).map(|n| format!("{n} {}", scale_name(n).unwrap_or("?"))).collect::<Vec<_>>().join(", ");
            let cues = [
                ("Note".to_string(), "its name is the key, any octave".to_string()),
                (format!("CC {}", s.scale_cc), format!("the scale: {scales}")),
                ("CC 23".to_string(), "64 to 127 bypasses all Tunes, 0 to 63 puts them back".to_string()),
                ("CC 24 / 25".to_string(), "bypass / put back the Tune on the channel the value names: CC 24 = 43 → Ch 43".to_string()),
            ];
            let (left_w, line_h) = (76.0, 19.0);
            let rw = cw - 28.0 - left_w - 12.0;
            let wrapped: Vec<Vec<String>> = cues.iter().map(|(_, t)| fit::wrap(t, rw, 13.5, 400, Font::Ui, 6)).collect();
            let table_h = 24.0 + wrapped.iter().map(|l| l.len() as f32 * line_h).sum::<f32>() + 5.0 * (cues.len() - 1) as f32;
            rows.bx(Rect::new(0.0, y, cw, table_h), 9.0, PANEL, Some(LINE));
            let mut ty = y + 12.0;
            for ((left, _), lines) in cues.iter().zip(&wrapped) {
                rows.text(Rect::new(14.0, ty, left_w, line_h), left, 13.5, 600, FG, Align::Left);
                for (i, l) in lines.iter().enumerate() {
                    rows.text(Rect::new(14.0 + left_w + 12.0, ty + i as f32 * line_h, rw, line_h), l, 13.5, 400, DIM, Align::Left);
                }
                ty += lines.len() as f32 * line_h + 5.0;
            }
            y += table_h + 8.0;

            if !m.controls_only {
                let r = Rect::new(0.0, y, cw, OPT_H);
                rows.bx(r, 9.0, if rows.is_pressed(&Hit::TempoCues) { PRESSED } else { PANEL }, Some(LINE));
                rows.text(Rect::new(12.0, y + 5.0, cw - 60.0, 20.0), "Tempo cues", 15.0, 400, FG, Align::Left);
                rows.text(Rect::new(12.0, y + 25.0, cw - 60.0, 17.0), "CC 21, CC 22, MIDI clock", 13.0, 400, DIM, Align::Left);
                rows.text(Rect::new(cw - 30.0, y, 16.0, OPT_H), "›", 15.0, 400, DIM, Align::Center);
                rows.hit(r, Hit::TempoCues);
                y += OPT_H + 10.0;
            }
            let storage = if m.controls_only { "settings saved on this computer" } else { "settings follow the show file" };
            rows.text(Rect::new(0.0, y, cw, 20.0), &format!("TuneSync {} · {storage}", m.version), 12.5, 400, DIM, Align::Center);
            y += 20.0 + 8.0;
        }
        Sheet::Tempo => {
            title = "Tempo".into();
            // the readout: what LV1 has, and what set it
            let (big, line, tone) = tempo_readout(m);
            let lines = fit::wrap(&line, cw - 28.0, 13.5, 400, Font::Ui, 2);
            let box_h = if lines.len() > 1 { 106.0 } else { 88.0 };
            let d = Rect::new(0.0, y, cw, box_h);
            // the design's readout: a fade from the top when a cue set it or a set failed
            let line_col = match tone {
                Tone::Set => {
                    rows.gradient(d, 10.0, Color::rgba(0x2b7d5930), Color::rgba(0x2b7d5910), SHEET, true, Some(ACCD));
                    META
                }
                Tone::Warn => {
                    rows.gradient(d, 10.0, Color::rgba(0xe3a33c2a), Color::rgba(0xe3a33c0c), SHEET, true, Some(WARN));
                    WARN
                }
                Tone::Plain | Tone::Unread => {
                    rows.bx(d, 10.0, PANEL, Some(LINE));
                    DIM
                }
            };
            rows.text(Rect::new(0.0, y + 10.0, cw, 16.0), "HOST TEMPO", 12.0, 400, DIM, Align::Center);
            rows.text(Rect::new(0.0, y + 25.0, cw, 36.0), &big, 30.0, 700, if tone == Tone::Unread { DIM } else { FG }, Align::Center);
            for (i, l) in lines.iter().enumerate() {
                rows.text(Rect::new(14.0, y + 62.0 + i as f32 * 19.0, cw - 28.0, 19.0), l, 13.5, 400, line_col, Align::Center);
            }
            y += box_h + 10.0;
            let ch = if s.channel == 0 { "any channel".to_string() } else { format!("channel {}", s.channel) };
            rows.label(Rect::new(0.0, y, cw, 26.0), &format!("Set it from the tracks · {ch}"));
            y += 26.0;
            // the three ways a track sets it; a CC that is the Scale CC sets none
            let cues = [
                (format!("CC {TEMPO_CC}"), Some(TEMPO_CC), "The value is the BPM", "40 to 127", "56 → 56 BPM"),
                (format!("CC {TEMPO_HIGH_CC}"), Some(TEMPO_HIGH_CC), "100 + the value", "0 to 127, so 100 to 227 BPM", "28 → 128 BPM"),
                ("MIDI clock".to_string(), None, "Followed while it plays", "any channel, any source", ""),
            ];
            for (left, cc, what, sub, example) in cues {
                let clash = cc == Some(s.scale_cc);
                let r = Rect::new(0.0, y, cw, 52.0);
                rows.bx(r, 9.0, PANEL, Some(if clash { WARN } else { LINE }));
                rows.text(Rect::new(14.0, y, 96.0, 52.0), &left, 15.0, 600, FG, Align::Left);
                let (what, sub, example) = if clash { ("Not a tempo cue", "it is the Scale CC (More…)", "") } else { (what, sub, example) };
                let tw = cw - 14.0 - 96.0 - 12.0 - if example.is_empty() { 0.0 } else { 104.0 };
                rows.text(Rect::new(110.0, y + 7.0, tw, 20.0), what, 15.0, 400, FG, Align::Left);
                rows.text(Rect::new(110.0, y + 27.0, tw, 17.0), sub, 13.0, 400, if clash { WARN } else { DIM }, Align::Left);
                if !example.is_empty() {
                    rows.text(Rect::new(cw - 12.0 - 100.0, y, 100.0, 52.0), example, 14.0, 400, DIM, Align::Right);
                }
                y += 52.0 + ROW_GAP;
            }
            y += 4.0;
            let help = format!(
                "Use a value of 40 or higher for CC {TEMPO_CC} to set the tempo. A tempo CC holds until the clock's tempo changes. Plug-ins synced to the host follow this tempo."
            );
            for l in fit::wrap(&help, cw, 13.0, 400, Font::Ui, 5) {
                rows.text(Rect::new(0.0, y, cw, 20.0), &l, 13.0, 400, DIM, Align::Left);
                y += 20.0;
            }
            y += 8.0;
        }
        Sheet::Log => {
            title = "Log".into();
            rows.button(Rect::new(0.0, y, 100.0, BTN_H), "Copy", Hit::CopyLog, false);
            rows.button(Rect::new(110.0, y, 100.0, BTN_H), "Clear", Hit::ClearLog, false);
            y += BTN_H + 10.0;
            for l in m.log.iter().rev() {
                let lines = fit::wrap(&l.text, cw - LOG_STAMP_W, LOG_SIZE, 400, Font::Mono, 6);
                log_entry(&mut rows, Rect::new(0.0, y, cw, LOG_LINE), l, &lines);
                y += lines.len().max(1) as f32 * LOG_LINE + 2.0;
            }
            if m.log.is_empty() {
                rows.text(Rect::new(0.0, y, cw, 22.0), "Empty", 13.0, 400, DIM, Align::Left);
                y += 22.0;
            }
            y += 8.0;
        }
    }
    let content_h = y;

    // The panel: as tall as its rows, at most the window less 40 DIP; the rows scroll.
    // Pulled down by a finger, it comes down with it and the scrim fades.
    let head = 10.0 + 5.0 + 10.0 + 30.0 + 10.0;
    // a pinned button: 8 DIP, a rule, 8 DIP, the 52 DIP button
    let foot_h = if foot.is_some() { 8.0 + 1.0 + 8.0 + 52.0 } else { 0.0 };
    let max_body = (h - 40.0 - head - foot_h - 14.0).max(OPT_H);
    let body_h = content_h.min(max_body);
    let panel_h = head + body_h + foot_h + 14.0;
    let top = h - panel_h + pull;
    let fade = (1.0 - pull / panel_h).clamp(0.0, 1.0);
    b.bx(Rect::new(0.0, 0.0, w, h), 0.0, SCRIM.with_alpha((SCRIM.a() as f32 * fade) as u8), None);
    b.hit(Rect::new(0.0, 0.0, w, h), Hit::Scrim);
    let panel = Rect::new(0.0, top, w, panel_h);
    b.bx(panel, 14.0, SHEET, Some(LINE));
    b.bx(Rect::new(0.0, top + panel_h - 14.0, w, 14.0), 0.0, SHEET, None); // square bottom corners
    b.hit(panel, Hit::SheetList); // taps on the panel's empty parts do nothing
    b.hit(Rect::new(0.0, top, w, head), Hit::SheetGrab); // the grab bar and title pull it down
    b.bx(Rect::new(w / 2.0 - 22.0, top + 10.0, 44.0, 5.0), 2.5, GRAB, None);
    let hy = top + 25.0;
    if cancel {
        let cr = Rect::new(PAD, hy - 7.0, 90.0, 44.0);
        b.text(cr, "Cancel", 15.0, 400, FG, Align::Left);
        b.hit(cr, Hit::Cancel);
        b.text(Rect::new(PAD + 90.0, hy, cw - 180.0, 30.0), &title, 17.0, 700, FG, Align::Center);
    } else {
        b.text(Rect::new(PAD, hy, cw - 100.0, 30.0), &title, 17.0, 700, FG, Align::Left);
    }
    if right {
        let dr = Rect::new(w - PAD - 90.0, hy - 7.0, 90.0, 44.0);
        b.text(dr, done, 15.0, 400, ACC, Align::Right);
        b.hit(dr, Hit::Done);
    }
    if let Some((label, on)) = &foot {
        let fy = top + head + body_h + 8.0;
        b.bx(Rect::new(PAD, fy, cw, 1.0), 0.0, LINE, None);
        let br = Rect::new(PAD, fy + 9.0, cw, 52.0);
        if *on {
            let pressed = b.is_pressed(&Hit::ApplyNow);
            b.bx(br, 9.0, if pressed { ACC } else { ACCD }, Some(ACC));
            b.text(br, label, 16.0, 600, FG, Align::Center);
            b.hit(br, Hit::ApplyNow);
        } else {
            b.bx(br, 9.0, PANEL2, Some(LINE));
            b.text(br, label, 16.0, 500, DIM, Align::Center);
        }
    }

    let body = Rect::new(PAD, top + head, cw, body_h);
    b.f.sheet_max = (content_h - body_h).max(0.0);
    let scroll = v.sheet_scroll.clamp(0.0, b.f.sheet_max);
    b.f.items.push(Item::Clip { r: body });
    b.hit(body, Hit::SheetList);
    let dx = body.x;
    let dy = body.y - scroll;
    b.f.animating |= rows.f.animating;
    for it in rows.f.items {
        b.f.items.push(shift(it, dx, dy));
    }
    if b.f.sheet_max > 0.0 {
        // there is more: a thumb at the right edge, and the last rows fade out
        let th = (body_h * body_h / content_h).max(24.0);
        let ty = body.y + (body_h - th) * (scroll / b.f.sheet_max);
        b.bx(Rect::new(w - 8.0, ty, 4.0, th), 2.0, GRAB, None);
        if scroll < b.f.sheet_max {
            for (i, a) in [0x40u8, 0x80, 0xb0, 0xe0].into_iter().enumerate() {
                b.bx(Rect::new(body.x, body.bottom() - 40.0 + i as f32 * 10.0, body.w, 10.0), 0.0, SHEET.with_alpha(a), None);
            }
        }
    }
    b.f.items.push(Item::Unclip);
    // only the visible part of a row takes taps: never under the pinned header or button
    for (r, h) in rows.f.hits {
        if let Some(r) = Rect::new(r.x + dx, r.y + dy, r.w, r.h).intersect(&body) {
            b.hit(r, h);
        }
    }
    if let Some((r, t)) = rows.f.edit {
        let r = Rect::new(r.x + dx, r.y + dy, r.w, r.h);
        if r.y >= body.y && r.bottom() <= body.bottom() {
            b.f.edit = Some((r, t));
        }
    }
}

/// An RTP-MIDI peer: its dot, its name over its address, its state, and ✕ to forget one
/// we invited.
fn peer_row(rows: &mut B, r: Rect, p: &PeerRow) {
    let (cw, y) = (r.w, r.y);
    rows.bx(r, 9.0, PANEL, Some(LINE));
    rows.peer_dot(16.5, y + OPT_H / 2.0, p.connected, p.midi_at_ms);
    // the name over its address (an IPv6 one is long), the state at the right
    let right = if p.invited { cw - 60.0 } else { cw - 12.0 };
    let state_w = 132.0;
    let left_w = right - state_w - 8.0 - 30.0;
    rows.text(Rect::new(30.0, y + 5.0, left_w, 22.0), &p.name, 15.0, 400, FG, Align::Left);
    rows.text(Rect::new(30.0, y + 26.0, left_w, 17.0), &p.ip, 13.0, 400, DIM, Align::Left);
    let state = if p.rtt.is_empty() { p.status.clone() } else { format!("{} · {}", p.status, p.rtt) };
    rows.text(Rect::new(right - state_w, y, state_w, OPT_H), &state, 14.0, 400, DIM, Align::Right);
    if p.invited {
        let xr = Rect::new(cw - 52.0, y + 2.0, 48.0, OPT_H - 4.0);
        rows.text(xr, "✕", 17.0, 400, if rows.is_pressed(&Hit::Forget(p.ip.clone(), p.port)) { FG } else { DIM }, Align::Center);
        rows.hit(xr, Hit::Forget(p.ip.clone(), p.port));
    }
}

/// A choice in the Apply sheet (the Keep options): 14 DIP text, green when chosen.
fn pick_button(b: &mut B, r: Rect, t: &str, on: bool, h: Hit, align: Align) {
    let fill = if b.is_pressed(&h) { PRESSED } else if on { ACCD } else { PANEL };
    b.bx(r, 9.0, fill, Some(if on { ACC } else { LINE }));
    let tr = if align == Align::Left { Rect::new(r.x + 12.0, r.y, r.w - 16.0, r.h) } else { r };
    b.text(tr, t, 14.0, if on { 600 } else { 400 }, FG, align);
    b.hit(r, h);
}

fn grid_button(b: &mut B, r: Rect, t: &str, on: bool, h: Hit) {
    let fill = if b.is_pressed(&h) { PRESSED } else if on { ACCD } else { PANEL };
    b.bx(r, 8.0, fill, Some(if on { ACC } else { LINE }));
    b.text(r, t, 16.0, 600, FG, Align::Center);
    b.hit(r, h);
}

fn shift(it: Item, dx: f32, dy: f32) -> Item {
    let mv = |r: Rect| Rect::new(r.x + dx, r.y + dy, r.w, r.h);
    match it {
        Item::Box { r, radius, fill, stroke } => Item::Box { r: mv(r), radius, fill, stroke },
        Item::Text { r, text, size, weight, color, align, font } => Item::Text { r: mv(r), text, size, weight, color, align, font },
        Item::Dot { cx, cy, radius, color, glow } => Item::Dot { cx: cx + dx, cy: cy + dy, radius, color, glow },
        Item::Ring { cx, cy, radius, width, color } => Item::Ring { cx: cx + dx, cy: cy + dy, radius, width, color },
        Item::Clip { r } => Item::Clip { r: mv(r) },
        Item::Unclip => Item::Unclip,
    }
}
