<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/tunesync-logo.svg">
    <img src="assets/logo/tunesync-logo-light.svg" width="440" alt="TuneSync">
  </picture>
</p>

<p align="center">
  <strong>TuneSync for Waves apps</strong><br>One MIDI note sets the key of every unlocked Waves Tune Real-Time instance.
</p>

<p align="center">
  <a href="#license"><img alt="License: MIT OR Apache-2.0" src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-3fb37f"></a>
  <img alt="Platform: Windows 10/11 x64, macOS 11+" src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64%20%7C%20macOS%2011%2B-1f2228">
  <a href="https://github.com/flaviusemil/tunesync/releases/latest"><img alt="Latest TuneSync release" src="https://img.shields.io/github/v/release/flaviusemil/tunesync?label=release&amp;color=3fb37f"></a>
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-1f2228">
</p>

---

TuneSync runs in **eMotion LV1**, **SuperRack SoundGrid**, **SuperRack Performer**
and **SoundGrid Studio** on Windows. [See tested versions and limitations](#status).

[Download for Windows · 0.2.1](https://github.com/flaviusemil/tunesync/releases/download/v0.2.1/TuneSync-0.2.1-setup.exe) · [Download for macOS · 0.2.0](https://github.com/flaviusemil/tunesync/releases/download/v0.2.0/TuneSync-0.2.0-macos.zip)

> **SoundGrid Studio on Windows** requires TuneSync 0.2.1 or later. This update
> fixes the startup error and automatically finds Tune RT after the mixer loads.

Put a MIDI cue at the start of each song. When the tracks start, your vocal channels
follow the key and scale you chose. Leave a singer on a different key by setting
their Tune instance to *Lock*.

<p align="center">
  <img src="docs/images/tunesync-0.2.0-settings.png" width="400" alt="TuneSync 0.2.0 showing four vocal channels in D major and the guest locked in E♭ major">
  <img src="docs/images/tunesync-0.2.0-apply-now.png" width="400" alt="Apply now with B natural minor selected for the four unlocked channels">
</p>
<p align="center">
  <em>TuneSync 0.2.0 · Use <strong>Apply now</strong> to change keys at soundcheck. The guest stays in E♭ major.</em>
</p>

## Features

- **One note, every Tune.** A Note On sets the key of every Tune RT on every input channel,
  group and FX return, including instances added during the show.
- **Scale by CC.** A control change (CC 20 by default) selects any of Tune's 11 scales.
- **Tempo too.** Set the host tempo from MIDI clock or a CC where the host supports it.
- **Bypass by CC.** CC 23 bypasses every Tune for a song sung without it, and puts them back
  in for the next one. CC 24 and CC 25 do it for one channel's Tune only.
- **Respects Lock.** Instances switched to *Lock* on Tune's own Receive button are never touched.
- **Keeps the spelling.** A Tune showing E♭ stays a flat key; C♯ stays a sharp key.
- **Local or network MIDI.** Any MIDI input on the host computer, opened by name and reopened
  when it comes back, and/or RTP-MIDI (AppleMIDI) with several rigs in one session, for
  example a main and a backup playback machine.
- **Finds Macs by itself.** TuneSync advertises itself through Windows' built-in DNS-SD, so it
  appears in macOS *Audio MIDI Setup → Network* without any setup on either side. An iPad or
  Mac on another VLAN, where discovery can't reach, is added by its IP address.
- **Verified changes.** Every change is read back from the host and reported in one log line, for
  example `A Natural Minor: set 2 (Ch 43 Vox 1, Ch 44 Vox 2), skipped 1 locked (Ch 45)`.
- **Background MIDI processing.** TuneSync handles network and MIDI traffic on a worker thread.
  Measured on a show system during cues: LV1's UI thread stayed at a median of 1.7 ms.
- **Touch-first settings.** Large controls put MIDI, tempo and network settings on one page.
- **Settings follow the show.** In LV1, save the show to recall its TuneSync settings next time.

## How it works

```mermaid
flowchart LR
    rig["Playback rig<br/>(tracks session)"] -- "Note On + CC 20<br/>MIDI or RTP-MIDI" --> ts["TuneSync<br/>inside your Waves app"]
    ts -- "key + scale" --> a["Tune RT · Ch 43 · Rcv"]
    ts -- "key + scale" --> b["Tune RT · Ch 44 · Rcv"]
    ts -. "left alone" .-> c["Tune RT · Ch 45 · Lock"]
```

Messages that arrive within 30 ms of each other are applied as one change, so a clip that sends
the scale CC and the key note together, or two rigs sending the same cue, produces a single pass
over the Tunes.

## Requirements

- Windows 10 or 11, 64-bit, or macOS 11 or later (Intel or Apple silicon)
- A Waves host with the MixerCoreSG or MixerCore control surface interface
- Waves Tune Real-Time in the session
- A local MIDI input or an RTP-MIDI connection

## Installation

The [releases page](https://github.com/flaviusemil/tunesync/releases) lists available versions.
Close the Waves apps you want to update before running the installer.

### Windows

1. Run `TuneSync-0.2.1-setup.exe` as administrator. The installer is unsigned.
2. Select your Waves apps. Setup checks both Program Files folders and selects every detected
   host by default. Clear a checkbox to leave that app unchanged.
3. In LV1 you can let setup assign the first available control surface slot.
   Other hosts keep their existing assignments. Follow the steps below to add TuneSync.

Each selected app gets `TuneSync_Control.dll` and two tile images in its `Modules` folder.
Settings and the log live in `%ProgramData%\TuneSync`. Remove TuneSync from Windows Settings
→ Apps. For an unattended install in one app, pass `/HOST="SuperRack SoundGrid"`.

### macOS

Unzip `TuneSync-0.2.0-macos.zip` and open Terminal in that folder.

```sh
./install.sh --list                            # preview detected apps
sudo ./install.sh                              # install in all of them
sudo ./install.sh --host "SuperRack SoundGrid"    # or choose one folder by name
sudo ./install.sh --remove                     # uninstall, keeping settings and logs
```

The installer looks under `/Applications/Waves`. Set `WAVES_DIR` to use another Waves
folder. Add `--no-surface` to skip automatic assignment in LV1. The installer backs up
LV1 preferences before changing them. The universal bundle is ad-hoc signed and unnotarized.
Settings and the log live in `/Library/Application Support/TuneSync` or the user's
Application Support folder.

### Choose a controller slot

| App | Where to select TuneSync |
|---|---|
| eMotion LV1 | Setup → Control Surfaces, if the installer hasn't already added it |
| SuperRack SoundGrid | [Setup → Inventory → Controllers](https://www.waves.com/1lib/pdf/live/superrack-v5.pdf#page=58). Select TuneSync in an empty slot and open its settings with the gear. |
| SoundGrid Studio | In 0.2.1 on Windows, open Setup and select TuneSync in an empty Controls slot. Open its settings with the gear. |
| SuperRack Performer | Choose TuneSync in an empty controller slot. |

Setup recognizes the Waves mixer core and control surface driver on disk. TuneSync checks
the host callbacks again at load time. Discovery alone doesn't verify MIDI control, tempo
or session recall in every app version. Apps share the local defaults and log. Clear a slot
you assigned yourself before removing the driver.

## Usage

Send these on the configured MIDI channel (16 by default) at the top of each song:

| Message | Effect |
|---|---|
| Note On, any octave, velocity above 0 | Key = the note's pitch class |
| CC 20, value 0–10 | Scale (table below); other values are ignored and logged |
| CC 21, value 40–127 | LV1's tempo = the value in BPM, for example 56 = 56 BPM |
| CC 22, value 0–127 | LV1's tempo = 100 + the value, for faster songs: 28 = 128 BPM |
| CC 23, value 64–127 / 0–63 | Bypass every Tune RT / put them back in (keys and scales are kept) |
| CC 24 / CC 25, value 1–127 | Bypass / put back in the Tune RT on that channel only: CC 24 = 43 bypasses Ch 43's |

| Value | Scale | Value | Scale |
|---|---|---|---|
| 1 | Chromatic | 6 | Melodic Minor (Asc+Dec) |
| 2 | Major | 7 | Major Justonic |
| 3 | Natural Minor | 8 | Minor Justonic |
| 4 | Harmonic Minor | 9 | Dorian |
| 5 | Melodic Minor (Asc) | 10 | Mixolydian |
| 0 | User Scale | | |

A note without a CC changes only the key. Both the channel and the CC number can be changed in
the settings window, which also offers **Apply now** for checking the setup at soundcheck.

> **Tip:** controller buttons that send CC 20 = 127 when pressed and 0 when released select
> *User Scale* on release. Configure the button to send the scale's own number instead.

**Bypass.** For a song sung without Tune, send CC 23 = 127 in its start cue, and CC 23 = 0 in
the next song's to bring Tune back. Tunes on **Lock** are left alone, as for the key. The
window marks a bypassed Tune with a **Bypass** badge.

For one voice only, CC 24 bypasses the Tune on the channel whose number is the value, and
CC 25 puts it back: CC 24 = 43 bypasses the Tune on Ch 43 and leaves the others as they are.
Send one per channel for several (CC 24 = 43, CC 24 = 44). In the same cue, a CC 23 sent
first and then CC 25 = 43 bypasses every Tune except Ch 43's. Channels 1–127 only; Tunes on
groups and FX returns follow CC 23.

**Tempo.** TuneSync also follows MIDI clock from the playback rig, on any channel. The host tempo
is set once the clock has been
steady for about two beats, and again whenever the clock's tempo changes by half a BPM or more.
Over RTP-MIDI the clock is timed on the sending computer's own timestamps, so Wi-Fi jitter does
not reach the tempo. When a main and a backup rig both send clock, the first one is followed. A
tempo set by CC holds until the clock's tempo changes or the clock starts again. Apps that
send no clock (Loop Community's Prime, for example) set the tempo with CC 21 or CC 22 in each
song's start cue, next to the key note and the scale CC.

### Connecting a Mac over the network

1. In the TuneSync window, open **RTP-MIDI** and switch the network session on.
2. On the Mac, open **Audio MIDI Setup → Window → Show MIDI Studio**, then the **Network** icon.
3. *TuneSync* is listed under **Directory**. Select it and click **Connect**. Use the Mac's
   session as the MIDI output of the tracks session.

TuneSync can also invite a Mac itself: Macs that publish a network session are listed in the
RTP-MIDI sheet under *Found on the network*. Typing the PC's address and the port the RTP-MIDI
sheet shows on the Mac works as well. The port is 5004 unless another RTP-MIDI session already
holds it (macOS's own network session, rtpMIDI on Windows); TuneSync then moves up to the next
free pair (5006, 5008, ...) by itself.

**On another VLAN.** Discovery doesn't cross from one subnet to another, so an iPad or Mac on
another VLAN is never listed. Tap **Add by address (another VLAN)** in the RTP-MIDI sheet, type
its IP address (add `:port` if its session is not on 5004) and tap **Connect**. TuneSync invites
it, keeps inviting it while it is away, and remembers it. The router between the VLANs has to
let UDP through on the session's two ports (5004 and 5005) in both directions.

<p align="center">
  <img src="docs/images/tunesync-0.2.0-rtp-midi.png" width="420" alt="RTP-MIDI settings with two connected playback rigs and one remembered iPad">
</p>

## Building from source

Everything builds on Linux in Docker; nothing else needs to be installed.

```sh
# Once: a base image with LLVM and Microsoft's CRT and Windows SDK (fetched by xwin).
# Building it accepts Microsoft's licence for those files; read it first.
docker build -t tunesync-xwin:1 -f tools/docker/xwin.Dockerfile tools/docker
docker build -t tunesync-build:1 tools/docker

tools/cargo.sh test --workspace     # all tests
tools/build-dll.sh                  # dist/TuneSync_Control.dll
tools/wine/run-sim.sh               # eMotion LV1
tools/wine/run-sim.sh --soundgrid   # SuperRack SoundGrid
tools/wine/run-sim.sh --studio      # Studio 14.9, delayed startup and shorter controls
tools/wine/run-sim.sh --performer   # same checks with only MixerCore.dll loaded
tools/make-installer.sh             # dist/TuneSync-<version>-setup.exe
tools/wine/test-installer.sh        # install, upgrade, running hosts and uninstall

# macOS, no Mac needed: Apple's Rust targets and a stub-based linker (tools/mac/cc.sh).
docker build -t tunesync-mac:1 -f tools/docker/mac.Dockerfile tools/docker
tools/build-mac.sh                  # dist/mac/TuneSync_Control.bundle and the macOS zip
tools/mac/test-installer.sh         # app discovery and slot tests in temporary folders
MAC=user@host tools/mac/run-sim.sh  # the bundle against a simulated LV1, on a Mac
```

`tools/wine/run-sim.sh` loads the DLL the way LV1 does, against a fake mixer core with three
Tune instances, and drives it end to end: interface checks, an RTP-MIDI cue, Lock, and teardown.

### Project layout

| Crate | Purpose |
|---|---|
| [`crates/tunesync`](crates/tunesync) | The library: Tune tables and spelling, MIDI interpretation, discovery and apply against a `Mixer` trait, settings, log. No LV1 or OS code, so it can be embedded elsewhere. |
| [`crates/rtpmidi`](crates/rtpmidi) | RTP-MIDI / AppleMIDI: codec and a session several peers can join. |
| [`crates/host`](crates/host) | The runtime: worker threads, MIDI input by name, the RTP-MIDI service and DNS-SD, settings and log files. |
| [`crates/lv1-surface`](crates/lv1-surface) | The Waves control surface interface in Rust, including exports and guarded host calls. |
| [`crates/ui`](crates/ui) | The settings window as a portable view model, with an SVG renderer for previews and tests. |
| [`crates/control`](crates/control) | `TuneSync_Control.dll` / `TuneSync_Control.bundle`, the module the Waves host loads, with the Direct2D (Windows) and AppKit (macOS) window. |
| [`crates/capi`](crates/capi) | TuneSync as a C library (`include/tunesync.h`, static or shared) for a C or C++ host. |
| [`crates/sim`](crates/sim) | A simulated LV1 for testing the DLL (and, on a Mac, the bundle) without LV1. |

The design and its decisions are documented in [docs/DESIGN.md](docs/DESIGN.md).

## Status

**Windows 0.2.2 candidate.** SoundGrid Studio 14.9 gains the tempo tile,
controller status and per-session TuneSync settings. To let CC 21, CC 22
or MIDI clock set the tempo, turn off DAW tempo sync in Studio. TuneSync
leaves the tempo alone if it cannot confirm that sync is off. Save a test
session and reopen it to check recall before using it in a show.
The public downloads above still point to the last released builds.

**TuneSync 0.2.1 on Windows 11**

| Waves app | Tested version | Local RTP-MIDI and manual controls |
|---|---|---|
| eMotion LV1 | 17.3.135.220 | Passed on six channels together |
| SuperRack SoundGrid | 15.15.12.13 | Passed |
| SuperRack Performer | 15.15.12.13 | Passed |
| SoundGrid Studio | 14.9.0.566 | Passed, including automatic detection |

**SoundGrid Studio 14.9 on Windows.** TuneSync 0.2.1 waits for Studio to load its
mixer before looking for inserts. We verified automatic discovery, manual key
and scale changes, incoming RTP-MIDI notes and bypass with Waves Tune Real-Time
16.7.33.189. In 0.2.1, Studio keeps settings on the computer. Tempo, show recall
and controller status are unavailable in that version. If the slot
shows N/A, open the settings window to see the connection and insert list.

**macOS** — The Windows Studio fix is unavailable on macOS. The 0.2.0
bundle includes Intel and Apple silicon builds. The installer
passed tests with temporary app folders. Testing in Waves apps on a Mac is still pending
for this version.

**For developers** – the C API now uses ABI 3. Recompile against the new
[`tunesync.h`](crates/capi/include/tunesync.h). Set the new `TsMixer.show` callback to
`NULL` for file-only settings or use it with `ts_show_loaded` to store settings in a show.

TuneSync 0.1 has been tested on a live LV1 system (LV1 17.3.108, Windows 11): RTP-MIDI and
local MIDI cues, Lock, tempo by CC, the settings window, LV1's responsiveness, the status and
picture in LV1's surface list, and a Mac, an iPad and an iPhone joining over a real network in
both directions. The macOS version has been tested in LV1 17.3.108 on macOS 12 (Intel): loading,
RTP-MIDI from an iPad and tempo by CC; its Apple silicon half is built but not yet tried on
hardware. Still to be verified: the stereo Tune instance.

Since then, on LV1 16.5.189.293 (Windows 11): the bypass by CC 23 and by CC 24/25 for one
channel, adding a peer by its IP address, sharing the PC with rtpMIDI (TuneSync moves to the
next free port pair by itself), and settings saved in and restored from show files. LV1 no
longer waits about 10 s for TuneSync at each show load and at its start (up to 0.1.16 it
did).

The library is also available as a C API ([`crates/capi`](crates/capi)) for embedding in other
hosts.

## License

TuneSync is licensed under either of

- [Apache License, Version 2.0](LICENSE-APACHE)
- [MIT license](LICENSE-MIT)

at your option. Unless you explicitly state otherwise, any contribution you submit for inclusion
in TuneSync, as defined in the Apache-2.0 license, shall be dual licensed as above, without any
additional terms or conditions.

TuneSync is an independent project. It is not affiliated with, endorsed by or supported by Waves
Audio Ltd. eMotion LV1, SuperRack, Tune Real-Time and SoundGrid are trademarks of their respective owners.
TuneSync uses the Waves control surface interface, studied for interoperability.
