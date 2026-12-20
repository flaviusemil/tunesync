//! Writes the window's states as SVG, using sample data:
//!   cargo run -p tunesync-ui --example preview -- <out dir>
//! then e.g. `rsvg-convert -z 2 page.svg > page.png`.
use tunesync::log::{Level, LogLine};
use tunesync::settings::Settings;
use tunesync_ui::model::*;
use tunesync_ui::svg::to_svg;
use tunesync_ui::view::*;

pub fn sample() -> Model {
    let line = |s: &str, l: Level, t: &str| LogLine { stamp: s.into(), level: l, text: t.into() };
    let tune = |label: &str, name: &str, key: &str, pc: u8, scale: &str, no: u8, receive: bool, bypassed: bool| TuneRow {
        label: label.into(),
        name: name.into(),
        key: key.into(),
        scale: scale.into(),
        receive,
        ok: true,
        bypassed,
        pc: Some(pc),
        scale_no: Some(no),
    };
    Model {
        version: env!("CARGO_PKG_VERSION").into(),
        controls_only: false,
        settings: Settings { midi_port: "MIDISPORT 2x2 In A".into(), rtp_enabled: true, ..Default::default() },
        midi_ports: vec!["MIDISPORT 2x2 In A".into(), "WING USB MIDI".into()],
        midi_open: "MIDISPORT 2x2 In A".into(),
        midi_active: true,
        midi_at_ms: 0,
        rtp: RtpModel {
            open: true,
            active: true,
            advert: "advertised".into(),
            peers: vec![
                PeerRow { name: "Rig A".into(), ip: "198.51.100.41".into(), port: 5004, status: "now".into(), rtt: "3 ms".into(), connected: true, invited: true, midi_at_ms: 0 },
                PeerRow { name: "Rig B".into(), ip: "198.51.100.42".into(), port: 5004, status: "3 s ago".into(), rtt: "5 ms".into(), connected: true, invited: true, midi_at_ms: 0 },
                PeerRow { name: "FOH iPad".into(), ip: "192.0.2.10".into(), port: 5004, status: "inviting".into(), invited: true, ..Default::default() },
            ],
            found: vec![FoundRow { name: "Studio-MacBook".into(), ip: "192.0.2.77".into(), port: 5004, joined: false }],
            ..Default::default()
        },
        last: Some(LastChange { label: "D Major".into(), stamp: "21:04:12".into(), source: "RTP Rig A".into(), brief: "set 4, 1 locked".into(), problem: false }),
        tempo: TempoModel { bpm: "128".into(), stamp: "21:04:12".into(), source: "RTP Rig A".into(), cue: "CC 22 = 28".into(), requested: "128".into(), ..Default::default() },
        tunes: vec![
            tune("Ch 43", "Vox 1", "D", 2, "Major", 2, true, false),
            tune("Ch 44", "Vox 2", "D", 2, "Major", 2, true, true),
            tune("Ch 45", "BV 1", "D", 2, "Major", 2, true, false),
            tune("Ch 46", "BV 2", "D", 2, "Major", 2, true, false),
            tune("Ch 47", "Guest", "E♭", 3, "Major", 2, false, false),
        ],
        log: vec![
            line("21:04:12", Level::Info, "RTP Rig A Note On 62 (D) vel 100 ch 16"),
            line("21:04:12", Level::Info, "RTP Rig A CC 20 = 2 (Major) ch 16"),
            line("21:04:12", Level::Ok, "D Major: set 4 (Ch 43 Vox 1, Ch 44 Vox 2, Ch 45 BV 1, Ch 46 BV 2), skipped 1 locked (Ch 47 Guest)"),
        ],
        lv1_problem: None,
        local_ips: vec!["192.0.2.172 (WiFi)".into(), "198.51.100.16 (WSG Port)".into()],
    }
}

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| ".".into()));
    std::fs::create_dir_all(&dir).unwrap();
    let m = sample();
    let w = WIDTH;
    let write = |name: &str, m: &Model, v: &View, h: f32| {
        let f = layout(m, v, w, h);
        std::fs::write(dir.join(format!("{name}.svg")), to_svg(&f, w, h)).unwrap();
    };
    let mut v = View::new();
    write("page", &m, &v, DEFAULT_HEIGHT);
    write("page-560", &m, &v, MIN_HEIGHT);
    let mut idle = m.clone();
    idle.last = None;
    idle.tempo = TempoModel::default();
    write("page-idle", &idle, &v, DEFAULT_HEIGHT);
    let mut problem = m.clone();
    problem.last = Some(LastChange { label: "C Major".into(), stamp: "21:06:40".into(), source: "RTP Rig A".into(), brief: "set 1, 3 FAILED".into(), problem: true });
    problem.lv1_problem = Some("C Major set 1 of 4 Tunes; the others are unchanged. TuneSync retries on the next cue.".into());
    write("page-problem", &problem, &v, DEFAULT_HEIGHT);

    // The next song is in B Natural Minor. The "now" markers still show D Major.
    v.tap(&Hit::ApplyNowOpen, &m);
    v.pick_key = Some(11);
    v.pick_scale = Some(3);
    write("sheet-apply", &m, &v, DEFAULT_HEIGHT);
    write("sheet-apply-560", &m, &v, MIN_HEIGHT);
    for (name, sheet) in [
        ("sheet-rtp", Sheet::Rtp),
        ("sheet-midi", Sheet::MidiIn),
        ("sheet-channel", Sheet::Channel),
        ("sheet-more", Sheet::More),
        ("sheet-tempo", Sheet::Tempo),
        ("sheet-cc", Sheet::Number(NumberField::ScaleCc, "2".into())),
        ("sheet-peer", Sheet::Number(NumberField::Peer, "192.0.2.42".into())),
        ("sheet-log", Sheet::Log),
    ] {
        v.sheet = Some(sheet);
        write(name, &m, &v, DEFAULT_HEIGHT);
    }
    // Rig B forgotten a moment ago: its row offers Undo where it was
    v.sheet = Some(Sheet::Rtp);
    v.tap(&Hit::Forget("198.51.100.42".into(), 5004), &m);
    let mut forgot = m.clone();
    forgot.rtp.peers.retain(|p| p.name != "Rig B");
    write("sheet-rtp-forgot", &forgot, &v, DEFAULT_HEIGHT);
    v.forgot = None;
    // a finger pulling the RTP sheet down
    v.sheet_pull = 160.0;
    write("sheet-rtp-pulled", &m, &v, DEFAULT_HEIGHT);
}
