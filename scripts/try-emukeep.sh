#!/usr/bin/env bash
# Usage: try-emukeep.sh [--fresh] <emukeep arguments>...
#
# Runs the emukeep of this checkout as its user would, on a throwaway home: PCSX2 as a stand-in
# that prints how it was started, its settings and a game's, an intent, ES-DE with a two-disc game,
# and a Wii U download. The home is target/try-home. It is kept between runs, so one command can
# be tried after another; --fresh makes it anew.
#
# emukeep runs in a bubblewrap sandbox where the throwaway home stands in place of the real one and the
# rest of the disk is read-only. It has no network, no pad, no session, and sees no process of this
# machine, so it cannot reach a real emulator or config. `pads` still needs this machine's libSDL3.
#
# Prints what emukeep said, with the home as `~`, and its exit code. Exits with emukeep's own
# code, or 2 when it could not be tried.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
emukeep=$root/target/debug/emukeep
home=$root/target/try-home
fixture=$root/crates/emukeep-core/tests/fixtures/homes/pcsx2-native/home

die() {
    printf 'try-emukeep: %s\n' "$1" >&2
    exit 2
}

put() {
    mkdir -p "$(dirname "$home/$1")"
    cat >"$home/$1"
}

make_home() {
    rm -rf "$home"
    mkdir -p "$home/media" "$home/roms/"{switch,ps3,ps4,wiiu}
    cp -r "$fixture/." "$home/"
    put usr/bin/pcsx2-qt <<<$'#!/bin/sh\nprintf \'pcsx2 stand-in started with:\'\nprintf \' [%s]\' "$@"\necho'
    chmod +x "$home/usr/bin/pcsx2-qt"
    # The first key is what PCSX2.ini already holds, so prune lists it.
    put .config/PCSX2/gamesettings/SLUS-21269_28703748.ini <<<$'[EmuCore/GS]\nupscale_multiplier = 4\nOther = 1'
    put .config/emukeep/emukeep.toml </dev/null
    put .config/emukeep/emulators/pcsx2.toml <<<$'["PCSX2.ini".EmuCore]\nEnableCheats = true'
    put ES-DE/settings/es_settings.xml <<XML
<?xml version="1.0"?>
<string name="MediaDirectory" value="$HOME/media" />
<string name="ROMDirectory" value="$HOME/roms" />
XML
    put ES-DE/gamelists/psx/gamelist.xml <<'XML'
<?xml version="1.0"?>
<alternativeEmulator>
	<label>DuckStation (Standalone)</label>
</alternativeEmulator>
<gameList />
XML
    put 'roms/psx/Game (USA) (Disc 1).chd' <<<disc
    put 'roms/psx/Game (USA) (Disc 2).chd' <<<disc
    put Downloads/wiiu/Game.wua <<<game
    # Old enough to count as a finished download.
    touch -d '2000-01-01' "$home/Downloads/wiiu/Game.wua"
}

fresh=
if [[ ${1-} == --fresh ]]; then
    fresh=1
    shift
fi
(($#)) || die 'name an emukeep command, such as `apply --dry-run`'
command -v bwrap >/dev/null || die "bwrap is needed and is not installed (the bubblewrap package)"
[[ -x $emukeep ]] || die "no emukeep at $emukeep: run \`make build\`"
[[ -z $fresh && -d $home ]] || make_home

# A sandbox that cannot start is not an answer of emukeep's.
sandbox=(bwrap --unshare-all --die-with-parent --new-session --clearenv --ro-bind / / --proc /proc --dev /dev
    --tmpfs /sys --tmpfs /run --tmpfs /tmp --bind "$home" "$HOME" --ro-bind "$emukeep" /tmp/emukeep --dir /tmp/run
    --chdir "$HOME" --setenv HOME "$HOME" --setenv PATH "$HOME/usr/bin" --setenv XDG_RUNTIME_DIR /tmp/run
    --setenv FLATPAK_SYSTEM_DIR /tmp/none)
"${sandbox[@]}" /tmp/emukeep --version >/dev/null || die 'the sandbox does not start here'

code=0
output=$("${sandbox[@]}" /tmp/emukeep "$@" 2>&1 </dev/null) || code=$?
printf '%s\n' "${output//"$HOME"/\~}" "exit $code"
exit "$code"
