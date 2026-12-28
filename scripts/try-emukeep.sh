#!/usr/bin/env bash
# Usage: try-emukeep.sh [--fresh] <emukeep arguments>...
#
# Runs the emukeep of this checkout as its user would, on a throwaway home: PCSX2 as a stand-in
# that prints how it was started, its settings and a game's, an intent, ES-DE with a two-disc game,
# and a Wii U download. The home is target/try-home. It is kept between runs, so one command can
# be tried after another; --fresh makes it anew.
#
# emukeep gets no variable of this session and a PATH that holds only the stand-ins, so it starts no
# real program and finds no real home. It still sees the pads connected here and what runs, so a
# running PCSX2 makes it refuse. `update` and `check-update` are refused: they download an emulator
# and start it.
#
# Prints what emukeep said, with the throwaway home as `~`, and its exit code. Exits with emukeep's own code, or 2 when the command is not one to try here.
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
    mkdir -p "$home/run" "$home/media" "$home/roms/"{switch,ps3,ps4,wiiu}
    cp -r "$fixture/." "$home/"
    put usr/bin/pcsx2-qt <<<$'#!/bin/sh\nprintf \'pcsx2 stand-in started with:\'\nprintf \' [%s]\' "$@"\necho'
    chmod +x "$home/usr/bin/pcsx2-qt"
    # The first key is what PCSX2.ini already holds, so prune lists it.
    put .config/PCSX2/gamesettings/SLUS-21269_28703748.ini <<<$'[EmuCore/GS]\nupscale_multiplier = 4\nOther = 1'
    put .config/emukeep/emukeep.toml </dev/null
    put .config/emukeep/emulators/pcsx2.toml <<<$'["PCSX2.ini".EmuCore]\nEnableCheats = true'
    put ES-DE/settings/es_settings.xml <<XML
<?xml version="1.0"?>
<string name="MediaDirectory" value="$home/media" />
<string name="ROMDirectory" value="$home/roms" />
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
for arg in "$@"; do
    case $arg in
        update | check-update) die "\`$arg\` downloads and starts a real emulator, so it is not tried here" ;;
    esac
done
[[ -x $emukeep ]] || die "no emukeep at $emukeep: run \`make build\`"
[[ -z $fresh && -d $home ]] || make_home

cd "$home"
code=0
env -i HOME="$home" PATH="$home/usr/bin" XDG_RUNTIME_DIR="$home/run" FLATPAK_SYSTEM_DIR="$home/none" \
    "$emukeep" "$@" >"$home/run/output" 2>&1 </dev/null || code=$?
output=$(<"$home/run/output")
printf '%s\n' "${output//"$home"/\~}" "exit $code"
exit "$code"
