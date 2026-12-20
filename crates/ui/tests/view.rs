//! Taps and drags through the view model, the way a finger would.
use tunesync::settings::Settings;
use tunesync::tune::Spelling;
use tunesync_ui::draw::{fit, Font, Item, Rect};
use tunesync_ui::model::*;
use tunesync_ui::view::*;

fn model() -> Model {
    Model {
        settings: Settings { midi_port: "A".into(), ..Default::default() },
        midi_ports: vec!["A".into(), "B".into()],
        midi_open: "A".into(),
        tunes: (0..12).map(|i| TuneRow { label: format!("Ch {}", i + 1), key: "A".into(), scale: "Major".into(), receive: true, ok: true, pc: Some(9), scale_no: Some(2), ..Default::default() }).collect(),
        rtp: RtpModel {
            open: true,
            found: vec![FoundRow { name: "Studio".into(), ip: "10.0.0.7".into(), port: 5004, joined: false }],
            peers: vec![PeerRow { name: "Main".into(), ip: "10.0.0.5".into(), port: 5004, status: "now".into(), rtt: "4 ms".into(), connected: true, invited: true, midi_at_ms: 0 }],
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Taps the first region showing `h`.
fn tap(v: &mut View, m: &Model, h: &Hit) -> Vec<Command> {
    let f = layout(m, v, WIDTH, DEFAULT_HEIGHT);
    let (r, _) = f.hits.iter().rev().find(|(_, x)| x == h).unwrap_or_else(|| panic!("{h:?} is not on screen"));
    // the scrim is the whole window under the sheet: tap its top
    let (x, y) = if *h == Hit::Scrim { (r.x + 10.0, r.y + 10.0) } else { (r.x + r.w / 2.0, r.y + r.h / 2.0) };
    v.pointer_down(&f, x, y);
    let f = layout(m, v, WIDTH, DEFAULT_HEIGHT);
    v.pointer_up(&f, x, y, m)
}

#[test]
fn every_target_is_big_enough() {
    let m = model();
    let mut v = View::new();
    let check = |v: &View| {
        let f = layout(&m, v, WIDTH, DEFAULT_HEIGHT);
        let lists: Vec<Rect> = f.hits.iter().filter(|(_, h)| *h == Hit::SheetList).map(|(r, _)| *r).collect();
        for (r, h) in &f.hits {
            if matches!(h, Hit::Scrim | Hit::SheetList | Hit::TunesList | Hit::SheetGrab) {
                continue;
            }
            // a row the scrolling rows' edge cuts: only its visible part takes taps
            if lists.iter().any(|l| r.y == l.y || r.bottom() == l.bottom()) {
                continue;
            }
            assert!(r.h >= 44.0 && r.w >= 44.0, "{h:?} is {}x{}", r.w, r.h);
        }
    };
    check(&v);
    for s in [
        Sheet::MidiIn,
        Sheet::Rtp,
        Sheet::Channel,
        Sheet::Apply,
        Sheet::More,
        Sheet::Tempo,
        Sheet::Log,
        Sheet::Number(NumberField::ScaleCc, String::new()),
        Sheet::Number(NumberField::Peer, String::new()),
    ] {
        v.sheet = Some(s);
        check(&v);
    }
}

#[test]
fn settings_through_sheets() {
    let m = model();
    let mut v = View::new();
    assert!(tap(&mut v, &m, &Hit::MidiTile).is_empty());
    assert_eq!(v.sheet, Some(Sheet::MidiIn));
    assert_eq!(tap(&mut v, &m, &Hit::MidiPort("B".into())), vec![Command::SetMidiPort("B".into())]);
    assert_eq!(v.sheet, None, "choosing closes the sheet");

    tap(&mut v, &m, &Hit::ChannelTile);
    assert_eq!(tap(&mut v, &m, &Hit::Channel(0)), vec![Command::SetChannel(0)], "Omni");

    assert_eq!(tap(&mut v, &m, &Hit::Rescan), vec![Command::Rescan]);
}

#[test]
fn rtp_sheet() {
    let m = model();
    let mut v = View::new();
    tap(&mut v, &m, &Hit::RtpTile);
    assert_eq!(tap(&mut v, &m, &Hit::RtpSwitch), vec![Command::SetRtpEnabled(true)]);
    assert_eq!(
        tap(&mut v, &m, &Hit::Connect("10.0.0.7".into(), 5004, "Studio".into())),
        vec![Command::Connect { ip: "10.0.0.7".into(), port: 5004, name: "Studio".into() }]
    );
    assert_eq!(tap(&mut v, &m, &Hit::Forget("10.0.0.5".into(), 5004)), vec![Command::Forget { ip: "10.0.0.5".into(), port: 5004 }]);
    assert!(layout(&m, &v, WIDTH, DEFAULT_HEIGHT).edit.is_some(), "the session name field is placed");
    tap(&mut v, &m, &Hit::RtpPortField);
    for d in [5, 1, 0, 4] {
        tap(&mut v, &m, &Hit::Digit(d));
    }
    assert_eq!(tap(&mut v, &m, &Hit::Done), vec![Command::SetRtpPort(5104)]);
    assert_eq!(v.sheet, Some(Sheet::Rtp), "back to the RTP sheet");
    tap(&mut v, &m, &Hit::RtpPortField);
    tap(&mut v, &m, &Hit::Digit(6));
    assert!(tap(&mut v, &m, &Hit::Cancel).is_empty(), "Cancel sets nothing");
    assert_eq!(v.sheet, Some(Sheet::Rtp), "and goes back to the RTP sheet");
    assert!(v.back() && v.sheet.is_none(), "Escape closes the sheet");
}

/// Types `keys` on the open keypad: digits, '.' and ':'.
fn typed(v: &mut View, m: &Model, keys: &str) {
    for k in keys.chars() {
        let h = match k {
            '.' => Hit::Dot,
            ':' => Hit::Colon,
            d => Hit::Digit(d.to_digit(10).unwrap() as u8),
        };
        tap(v, m, &h);
    }
}

/// An iPad or Mac on another VLAN is not found by discovery: its address typed in, then
/// invited (and remembered) like a found one.
#[test]
fn connect_by_address() {
    let m = model();
    let mut v = View::new();
    tap(&mut v, &m, &Hit::RtpTile);
    tap(&mut v, &m, &Hit::AddPeer);
    assert_eq!(v.sheet, Some(Sheet::Number(NumberField::Peer, String::new())));
    typed(&mut v, &m, "192.0.2.42");
    assert_eq!(tap(&mut v, &m, &Hit::Done), vec![Command::Connect { ip: "192.0.2.42".into(), port: 5004, name: String::new() }], "5004 when no port is typed");
    assert_eq!(v.sheet, Some(Sheet::Rtp), "back to the RTP sheet, where it shows up inviting");

    tap(&mut v, &m, &Hit::AddPeer);
    typed(&mut v, &m, "192.0.2.47:5006");
    assert_eq!(tap(&mut v, &m, &Hit::Done), vec![Command::Connect { ip: "192.0.2.47".into(), port: 5006, name: String::new() }]);

    // Not an address yet: nothing is sent and what was typed stays.
    tap(&mut v, &m, &Hit::AddPeer);
    typed(&mut v, &m, "192.0.2");
    assert!(tap(&mut v, &m, &Hit::Done).is_empty());
    assert_eq!(v.sheet, Some(Sheet::Number(NumberField::Peer, "192.0.2".into())));
    // Keys that can't lead to an address are not taken.
    typed(&mut v, &m, "..:5.:.:7.");
    assert_eq!(v.sheet, Some(Sheet::Number(NumberField::Peer, "192.0.2.5:7".into())), "one dot at a time, three in all, then one colon");

    assert_eq!(number_command(NumberField::Peer, "300.1.1.1"), None);
    assert_eq!(number_command(NumberField::Peer, "192.0.2.1:0"), None);
    assert_eq!(number_command(NumberField::Peer, "192.0.2.1:65535"), None, "its data port is the next one up");
    assert_eq!(number_command(NumberField::Peer, "192.0.2.1:65534"), Some(Command::Connect { ip: "192.0.2.1".into(), port: 65534, name: String::new() }));

    v.sheet = Some(Sheet::Number(NumberField::ScaleCc, String::new()));
    let f = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    assert!(!f.hits.iter().any(|(_, h)| matches!(h, Hit::Dot | Hit::Colon)), "a number keypad has no dot or colon");
}

/// A connected peer's dot breathes while the RTP sheet shows it, and MIDI from it sends
/// a ripple out; nothing moves (no frame timer) otherwise.
#[test]
fn a_connected_dot_moves() {
    use tunesync_ui::draw::Item;
    let mut m = model();
    let mut v = View::new();
    let rings = |f: &Frame| f.items.iter().filter(|i| matches!(i, Item::Ring { .. })).count();
    v.now_ms = 10_000;
    assert!(!layout(&m, &v, WIDTH, DEFAULT_HEIGHT).animating, "the page alone is still");
    v.sheet = Some(Sheet::Rtp);
    let f = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    assert!(f.animating && rings(&f) == 0, "connected: breathing, no ripple without MIDI");
    let halo = |f: &Frame| f.items.iter().find_map(|i| match i { Item::Dot { radius, color, glow: false, .. } if color.a() < 0xff => Some(*radius), _ => None });
    let a = halo(&f);
    v.now_ms += 1200;
    assert_ne!(halo(&layout(&m, &v, WIDTH, DEFAULT_HEIGHT)), a, "the halo changes over time");

    m.rtp.peers[0].midi_at_ms = v.now_ms - 100;
    assert_eq!(rings(&layout(&m, &v, WIDTH, DEFAULT_HEIGHT)), 1, "MIDI just arrived: a ripple");
    v.now_ms += 2000;
    assert_eq!(rings(&layout(&m, &v, WIDTH, DEFAULT_HEIGHT)), 0, "the ripple is over");

    m.rtp.peers[0].connected = false;
    assert!(!layout(&m, &v, WIDTH, DEFAULT_HEIGHT).animating, "a waiting peer's dot is still");
    m.rtp.peers[0].connected = true;
    v.now_ms = 0;
    assert!(!layout(&m, &v, WIDTH, DEFAULT_HEIGHT).animating, "no clock (previews): still");
}

#[test]
fn the_tunes_list_scrolls_and_a_drag_is_not_a_tap() {
    let m = model();
    let mut v = View::new();
    let f = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    let (r, _) = f.hits.iter().find(|(_, h)| *h == Hit::TunesList).unwrap().clone();
    let (x, y) = (r.x + 50.0, r.y + r.h - 10.0);
    v.pointer_down(&f, x, y);
    v.pointer_move(x, y - 120.0);
    let f2 = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    assert!(v.pointer_up(&f2, x, y - 120.0, &m).is_empty());
    assert!((v.tunes_scroll - 120.0).abs() < 0.5, "scrolled {}", v.tunes_scroll);
    // wheel, clamped at the end
    v.wheel(&f2, x, y - 60.0, 10_000.0);
    let content = 12.0 * 52.0 - 6.0;
    assert!((v.tunes_scroll - (content - r.h)).abs() < 0.5, "clamped at {}", v.tunes_scroll);

    // a press on a sheet row that moves becomes a scroll, not a choice
    v.sheet = Some(Sheet::Log);
    let mut m2 = m.clone();
    m2.log = (0..80).map(|i| tunesync::log::LogLine { stamp: "x".into(), level: tunesync::log::Level::Info, text: format!("line {i}") }).collect();
    let f = layout(&m2, &v, WIDTH, DEFAULT_HEIGHT);
    let (r, _) = f.hits.iter().rev().find(|(_, h)| *h == Hit::CopyLog).unwrap().clone();
    v.pointer_down(&f, r.x + 10.0, r.y + 10.0);
    v.pointer_move(r.x + 10.0, r.y - 40.0);
    let f2 = layout(&m2, &v, WIDTH, DEFAULT_HEIGHT);
    assert!(v.pointer_up(&f2, r.x + 10.0, r.y - 40.0, &m2).is_empty(), "no Copy after a drag");
}

#[test]
fn a_sheet_blocks_the_page() {
    let m = model();
    let mut v = View::new();
    v.sheet = Some(Sheet::Channel);
    let f = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    assert!(!f.hits.iter().any(|(_, h)| *h == Hit::ApplyNowOpen), "nothing under a sheet is tappable");
    assert!(tap(&mut v, &m, &Hit::Scrim).is_empty() && v.sheet.is_none(), "tapping the scrim closes it");
}

#[test]
fn small_window_still_fits() {
    let mut m = model();
    m.log = vec![log("21:04:12", "RTP Playback-Mac CC 20 = 3 (Natural Minor) ch 16")];
    let v = View::new();
    let f = layout(&m, &v, WIDTH, MIN_HEIGHT);
    let more = f.hits.iter().find(|(_, h)| *h == Hit::MoreRow).expect("More… is on the page").0;
    assert!(more.bottom() <= MIN_HEIGHT, "More… is on screen at the minimum height: {more:?}");
    assert!(f.hits.iter().any(|(_, h)| *h == Hit::Rescan), "the Tunes header is on screen");
    let list = f.hits.iter().find(|(_, h)| *h == Hit::TunesList).unwrap().0;
    assert!(list.h >= 46.0, "at least one Tune row: {list:?}");
    assert!(texts(&f).iter().any(|t| t.contains("CC 20 = 3")), "at least one log line");
}

const SUMMARY: &str = "A Natural Minor: set 3 (Ch 43 Vox 1, Ch 44 Vox 2, Ch 45 BV 1), skipped 1 locked (Ch 46 BV 2)";

fn log(stamp: &str, text: &str) -> tunesync::log::LogLine {
    tunesync::log::LogLine { stamp: stamp.into(), level: tunesync::log::Level::Ok, text: text.into() }
}

/// The text items with their boxes and sizes.
fn text_items(f: &Frame) -> Vec<(Rect, String, f32, Font)> {
    f.items.iter().filter_map(|i| if let Item::Text { r, text, size, font, .. } = i { Some((*r, text.clone(), *size, *font)) } else { None }).collect()
}

fn y_of(f: &Frame, needle: &str) -> f32 {
    text_items(f).iter().find(|(_, t, _, _)| t.starts_with(needle)).unwrap_or_else(|| panic!("{needle:?} is not on the page: {:?}", texts(f))).0.y
}

/// The page from the top: the inputs, the last change, the Tunes, the log, More….
#[test]
fn page_order() {
    let m = model();
    let f = layout(&m, &View::new(), WIDTH, DEFAULT_HEIGHT);
    let ys: Vec<f32> = ["MIDI IN", "LAST CHANGE", "TUNES · 12", "LOG", "More…"].iter().map(|n| y_of(&f, n)).collect();
    assert!(ys.windows(2).all(|p| p[0] < p[1]), "{ys:?}");
    for same_row in ["RTP-MIDI", "CHANNEL"] {
        assert_eq!(y_of(&f, same_row), ys[0], "{same_row} beside MIDI in");
    }
    let page = texts(&f);
    for gone in ["KEY", "SCALE", "SPELLING", "SCALE CC", "Apply now"] {
        assert!(!page.iter().any(|t| t == gone), "{gone:?} left the page: {page:?}");
    }
    assert!(page.iter().any(|t| t == "Apply now…"), "Apply now… opens a sheet: {page:?}");
    assert!(page.iter().any(|t| t.starts_with("Scale CC 20 · ♯ sharps")), "More… says what it holds: {page:?}");
}

#[test]
fn long_port_keeps_its_end() {
    let mut m = model();
    let long = "MIDISPORT 4x4 Anniversary Edition In A";
    m.settings.midi_port = long.into();
    m.midi_open = long.into();
    m.midi_ports = vec![long.into()];
    let f = layout(&m, &View::new(), WIDTH, DEFAULT_HEIGHT);
    let (r, t, size, font) = text_items(&f).into_iter().find(|(_, t, _, _)| t.starts_with("MIDISPORT")).unwrap();
    assert!(t.ends_with("…In A"), "{t}");
    assert!(fit::width(&t, size, 400, font) <= r.w, "{t} in {r:?}");
}

#[test]
fn apply_now_greyed_without_tunes() {
    let mut m = model();
    m.tunes.clear();
    let f = layout(&m, &View::new(), WIDTH, DEFAULT_HEIGHT);
    assert!(!f.hits.iter().any(|(_, h)| *h == Hit::ApplyNowOpen), "nothing to apply to");
    assert!(texts(&f).iter().any(|t| t == "Apply now…"), "still shown, greyed");
}

#[test]
fn hero_states() {
    let mut m = model();
    let v = View::new();
    let all = |m: &Model| texts(&layout(m, &v, WIDTH, DEFAULT_HEIGHT)).join(" ");
    assert!(all(&m).contains("No change yet"));
    assert!(all(&m).contains("Waiting for a cue on channel 16 · 12 Tunes found"), "{}", all(&m));
    m.settings.channel = 0;
    assert!(all(&m).contains("Waiting for a cue on any channel"), "{}", all(&m));

    m.last = Some(LastChange { label: "A Natural Minor".into(), stamp: "21:04:12".into(), source: "RTP Playback-Mac".into(), brief: "set 3, 1 locked".into(), problem: false });
    let p = all(&m);
    assert!(p.contains("LAST CHANGE · 21:04:12") && p.contains("A Natural Minor"), "{p}");
    assert!(p.contains("set 3 Tunes · 1 locked · from RTP Playback-Mac"), "{p}");

    m.lv1_problem = Some("The host did not answer the last 3 calls. Restart the app to reconnect. ".repeat(3));
    let f = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    assert!(texts(&f).iter().any(|t| t == "Host stopped responding"));
    let top = y_of(&f, "LAST CHANGE");
    let bottom = y_of(&f, "TUNES");
    let meta: Vec<_> = text_items(&f).into_iter().filter(|(r, _, size, _)| *size == 13.5 && r.y > top && r.y < bottom && r.x < 300.0).collect();
    assert!(!meta.is_empty() && meta.len() <= 2, "{meta:?}");
    for (r, t, size, font) in &meta {
        assert!(fit::width(t, *size, 400, *font) <= r.w, "{t}");
    }
}

#[test]
fn log_wraps_not_cuts() {
    let mut m = model();
    m.log = vec![log("21:04:12", SUMMARY)];
    let f = layout(&m, &View::new(), WIDTH, DEFAULT_HEIGHT);
    let lines: Vec<_> = text_items(&f).into_iter().filter(|(_, t, _, font)| *font == Font::Mono && t != "21:04:12").collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines.iter().map(|l| l.1.as_str()).collect::<Vec<_>>().join(" "), SUMMARY);
    for (r, t, size, font) in &lines {
        assert!(r.right() <= WIDTH && fit::width(t, *size, 400, *font) <= r.w, "{t} in {r:?}");
    }
}

fn texts(f: &Frame) -> Vec<String> {
    f.items.iter().filter_map(|i| if let tunesync_ui::draw::Item::Text { text, .. } = i { Some(text.clone()) } else { None }).collect()
}

/// LV1's tempo sits beside the banner; its sheet says how the tracks set it.
#[test]
fn tempo_tile_and_sheet() {
    let mut m = model();
    let mut v = View::new();
    let page = texts(&layout(&m, &v, WIDTH, DEFAULT_HEIGHT));
    assert!(page.contains(&"—".to_string()), "LV1's tempo not read yet: {page:?}");

    m.tempo = TempoModel { bpm: "128".into(), stamp: "21:04:12".into(), source: "RTP iPad".into(), cue: "CC 22 = 28".into(), requested: "128".into(), ..Default::default() };
    let page = texts(&layout(&m, &v, WIDTH, DEFAULT_HEIGHT));
    assert!(page.contains(&"128 BPM".to_string()), "a whole tempo at one size, as the design: {page:?}");
    assert!(tap(&mut v, &m, &Hit::TempoTile).is_empty(), "the sheet only shows");
    assert_eq!(v.sheet, Some(Sheet::Tempo));
    let sheet = texts(&layout(&m, &v, WIDTH, DEFAULT_HEIGHT));
    for t in [
        "HOST TEMPO",
        "set 21:04:12 by CC 22 = 28 · RTP iPad",
        "CC 21",
        "The value is the BPM",
        "40 to 127",
        "56 → 56 BPM",
        "100 + the value",
        "0 to 127, so 100 to 227 BPM",
        "28 → 128 BPM",
        "MIDI clock",
        "Followed while it plays",
        "any channel, any source",
    ] {
        assert!(sheet.iter().any(|s| s == t), "{t:?} missing: {sheet:?}");
    }
    let help = sheet.join(" ");
    assert!(help.contains("Use a value of 40 or higher for CC 21 to set the tempo."), "{help}");
    assert!(tap(&mut v, &m, &Hit::Done).is_empty());
    assert_eq!(v.sheet, None);

    // the Scale CC on 21 takes it from the tempo
    m.settings.scale_cc = 21;
    v.sheet = Some(Sheet::Tempo);
    let sheet = texts(&layout(&m, &v, WIDTH, DEFAULT_HEIGHT));
    assert_eq!(sheet.iter().filter(|s| *s == "Not a tempo cue").count(), 1, "{sheet:?}");
    assert!(sheet.iter().any(|s| s == "it is the Scale CC (More…)"), "{sheet:?}");
    assert!(!sheet.iter().any(|s| s == "56 → 56 BPM"), "no example for a CC that sets no tempo");
    assert!(sheet.iter().any(|s| s == "28 → 128 BPM"), "CC 22 still sets it");

    m.settings.channel = 0;
    assert!(texts(&layout(&m, &v, WIDTH, DEFAULT_HEIGHT)).iter().any(|s| s == "SET IT FROM THE TRACKS · ANY CHANNEL"));
}

/// The readout says what set the tempo, or why it isn't what was asked for.
#[test]
fn tempo_readout_states() {
    let mut m = model();
    let r = |m: &Model| {
        let (a, b, t) = tempo_readout(m);
        (a, b, t)
    };
    assert_eq!(r(&m), ("—".into(), "Tempo unavailable".into(), Tone::Unread));
    m.tempo.bpm = "92".into();
    assert_eq!(r(&m), ("92 BPM".into(), "Host tempo. No cue received yet.".into(), Tone::Plain));
    m.tempo = TempoModel { bpm: "128".into(), stamp: "21:04:12".into(), source: "RTP Playback-Mac".into(), cue: "CC 22 = 28".into(), requested: "128".into(), ..Default::default() };
    assert_eq!(r(&m), ("128 BPM".into(), "set 21:04:12 by CC 22 = 28 · RTP Playback-Mac".into(), Tone::Set));
    m.tempo = TempoModel { bpm: "121.4".into(), stamp: "21:05:00".into(), source: "MIDI MIDISPORT 2x2 In A".into(), clock: true, requested: "121.4".into(), ..Default::default() };
    assert_eq!(r(&m), ("121.4 BPM".into(), "following MIDI clock from MIDISPORT 2x2 In A".into(), Tone::Set));
    m.tempo = TempoModel { bpm: "128".into(), stamp: "21:06:40".into(), source: "RTP Playback-Mac".into(), cue: "CC 22 = 32".into(), requested: "132".into(), problem: true, ..Default::default() };
    assert_eq!(r(&m), ("128 BPM".into(), "132 BPM (CC 22 = 32) at 21:06:40 didn't land".into(), Tone::Warn));
    m.lv1_problem = Some("Host stopped responding".into());
    assert_eq!(r(&m).1, "132 BPM (CC 22 = 32) at 21:06:40 didn't land: Host stopped responding");
    m.tempo.clock = true;
    m.tempo.cue.clear();
    assert!(r(&m).1.starts_with("132 BPM (MIDI clock) at 21:06:40"), "{}", r(&m).1);
}

/// A bypassed Tune says so on its row, beside its Rcv badge.
#[test]
fn a_bypassed_tune_says_so() {
    let mut m = model();
    let v = View::new();
    let count = |m: &Model| texts(&layout(m, &v, WIDTH, DEFAULT_HEIGHT)).iter().filter(|t| *t == "Bypassed").count();
    assert_eq!(count(&m), 0);
    m.tunes[0].bypassed = true;
    m.tunes[2].bypassed = true;
    assert_eq!(count(&m), 2);
    let page = texts(&layout(&m, &v, WIDTH, DEFAULT_HEIGHT));
    assert!(page.iter().filter(|t| *t == "Rcv").count() >= 3, "the Rcv badges stay: {page:?}");
}

/// On the page, a connected input is green whether or not MIDI is arriving (gray read as
/// "not connected"); MIDI makes it ripple for a moment, then the page is still again.
#[test]
fn connected_inputs_are_green_on_the_page() {
    use tunesync_ui::draw::theme::{ACC, IDLE_DOT, WARN};
    use tunesync_ui::draw::Item;
    let mut m = model();
    m.settings.rtp_enabled = true;
    let mut v = View::new();
    v.now_ms = 10_000;
    let dots = |m: &Model, v: &View| -> Vec<_> { layout(m, v, WIDTH, DEFAULT_HEIGHT).items.iter().filter_map(|i| if let Item::Dot { color, .. } = i { Some(*color) } else { None }).collect() };
    assert_eq!(dots(&m, &v), vec![ACC, ACC], "MIDI in open + a peer connected, no MIDI for a while: both green");
    assert!(!layout(&m, &v, WIDTH, DEFAULT_HEIGHT).animating, "and still");

    m.rtp.peers[0].midi_at_ms = 9_900;
    let f = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    assert!(f.animating && f.items.iter().any(|i| matches!(i, Item::Ring { .. })), "a cue ripples the RTP-MIDI dot");

    m.rtp.peers[0].connected = false;
    m.midi_open.clear();
    assert_eq!(dots(&m, &v), vec![WARN, IDLE_DOT], "port gone: orange; no peer connected: gray");
}

/// Presses at (x, y), drags to y + dy in `steps` moves `ms` apart, and lets go.
fn drag(v: &mut View, m: &Model, x: f32, y: f32, dy: f32, steps: u32, ms: u64) -> Vec<Command> {
    let f = layout(m, v, WIDTH, DEFAULT_HEIGHT);
    v.pointer_down(&f, x, y);
    for i in 1..=steps {
        v.now_ms += ms;
        v.pointer_move(x, y + dy * i as f32 / steps as f32);
    }
    let f = layout(m, v, WIDTH, DEFAULT_HEIGHT);
    v.pointer_up(&f, x, y + dy, m)
}

fn grab_bar(v: &View, m: &Model) -> (f32, f32) {
    let f = layout(m, v, WIDTH, DEFAULT_HEIGHT);
    let (r, _) = f.hits.iter().rev().find(|(_, h)| *h == Hit::SheetGrab).expect("a grab bar").clone();
    (r.x + 30.0, r.y + 12.0)
}

/// The grab bar looks draggable: pulled down, a sheet follows and closes; a short pull
/// springs back; a quick flick closes it too.
#[test]
fn a_sheet_pulled_down_closes() {
    let m = model();
    let mut v = View::new();
    v.now_ms = 1000;

    v.sheet = Some(Sheet::Channel);
    let (x, y) = grab_bar(&v, &m);
    let top = |v: &View| layout(&m, v, WIDTH, DEFAULT_HEIGHT).hits.iter().rev().find(|(_, h)| *h == Hit::SheetGrab).unwrap().0.y;
    let t0 = top(&v);
    let f = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    v.pointer_down(&f, x, y);
    v.pointer_move(x, y + 60.0);
    assert!((top(&v) - t0 - 60.0).abs() < 0.5, "the sheet follows the finger");
    let f = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    v.now_ms += 400; // held, then let go: no flick
    assert!(v.pointer_up(&f, x, y + 60.0, &m).is_empty());
    assert_eq!((v.sheet.clone(), v.sheet_pull), (Some(Sheet::Channel), 0.0), "a short pull springs back");

    assert!(drag(&mut v, &m, x, y, 150.0, 10, 30).is_empty(), "closing sets nothing");
    assert_eq!(v.sheet, None, "pulled far: closed");

    v.sheet = Some(Sheet::Channel);
    drag(&mut v, &m, x, y, 50.0, 3, 16);
    assert_eq!(v.sheet, None, "a quick flick closes it");

    v.sheet = Some(Sheet::Channel);
    drag(&mut v, &m, x, y, -80.0, 4, 30);
    assert_eq!(v.sheet, Some(Sheet::Channel), "pushed up: stays");

    // Done is in the title row and still a tap
    assert!(tap(&mut v, &m, &Hit::Done).is_empty());
    assert_eq!(v.sheet, None);
}

/// Pulled down by its rows: at their top the sheet comes down; scrolled, the rows scroll
/// back first.
#[test]
fn a_sheet_pulled_by_its_rows() {
    let mut m = model();
    m.log = (0..80).map(|i| tunesync::log::LogLine { stamp: "x".into(), level: tunesync::log::Level::Info, text: format!("line {i}") }).collect();
    let mut v = View::new();
    v.now_ms = 1000;
    v.sheet = Some(Sheet::Log);
    let f = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    let body = f.hits.iter().rev().find(|(_, h)| *h == Hit::SheetList).unwrap().0;
    let (x, y) = (body.x + 200.0, body.y + 120.0);

    v.sheet_scroll = 300.0;
    drag(&mut v, &m, x, y, 200.0, 10, 30);
    assert_eq!(v.sheet, Some(Sheet::Log), "scrolled down: the rows scroll back, the sheet stays");
    assert!((v.sheet_scroll - 100.0).abs() < 0.5, "scroll {}", v.sheet_scroll);

    drag(&mut v, &m, x, y, 260.0, 10, 30);
    assert_eq!(v.sheet, None, "100 back to the top, then pulled 160: closed");

    // a press on a row (Copy) that pulls the sheet down closes it, and is no tap
    v.sheet = Some(Sheet::Log);
    let f = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    let (r, _) = f.hits.iter().rev().find(|(_, h)| *h == Hit::CopyLog).unwrap().clone();
    assert!(drag(&mut v, &m, r.x + 10.0, r.y + 10.0, 140.0, 10, 30).is_empty(), "no Copy");
    assert_eq!(v.sheet, None);
}

/// Another session held the port in the settings: the RTP sheet shows the pair the session
/// moved to (and why), and the "add it by hand" lines name the port really in use.
#[test]
fn a_taken_port_shows_where_the_session_went() {
    let mut m = model();
    m.settings.rtp_enabled = true;
    m.settings.rtp_port = 5004;
    m.local_ips = vec!["192.0.2.172 (WiFi)".into()];
    m.rtp.port = 5006;
    let mut v = View::new();
    tap(&mut v, &m, &Hit::RtpTile);
    let t = texts(&layout(&m, &v, WIDTH, 2000.0));
    assert!(t.iter().any(|s| s == "5006  (and 5007)  ·  5004 was taken"), "{t:?}");
    assert!(t.join(" ").contains("By hand: 192.0.2.172 (WiFi), port 5006."), "{t:?}");
    m.rtp.port = 5004;
    let t = texts(&layout(&m, &v, WIDTH, 2000.0));
    assert!(t.iter().any(|s| s == "5004  (and 5005)") && t.join(" ").contains("By hand: 192.0.2.172 (WiFi), port 5004."), "{t:?}");
}

/// Apply now opens on what is playing; its button says what it will do, and only it acts.
#[test]
fn apply_now_sheet() {
    use tunesync::midi_map::Intent;
    let m = model();
    let mut v = View::new();
    let has = |m: &Model, v: &View, t: &str| texts(&layout(m, v, WIDTH, DEFAULT_HEIGHT)).iter().any(|x| x == t);
    assert!(tap(&mut v, &m, &Hit::ApplyNowOpen).is_empty());
    assert_eq!(v.sheet, Some(Sheet::Apply));
    assert_eq!((v.pick_key, v.pick_scale), (Some(9), Some(2)), "opens on what is playing");
    let t = texts(&layout(&m, &v, WIDTH, DEFAULT_HEIGHT));
    assert_eq!(t.iter().filter(|x| *x == "now").count(), 2, "now on A and on Major: {t:?}");
    assert!(has(&m, &v, "Set A Major on 12 Rcv Tunes"), "{t:?}");
    assert!(t.iter().any(|x| x == "C♯") && !t.iter().any(|x| x.contains("/D")), "a black key by its sharp name: {t:?}");

    assert!(tap(&mut v, &m, &Hit::PickScale(Some(4))).is_empty());
    assert_eq!(v.sheet, Some(Sheet::Apply), "picking keeps the sheet open");
    assert!(has(&m, &v, "Set A Harmonic Minor on 12 Rcv Tunes"));
    assert_eq!(tap(&mut v, &m, &Hit::ApplyNow), vec![Command::ApplyNow(Intent { pitch_class: Some(9), scale: Some(4), ..Default::default() })]);
    assert_eq!(v.sheet, None, "applied: closed");

    tap(&mut v, &m, &Hit::ApplyNowOpen);
    tap(&mut v, &m, &Hit::PickKey(None));
    tap(&mut v, &m, &Hit::PickScale(None));
    let f = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    assert!(texts(&f).iter().any(|x| x == "Pick a key or a scale"));
    assert!(!f.hits.iter().any(|(_, h)| *h == Hit::ApplyNow), "greyed: not tappable");
    tap(&mut v, &m, &Hit::PickKey(Some(2)));
    assert!(has(&m, &v, "Set key D on 12 Rcv Tunes"));
    tap(&mut v, &m, &Hit::PickKey(None));
    tap(&mut v, &m, &Hit::PickScale(Some(9)));
    assert!(has(&m, &v, "Set Dorian on 12 Rcv Tunes"));
    assert!(tap(&mut v, &m, &Hit::Cancel).is_empty());
    assert_eq!(v.sheet, None, "Cancel closes it and changes nothing");

    let mut locked = m.clone();
    for t in &mut locked.tunes {
        t.receive = false;
    }
    tap(&mut v, &locked, &Hit::ApplyNowOpen);
    let f = layout(&locked, &v, WIDTH, DEFAULT_HEIGHT);
    assert!(texts(&f).iter().any(|x| x == "No Rcv Tunes to set"), "{:?}", texts(&f));
    assert!(!f.hits.iter().any(|(_, h)| *h == Hit::ApplyNow));
    assert!(tap(&mut v, &locked, &Hit::Scrim).is_empty() && v.sheet.is_none());
}

/// At the window's usual size the whole sheet fits; in the smallest one only the grids
/// scroll and the button stays on screen.
#[test]
fn apply_sheet_fits_at_700() {
    let m = model();
    let mut v = View::new();
    tap(&mut v, &m, &Hit::ApplyNowOpen);
    assert_eq!(layout(&m, &v, WIDTH, DEFAULT_HEIGHT).sheet_max(), 0.0, "nothing scrolls at 700");
    let f = layout(&m, &v, WIDTH, MIN_HEIGHT);
    assert!(f.sheet_max() > 0.0, "the grids scroll at 560");
    let foot = f.hits.iter().find(|(_, h)| *h == Hit::ApplyNow).expect("the button is there").0;
    assert!(foot.bottom() <= MIN_HEIGHT, "{foot:?}");
    let cancel = f.hits.iter().find(|(_, h)| *h == Hit::Cancel).expect("Cancel is there").0;
    assert!(cancel.y >= 0.0);
}

/// More holds the set-once settings and the cue table; what it opens comes back to it.
#[test]
fn more_sheet() {
    let m = model();
    let mut v = View::new();
    assert!(tap(&mut v, &m, &Hit::MoreRow).is_empty());
    assert_eq!(v.sheet, Some(Sheet::More));
    let all = texts(&layout(&m, &v, WIDTH, DEFAULT_HEIGHT)).join(" ");
    for t in [
        "Scale CC",
        "Its value picks the scale",
        "Black keys",
        "♯ Sharps",
        "♭ Flats",
        "CUES · CHANNEL 16",
        "its name is the key, any octave",
        "CC 20",
        "the scale: 0 User Scale, 1 Chromatic, 2 Major",
        "9 Dorian, 10 Mixolydian",
        "64 to 127 bypasses all Tunes, 0 to 63 puts them back",
        "CC 24 / 25",
        "Tempo cues",
        "CC 21, CC 22, MIDI clock",
        "settings follow the show file",
    ] {
        assert!(all.contains(t), "{t:?} missing: {all}");
    }

    tap(&mut v, &m, &Hit::ScaleCcRow);
    assert_eq!(v.sheet, Some(Sheet::Number(NumberField::ScaleCc, String::new())));
    tap(&mut v, &m, &Hit::Digit(2));
    assert!(tap(&mut v, &m, &Hit::Cancel).is_empty(), "Cancel sets nothing");
    assert_eq!(v.sheet, Some(Sheet::More), "and goes back to More");
    tap(&mut v, &m, &Hit::ScaleCcRow);
    tap(&mut v, &m, &Hit::Digit(2));
    tap(&mut v, &m, &Hit::Digit(1));
    assert_eq!(tap(&mut v, &m, &Hit::Done), vec![Command::SetScaleCc(21)]);
    assert_eq!(v.sheet, Some(Sheet::More), "Set goes back to More");
    tap(&mut v, &m, &Hit::ScaleCcRow);
    for d in [1, 2, 0] {
        tap(&mut v, &m, &Hit::Digit(d));
    }
    assert!(tap(&mut v, &m, &Hit::Done).is_empty(), "120 is a channel-mode CC: refused");
    assert_eq!(v.sheet, Some(Sheet::Number(NumberField::ScaleCc, "120".into())), "and the keypad stays open on it");
    assert!(tap(&mut v, &m, &Hit::Cancel).is_empty());
    tap(&mut v, &m, &Hit::ScaleCcRow);
    assert!(tap(&mut v, &m, &Hit::Done).is_empty(), "Set with nothing typed changes nothing");
    assert_eq!(v.sheet, Some(Sheet::More), "and goes back");

    v.sheet = Some(Sheet::More);
    assert_eq!(tap(&mut v, &m, &Hit::Spelling(Spelling::Flat)), vec![Command::SetSpelling(Spelling::Flat)]);
    assert!(tap(&mut v, &m, &Hit::Spelling(Spelling::Sharp)).is_empty(), "already sharps");

    tap(&mut v, &m, &Hit::TempoCues);
    assert_eq!(v.sheet, Some(Sheet::Tempo));
    tap(&mut v, &m, &Hit::Done);
    assert_eq!(v.sheet, Some(Sheet::More), "the Tempo sheet's Done comes back to More");
    tap(&mut v, &m, &Hit::Done);
    assert_eq!(v.sheet, None);

    tap(&mut v, &m, &Hit::MoreRow);
    tap(&mut v, &m, &Hit::TempoCues);
    assert!(v.back());
    assert_eq!(v.sheet, Some(Sheet::More), "Escape goes back one sheet");
    assert!(v.back() && v.sheet.is_none(), "and closes More");

    tap(&mut v, &m, &Hit::MoreRow);
    tap(&mut v, &m, &Hit::TempoCues);
    assert!(tap(&mut v, &m, &Hit::Scrim).is_empty() && v.sheet.is_none(), "the scrim closes them all");

    let mut omni = m.clone();
    omni.settings.channel = 0;
    v.sheet = Some(Sheet::More);
    assert!(texts(&layout(&omni, &v, WIDTH, DEFAULT_HEIGHT)).iter().any(|t| t == "CUES · ANY CHANNEL"));
}

/// A forgotten peer's row stays where it was for a few seconds, with Undo.
#[test]
fn forget_and_undo() {
    let m = model();
    let mut v = View::new();
    v.now_ms = 1_000;
    tap(&mut v, &m, &Hit::RtpTile);
    assert_eq!(tap(&mut v, &m, &Hit::Forget("10.0.0.5".into(), 5004)), vec![Command::Forget { ip: "10.0.0.5".into(), port: 5004 }]);
    let mut gone = m.clone();
    gone.rtp.peers.clear();
    let f = layout(&gone, &v, WIDTH, DEFAULT_HEIGHT);
    assert!(texts(&f).iter().any(|t| t == "Forgot Main"), "{:?}", texts(&f));
    assert!(y_of(&f, "Forgot Main") > y_of(&f, "CONNECTED") && y_of(&f, "Forgot Main") < y_of(&f, "FOUND ON THE NETWORK"), "in its own section");
    assert_eq!(tap(&mut v, &gone, &Hit::Undo), vec![Command::Connect { ip: "10.0.0.5".into(), port: 5004, name: "Main".into() }]);
    assert!(!texts(&layout(&gone, &v, WIDTH, DEFAULT_HEIGHT)).iter().any(|t| t == "Forgot Main"), "undone: the row goes");

    tap(&mut v, &m, &Hit::Forget("10.0.0.5".into(), 5004));
    v.now_ms += 9_000;
    let f = layout(&gone, &v, WIDTH, DEFAULT_HEIGHT);
    assert!(!texts(&f).iter().any(|t| t == "Forgot Main"), "gone after about 8 s");
    assert!(!f.hits.iter().any(|(_, h)| *h == Hit::Undo));
}

/// Peers that are not connected are listed apart from the connected ones.
#[test]
fn remembered_peers_are_listed_apart() {
    let mut m = model();
    m.settings.rtp_enabled = true;
    m.rtp.peers.push(PeerRow { name: "FOH iPad".into(), ip: "192.0.2.10".into(), port: 5004, status: "inviting".into(), invited: true, ..Default::default() });
    m.local_ips = vec!["192.0.2.172 (WiFi)".into(), "198.51.100.16 (WSG Port)".into()];
    let mut v = View::new();
    v.sheet = Some(Sheet::Rtp);
    let f = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    let ys: Vec<f32> = ["CONNECTED", "Main", "REMEMBERED", "FOH iPad", "FOUND ON THE NETWORK"].iter().map(|n| y_of(&f, n)).collect();
    assert!(ys.windows(2).all(|p| p[0] < p[1]), "{ys:?}");
    let all = texts(&f).join(" ");
    assert!(all.contains("By hand: 192.0.2.172 (WiFi) or 198.51.100.16 (WSG Port), port 5004."), "{all}");
}

/// The Full log keeps every word of a long line: it wraps under its time.
#[test]
fn full_log_wraps_too() {
    let mut m = model();
    m.log = vec![log("21:04:12", SUMMARY)];
    let mut v = View::new();
    v.sheet = Some(Sheet::Log);
    let f = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    // the sheet is painted after the page: its items follow its Copy button
    let items = text_items(&f);
    let copy = items.iter().position(|(_, t, _, _)| t == "Copy").unwrap();
    let lines: Vec<String> = items[copy..].iter().filter(|(_, t, _, font)| *font == Font::Mono && t != "21:04:12").map(|(_, t, _, _)| t.clone()).collect();
    assert_eq!(lines.join(" "), SUMMARY, "{lines:?}");
}

/// The pinned header and button take their own taps, never a row scrolled under them.
#[test]
fn pinned_parts_win_their_taps() {
    let m = model();
    let mut v = View::new();
    tap(&mut v, &m, &Hit::ApplyNowOpen);
    let f = layout(&m, &v, WIDTH, MIN_HEIGHT);
    let foot = f.hits.iter().find(|(_, h)| *h == Hit::ApplyNow).unwrap().0;
    assert_eq!(f.hit_at(foot.x + foot.w / 2.0, foot.y + 3.0), Some(&Hit::ApplyNow), "the top of the button");
    v.sheet_scroll = 60.0;
    let f = layout(&m, &v, WIDTH, MIN_HEIGHT);
    let cancel = f.hits.iter().find(|(_, h)| *h == Hit::Cancel).unwrap().0;
    assert_eq!(f.hit_at(cancel.x + 10.0, cancel.bottom() - 3.0), Some(&Hit::Cancel), "the bottom of Cancel, rows scrolled under it");
}

/// Closing the window closes every sheet: it opens on the page again.
#[test]
fn closing_the_window_closes_every_sheet() {
    let m = model();
    let mut v = View::new();
    tap(&mut v, &m, &Hit::MoreRow);
    tap(&mut v, &m, &Hit::TempoCues);
    v.close();
    assert_eq!(v.sheet, None);
    assert!(!v.back(), "nothing left to go back to");
}

/// A tempo with a decimal fits the Tempo tile.
#[test]
fn a_decimal_tempo_fits_its_tile() {
    let mut m = model();
    m.tempo.bpm = "121.4".into();
    let t = texts(&layout(&m, &View::new(), WIDTH, DEFAULT_HEIGHT));
    assert!(t.iter().any(|x| x == "121.4") && t.iter().any(|x| x == "BPM"), "{t:?}");
}

/// The busy states fit their tiles: "No peers" whole in the RTP-MIDI tile.
#[test]
fn rtp_tile_says_no_peers_whole() {
    let mut m = model();
    m.settings.rtp_enabled = true;
    m.rtp.peers.clear();
    let t = texts(&layout(&m, &View::new(), WIDTH, DEFAULT_HEIGHT));
    assert!(t.iter().any(|x| x == "No peers"), "{t:?}");
}

/// A two-line readout sits under the big number and inside its box.
#[test]
fn a_long_readout_does_not_overlap() {
    let mut m = model();
    m.tempo = TempoModel { bpm: "121.4".into(), stamp: "21:05:00".into(), source: "MIDI MIDISPORT 4x4 Anniversary Edition In A (USB 2.0, front hub port 3)".into(), clock: true, requested: "121.4".into(), ..Default::default() };
    let mut v = View::new();
    v.sheet = Some(Sheet::Tempo);
    let f = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    let items = text_items(&f);
    let at = items.iter().position(|(_, t, _, _)| t == "HOST TEMPO").unwrap();
    let big = items[at + 1].0;
    let lines: Vec<_> = items[at + 2..].iter().take_while(|(_, _, size, _)| *size == 13.5).collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].0.y >= big.bottom(), "first line {:?} under the number {big:?}", lines[0].0);
    let next = y_of(&f, "SET IT FROM THE TRACKS");
    assert!(lines[1].0.bottom() <= next - 10.0, "second line {:?} inside the box", lines[1].0);
}

/// A text item's size and weight, by its text.
fn style(f: &tunesync_ui::view::Frame, text: &str) -> (f32, u16) {
    f.items
        .iter()
        .find_map(|i| match i {
            Item::Text { text: t, size, weight, .. } if t == text => Some((*size, *weight)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{text:?} is not drawn"))
}

/// The page uses the design's type (docs/settings-hybrid.html's stylesheet, CSS px = DIP):
/// labels 12, tile values 16 regular, the hero's title 23 bold, buttons 14.5, a Tune's
/// track and name 15, badges 13 regular, the log 12.5, More… 15 over 13.
#[test]
fn the_page_uses_the_designs_type() {
    let mut m = model();
    m.settings.channel = 16;
    m.tunes[0].name = "Vox 1".into();
    m.last = Some(LastChange { label: "A Natural Minor".into(), stamp: "21:04:12".into(), source: "RTP Main".into(), brief: "set 3".into(), problem: false });
    m.tempo = TempoModel { bpm: "128".into(), stamp: "21:04:12".into(), source: "RTP Main".into(), cue: "CC 22 = 28".into(), requested: "128".into(), ..Default::default() };
    m.log = vec![tunesync::log::LogLine { stamp: "21:04:12".into(), level: tunesync::log::Level::Info, text: "RTP Main Note A3 ch 16".into() }];
    let f = layout(&m, &View::new(), WIDTH, DEFAULT_HEIGHT);
    assert_eq!(style(&f, "MIDI IN"), (12.0, 400));
    assert_eq!(style(&f, "16"), (16.0, 400), "a tile's value");
    assert_eq!(style(&f, "128 BPM"), (16.0, 400), "a whole tempo fits its tile at one size");
    assert_eq!(style(&f, "A Natural Minor"), (23.0, 700));
    assert_eq!(style(&f, "set 3 Tunes · from RTP Main"), (13.5, 400));
    assert_eq!(style(&f, "Apply now…"), (14.5, 400));
    assert_eq!(style(&f, "Rescan"), (14.5, 400));
    assert_eq!(style(&f, "Ch 1"), (15.0, 400));
    assert_eq!(style(&f, "Vox 1"), (15.0, 400));
    assert_eq!(style(&f, "Rcv"), (13.0, 400));
    assert_eq!(style(&f, "RTP Main Note A3 ch 16").0, 12.5);
    assert_eq!(style(&f, "More…"), (15.0, 400));
    assert_eq!(style(&f, "Scale CC 20 · ♯ sharps · the cue table"), (13.0, 400));
}

/// The sheets too: titles 17 bold, Cancel and Done 15, option rows 15 over 13, the tempo
/// readout 30 bold.
#[test]
fn the_sheets_use_the_designs_type() {
    let mut m = model();
    m.tempo = TempoModel { bpm: "128".into(), stamp: "21:04:12".into(), source: "RTP Main".into(), cue: "CC 22 = 28".into(), requested: "128".into(), ..Default::default() };
    let mut v = View::new();
    v.sheet = Some(Sheet::More);
    let f = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    assert_eq!(style(&f, "More"), (17.0, 700));
    assert_eq!(style(&f, "Done"), (15.0, 400));
    assert_eq!(style(&f, "Scale CC"), (15.0, 400));
    assert_eq!(style(&f, "Its value picks the scale"), (13.0, 400));
    v.sheet = Some(Sheet::Apply);
    let f = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    assert_eq!(style(&f, "Cancel"), (15.0, 400));
    assert_eq!(style(&f, "Apply now"), (17.0, 700));
    v.sheet = Some(Sheet::Tempo);
    let f = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    let readout = f.items.iter().any(|i| matches!(i, Item::Text { text, size, weight, .. } if text == "128 BPM" && *size == 30.0 && *weight == 700));
    assert!(readout, "the readout: 128 BPM at 30 bold");
    v.sheet = Some(Sheet::Rtp);
    let f = layout(&m, &v, WIDTH, DEFAULT_HEIGHT);
    assert_eq!(style(&f, "Network session"), (15.0, 400));
    assert_eq!(style(&f, "Main"), (15.0, 400));
    assert_eq!(style(&f, "10.0.0.5"), (13.0, 400));
}

/// The hero fades as the design's does: green at 25% on the left down to 8% on the right,
/// drawn opaque over the page.
#[test]
fn the_hero_fades_like_the_design() {
    use tunesync_ui::draw::{theme::BG, Color};
    let mut m = model();
    m.last = Some(LastChange { label: "A Natural Minor".into(), stamp: "21:04:12".into(), source: "RTP Main".into(), brief: "set 3".into(), problem: false });
    let f = layout(&m, &View::new(), WIDTH, DEFAULT_HEIGHT);
    let hero_y = y_of(&f, "LAST CHANGE · 21:04:12") - 20.0;
    let fills: Vec<(Rect, Color)> = f
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Box { r, fill, stroke: None, .. } if r.h == 92.0 && r.y >= hero_y - 20.0 && r.y <= hero_y + 20.0 && r.w > 4.0 => Some((*r, *fill)),
            _ => None,
        })
        .collect();
    let left = fills.iter().min_by(|a, b| a.0.x.total_cmp(&b.0.x)).unwrap().1;
    let right = fills.iter().max_by(|a, b| a.0.right().total_cmp(&b.0.right())).unwrap().1;
    assert_eq!(left, Color::rgba(0x2b7d5940).over(BG), "{fills:?}");
    assert_eq!(right, Color::rgba(0x2b7d5914).over(BG), "{fills:?}");
}

/// A bypassed Tune greys only its key, as the design does; its scale stays as the others.
#[test]
fn a_bypassed_tune_greys_only_its_key() {
    use tunesync_ui::draw::theme::{DIM, FG};
    let mut m = model();
    m.tunes.truncate(2);
    m.tunes[0].bypassed = true;
    m.tunes[1].scale = "Dorian".into();
    let f = layout(&m, &View::new(), WIDTH, DEFAULT_HEIGHT);
    let below = y_of(&f, "TUNES · 2"); // the MIDI port in the test model is "A" too
    let colors: Vec<_> = f.items.iter().filter_map(|i| match i { Item::Text { r, text, color, .. } if r.y > below && (text == "Major" || text == "Dorian" || text == "A") => Some((text.clone(), *color)), _ => None }).collect();
    assert_eq!(colors, vec![("A".into(), DIM), ("Major".into(), DIM), ("A".into(), FG), ("Dorian".into(), DIM)], "{colors:?}");
}
