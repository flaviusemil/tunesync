#!/bin/sh
# Install TuneSync into Waves hosts with the MixerCoreSG control surface interface.
# Keep LV1_DIR for existing scripts. WAVES_DIR overrides the Waves applications root.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd -P)
BASE=${WAVES_DIR:-/Applications/Waves}
BUNDLE=TuneSync_Control.bundle
DATA="/Library/Application Support/TuneSync"
mode=install; surface=1; filter=
usage() {
    echo 'Usage: ./install.sh [--list | --remove] [--host "App name"] [--no-surface]'
}
while [ "$#" -gt 0 ]; do
    case $1 in
        --remove|--list) [ "$mode" = install ] || { usage; exit 1; }; mode=${1#--} ;;
        --host) [ -n "${2:-}" ] && [ -z "$filter" ] || { usage; exit 1; }; filter=$2; shift ;;
        --no-surface) surface=0 ;;
        --help|-h) usage; exit 0 ;;
        *) usage; exit 1 ;;
    esac
    shift
done

# Prefer the matching .app, then an unambiguous single app. Read the actual
# executable name when available, since a host's on-disk name can differ.
executable() {
    folder=$1
    app="$folder/${folder##*/}.app"
    if [ ! -d "$app" ]; then
        set -- "$folder"/*.app
        [ "$#" = 1 ] && [ -d "$1" ] || return 1
        app=$1
    fi
    [ ! -L "$app" ] || return 1
    if [ "$mode" != remove ]; then
        [ -d "$folder/Modules/SurfaceDriver_App.bundle" ] || return 1
        [ -d "$app/Contents/Frameworks/MixerCoreSG.framework" ] ||
            [ -d "$app/Contents/Frameworks/MixerCore.framework" ] ||
            [ -d "$folder/Modules/MixerCoreSG.framework" ] ||
            [ -d "$folder/Modules/MixerCore.framework" ] || return 1
    fi
    name=${app##*/}; name=${name%.app}
    if [ -f "$app/Contents/Info.plist" ] && [ -x /usr/libexec/PlistBuddy ]; then
        name=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$app/Contents/Info.plist") || return 1
    fi
    [ -n "$name" ] && [ -f "$app/Contents/MacOS/$name" ] || return 1
    printf '%s\n' "$name"
}

if [ -n "${LV1_DIR:-}" ]; then set -- "$LV1_DIR"; else set -- "$BASE"/*; fi
# Collect paths as arguments so spaces are preserved, even on macOS /bin/sh.
for candidate do
    shift
    [ -z "$filter" ] || [ "${candidate##*/}" = "$filter" ] || continue
    [ -d "$candidate/Modules" ] && [ ! -L "$candidate" ] && [ ! -L "$candidate/Modules" ] || continue
    if [ "$mode" = remove ]; then
        [ -d "$candidate/Modules/$BUNDLE" ] || continue
    fi
    executable "$candidate" >/dev/null || continue
    set -- "$@" "$candidate"
done
if [ "$#" = 0 ]; then
    if [ "$mode" = remove ]; then echo "No matching TuneSync installation found."; exit 0; fi
    echo "No compatible Waves apps found. Check the app name or set WAVES_DIR."
    exit 3
fi
for host do printf '  %s\n' "$host"; done
[ "$mode" != list ] || exit 0
if [ "$mode" = install ] && [ ! -f "$HERE/$BUNDLE/Contents/MacOS/TuneSync_Control" ]; then
    echo "Missing $BUNDLE next to install.sh"; exit 1
fi

# Check every host before changing any of them. Never stop an audio process.
processes=$(ps -ax -o comm=) || { echo "Could not check running apps."; exit 2; }
for host do
    exe=$(executable "$host") || exit 3
    if printf '%s\n' "$processes" | awk -F/ '{print $NF}' | grep -Fxq -- "$exe"; then
        echo "Quit $exe before you continue."; exit 2
    fi
    [ -w "$host/Modules" ] || { echo "Cannot write to $host/Modules. Run with sudo."; exit 1; }
    dest="$host/Modules/$BUNDLE"
    if [ -L "$dest" ] || { [ -e "$dest" ] && [ ! -f "$dest/Contents/MacOS/TuneSync_Control" ]; }; then
        echo "Unexpected item at $dest. No changes made."; exit 1
    fi
done

if [ "$mode" = install ]; then
    if [ "$(id -u)" = 0 ]; then
        mkdir -p "$DATA"
        chgrp staff "$DATA" && chmod 2775 "$DATA"
        echo "Settings and log in $DATA"
    else
        echo "Per-user settings fallback in ~/Library/Application Support/TuneSync"
    fi
fi

# Only LV1 has a known preferences format. Run its helper as the desktop user.
lv1_prefs() {
    if [ "$(id -u)" = 0 ] && [ -n "${SUDO_USER:-}" ]; then
        /usr/bin/sudo -H -u "$SUDO_USER" /bin/sh "$HERE/lv1-prefs.sh" "$1"
    else
        /bin/sh "$HERE/lv1-prefs.sh" "$1"
    fi
}
for host do
    exe=$(executable "$host") || exit 3
    dest="$host/Modules/$BUNDLE"
    if [ "$mode" = remove ]; then
        rm -rf "$dest"
        if [ "$exe" = "eMotion LV1" ] && [ "$surface" = 1 ]; then
            lv1_prefs --remove || echo "Check the TuneSync slot in LV1."
        fi
        echo "Removed TuneSync from $exe. Settings and logs kept."
        continue
    fi

    # Stage beside the destination so a failed copy leaves the old bundle in place.
    tmp=$(mktemp -d "$host/Modules/.tunesync.XXXXXXXX")
    if ! cp -R "$HERE/$BUNDLE" "$tmp/new" || ! chmod -R go-w "$tmp/new"; then
        rm -rf "$tmp"; exit 1
    fi
    if [ -d "$dest" ]; then mv "$dest" "$tmp/old"; fi
    if ! mv "$tmp/new" "$dest"; then
        if [ -d "$tmp/old" ]; then mv "$tmp/old" "$dest"; fi
        rm -rf "$tmp"; exit 1
    fi
    rm -rf "$tmp"
    echo "Installed TuneSync in $exe."
    case "$exe" in
        "eMotion LV1")
            if [ "$surface" = 0 ] || ! lv1_prefs --add; then
                echo "Select TuneSync under Setup > Control Surfaces."
            fi ;;
        *SuperRack*) echo "Select TuneSync in a free slot under Setup > Inventory > Controllers." ;;
        *) echo "Select TuneSync in a free control surface slot in $exe." ;;
    esac
done
