TuneSync @VERSION@ for macOS
==========================

A MIDI note sets the key of Waves Tune Real-Time across your session.
CC 20 selects the scale. TuneSync skips instances set to Lock.

Installation

1. Open Terminal in the unzipped folder. Run ./install.sh --list to see
   which Waves apps TuneSync found. Quit the ones you plan to update.
2. Run sudo ./install.sh to install in all detected apps. To choose one,
   use its exact folder name, for example
       sudo ./install.sh --host "SuperRack SoundGrid"
3. Open your app. In SuperRack, choose TuneSync in an empty controller
   slot under Setup > Inventory. In SoundGrid Studio, check the control
   slots in Setup. In LV1, look under Setup > Control Surfaces.

The installer looks for the MixerCoreSG or MixerCore framework and control surface
driver under /Applications/Waves. Detection checks the app layout only.
SuperRack Performer needs a live test. Features may vary by host version.

Only LV1 supports automatic slot assignment in this installer. It keeps
a backup before changing the current user's LV1 preferences. Add
--no-surface to skip that step. Other apps keep their controller settings.

To uninstall, quit the affected apps and run sudo ./install.sh --remove.
Add --host "SoundGrid Studio" to remove just that copy. Clear manually
assigned controller slots in the app. Settings and logs are kept.

MIDI and settings

Choose a CoreMIDI input or enable RTP-MIDI in TuneSync. If another session
uses UDP 5004, TuneSync tries the next free port pair. For a device on a
different network, use RTP-MIDI > Add by address.

Settings and logs are shared under /Library/Application Support/TuneSync
or in the user's Application Support folder. In LV1, save the show to
keep its TuneSync settings.

Universal build for Intel and Apple silicon. Ad-hoc signed, unnotarized.
https://github.com/flaviusemil/tunesync-lv1
TuneSync is independent of Waves.
