#!/usr/bin/env bash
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

sandbox=(bwrap --unshare-all --die-with-parent --new-session --clearenv --ro-bind / / --proc /proc --dev /dev
    --tmpfs /sys --tmpfs /run --tmpfs /tmp --bind "$home" "$HOME" --ro-bind "$emukeep" /tmp/emukeep --dir /tmp/run
    --chdir "$HOME" --setenv HOME "$HOME" --setenv PATH "$HOME/usr/bin" --setenv XDG_RUNTIME_DIR /tmp/run
    --setenv FLATPAK_SYSTEM_DIR /tmp/none)
"${sandbox[@]}" /tmp/emukeep --version >/dev/null || die 'the sandbox does not start here'

code=0
output=$("${sandbox[@]}" /tmp/emukeep "$@" 2>&1 </dev/null) || code=$?
printf '%s\n' "${output//"$HOME"/\~}" "exit $code"
exit "$code"
