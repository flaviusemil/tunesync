#!/bin/bash
# Exercise the compiled setup and the generated uninstaller under Wine, with no
# real Waves files, keys, audio devices or access to the workstation's settings.
set -euo pipefail
if [ "${1:-}" != --in-container ]; then
    root=$(cd "$(dirname "$0")/../.." && pwd)
    version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
    exec docker run --rm --network none -v "$root/dist":/input:ro \
        -v "$root/tools/wine/test-installer.sh":/test.sh:ro \
        --entrypoint bash headlink-inno:1 /test.sh --in-container "$version"
fi
[ -f /.dockerenv ] && [ -f "/input/TuneSync-$2-setup.exe" ] || exit 1
export DISPLAY=:9 WINEDEBUG=-all
Xvfb :9 -screen 0 1280x1000x24 >/dev/null 2>&1 &
sleep 1
cd /tmp
cp "/input/TuneSync-$2-setup.exe" setup.exe
root="$WINEPREFIX/drive_c/Program Files (x86)/Waves"
root64="$WINEPREFIX/drive_c/Program Files/Waves"
app="$WINEPREFIX/drive_c/Program Files/TuneSync"
lv="eMotion LV1"; sr="SuperRack SoundGrid"; sg="SoundGrid Studio"; sp="SuperRack Performer"
dll=Modules/TuneSync_Control.dll
trap 'tail -25 /tmp/ts-*.log 2>/dev/null || true' ERR
run() {
    local f=$1; shift
    timeout 60 wine "$f" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART "$@"
}
install_ts() { run setup.exe /TASKS= '/LOG=Z:\tmp\ts-setup.log' "$@"; }
uninstall_ts() { run "$app/unins000.exe" '/LOG=Z:\tmp\ts-remove.log'; }
fake() {
    mkdir -p "$1/Modules"
    touch "$1/${1##*/}.exe" "$1/Modules/MixerCoreSG.dll" "$1/Modules/SurfaceDriver_App.dll"
}
check_files() {
    cmp "/input/TuneSync_Control.dll" "$1/$dll"
    for img in tunesync-surface.png tunesync-surface@2x.png; do cmp "/input/$img" "$1/Modules/$img"; done
}
check_absent() {
    [ ! -e "$1/$dll" ] && [ ! -e "$1/Modules/tunesync-surface.png" ] &&
      [ ! -e "$1/Modules/tunesync-surface@2x.png" ] &&
      { [ -f "$1/Modules/MixerCoreSG.dll" ] || [ -f "$1/Modules/MixerCore.dll" ]; }
}
mkdir -p "$root/SoundGrid QRec/Modules"
touch "$root/SoundGrid QRec/SoundGrid QRec.exe" "$root/SoundGrid QRec/Modules/MixerCoreSG.dll"
if install_ts; then echo 'FAIL incomplete app accepted'; exit 1; fi
check_absent "$root/SoundGrid QRec"
echo 'ok  unrelated Modules folder skipped'
fake "$root/$sr"
install_ts
check_files "$root/$sr"
[ ! -e "$app/lv1-prefs.ps1" ]
echo 'ok  SuperRack alone, no LV1 preferences helper'
fake "$root/$lv"; fake "$root/$sg"; fake "$root64/$sp"; fake "$root64/Other Host"
mv "$root64/$sp/Modules/MixerCoreSG.dll" "$root64/$sp/Modules/MixerCore.dll"
cp "$WINEPREFIX/drive_c/windows/system32/notepad.exe" "$root/$sg/$sg.exe"
wine "$root/$sg/$sg.exe" >/dev/null 2>&1 &
pid=$!
sleep 2
kill -0 "$pid"
if install_ts; then echo 'FAIL installed with Studio open'; exit 1; fi
grep -Fq 'SoundGrid Studio is open' ts-setup.log
check_absent "$root/$lv"; check_absent "$root64/$sp"
echo 'ok  running host stops install before any file changes'
install_ts "/HOST=$sp"
check_files "$root64/$sp"
check_absent "$root/$lv"; check_absent "$root/$sg"
echo 'ok  one selected host, unselected Studio can stay open'
kill "$pid"; wait "$pid" || true
if install_ts /HOST=Unknown; then echo 'FAIL unknown host accepted'; exit 1; fi
install_ts
install_ts
for h in "$root/$lv" "$root/$sr" "$root/$sg" "$root64/$sp" "$root64/Other Host"; do check_files "$h"; done
[ -f "$app/lv1-prefs.ps1" ]
check_absent "$root/SoundGrid QRec"
echo 'ok  mixed hosts and repeat install in both Program Files roots'
wine "$root/$sg/$sg.exe" >/dev/null 2>&1 &
pid=$!
sleep 2
kill -0 "$pid"
if uninstall_ts; then echo 'FAIL uninstalled with Studio open'; exit 1; fi
check_files "$root/$lv"; check_files "$root/$sg"
echo 'ok  running host prevents uninstall'
kill "$pid"; wait "$pid" || true
uninstall_ts
for h in "$root/$lv" "$root/$sr" "$root/$sg" "$root64/$sp" "$root64/Other Host"; do check_absent "$h"; done
echo 'ok  all copies and tile images removed, original modules retained'
