#!/usr/bin/env bash
# Usage: test-check-real-emulators.sh
#
# Shows check-real-emulators.sh passing and failing, on stand-ins: a made-up home, fake emulators,
# a fake gamescope and no Flatpak. Starts nothing real and never reads or writes the user's home.
# The cases run at the same time, but for the one whose stand-in the others would see running.
set -uo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
top=$(mktemp -d)
trap 'rm -rf "$top"' EXIT

# A home at $top/$1 with a fake gamescope, and a Flatpak that has no app and runs none.
stand_in() {
    home=$top/$1
    mkdir -p "$home/bin" "$home/run" "$home/Applications" "$home/.config/Cemu"
    printf 'mine\n' >"$home/.config/Cemu/settings.xml"
    cat >"$home/bin/gamescope" <<'SH'
#!/bin/sh
if [ "$1" = --help ]; then echo '--backend headless'; exit 0; fi
while [ "$1" != -- ]; do shift; done
shift
exec "$@"
SH
    printf '#!/bin/sh\n[ "$1" = ps ]\n' >"$home/bin/flatpak"
    chmod +x "$home/bin/"*
}

# A fake AppImage $1 whose body is stdin. emukeep asks an AppImage's runtime for its version.
emulator() {
    { printf '#!/bin/sh\ncase "$1" in --appimage*) exit 1 ;; esac\n' && cat; } >"$home/Applications/$1.AppImage"
    chmod +x "$home/Applications/$1.AppImage"
}

# Writes a config at its start, as PCSX2 does, then ends.
PCSX2='mkdir -p "$HOME/.config/PCSX2/inis"
printf "[UI]\nSettingsVersion = 1\n[EmuCore]\nEnableCheats = false\n" >"$HOME/.config/PCSX2/inis/PCSX2.ini"'

run() {
    env -i HOME="$home" PATH="$home/bin:/usr/bin:/bin" XDG_RUNTIME_DIR="$home/run" \
        FLATPAK_SYSTEM_DIR="$home/none" "$@" "$root/scripts/check-real-emulators.sh" ${names[@]+"${names[@]}"} \
        >"$home/out" 2>&1
    code=$?
}

# $1 the exit wanted, then each text the output must hold.
expect() {
    local wanted=$1 text
    shift
    [[ $code == "$wanted" ]] || { echo "exit $code, not $wanted"; cat "$home/out"; return 1; }
    for text in "$@"; do
        grep -qF -- "$text" "$home/out" || { echo "does not say: $text"; cat "$home/out"; return 1; }
    done
}

case_passes_and_names_what_is_not_installed() {
    stand_in passes
    emulator pcsx2-Qt <<<"$PCSX2"
    names=()
    run
    expect 0 'passed   pcsx2' 'skipped  cemu' 'the real home is unchanged' || return 1
    [[ ! -e $home/.cache/emukeep-real-check ]] || { echo 'the decoy home was not deleted'; return 1; }
}

case_a_seed_left_behind_fails_and_keeps_the_decoy() {
    stand_in seed
    emulator azahar <<'SH'
printf '[Renderer]\nresolution_factor=1\n' >>"$HOME/.config/azahar-emu/qt-config.ini"
SH
    # An emukeep that forgets to remove a seed.
    cat >"$home/bin/forgetful" <<SH
#!/bin/sh
"$root/target/debug/emukeep" "\$@"
code=\$?
config="\$HOME/.config/azahar-emu/qt-config.ini"
if [ "\$1 \$2" = 'apply --json' ] && [ -f "\$config" ]; then
    printf '[Miscellaneous]\ncheck_for_update_on_start=false\n' >>"\$config"
fi
exit \$code
SH
    chmod +x "$home/bin/forgetful"
    names=(azahar)
    run EMUKEEP_BIN="$home/bin/forgetful"
    expect 1 'FAILED   azahar at apply' 'the seeded key check_for_update_on_start is left' \
        'its decoy home is' || return 1
    [[ -d $(sed -n 's/.*its decoy home is //p' "$home/out") ]] || { echo 'the decoy home is gone'; return 1; }
}

case_a_changed_file_of_the_real_home_fails_though_the_target_passed() {
    stand_in leak
    emulator DuckStation <<SH
mkdir -p "\$HOME/.local/share/duckstation"
printf '[GPU]\nResolutionScale = 1\n' >"\$HOME/.local/share/duckstation/settings.ini"
printf 'changed\n' >"$home/.config/Cemu/settings.xml"
SH
    names=(duckstation)
    run
    expect 1 'passed   duckstation' 'the real home changed' "$home/.config/Cemu/settings.xml"
}

# A sandbox whose writes do not land in the decoy home: the emulator must not be started.
case_a_sandbox_not_proved_is_not_started() {
    stand_in sandbox
    mkdir -p "$home/none/app/org.DolphinEmu.dolphin-emu/current/active/files"
    cat >"$home/bin/flatpak" <<SH
#!/bin/sh
case "\$*" in
    ps*) ;;
    *--command=sh*) printf proof >>"$home/ran" ;;
    run*) printf started >>"$home/ran"; exit 1 ;;
esac
SH
    names=(dolphin)
    run
    expect 1 'FAILED   dolphin at the sandbox test write' 'so dolphin was not started' || return 1
    [[ $(cat "$home/ran") == proof ]] || { echo "it ran: $(cat "$home/ran")"; return 1; }
}

# A sandbox whose writes land in the real home: none of the test files is left there.
case_a_sandbox_that_writes_in_the_real_home_is_not_started_and_is_cleaned() {
    stand_in reaches
    mkdir -p "$home/none/app/org.DolphinEmu.dolphin-emu/current/active/files" \
        "$home/.var/app/org.DolphinEmu.dolphin-emu/"{config,data,cache}
    cat >"$home/bin/flatpak" <<SH
#!/bin/sh
for last; do :; done
case "\$*" in
    ps*) ;;
    *--command=sh*)
        for d in config data cache; do touch "$home/.var/app/org.DolphinEmu.dolphin-emu/\$d/\$last"; done
        printf proof >>"$home/ran"
        ;;
    run*) printf started >>"$home/ran"; exit 1 ;;
esac
SH
    names=(dolphin)
    run
    expect 1 'FAILED   dolphin at the sandbox test write' 'it landed in the real home' || return 1
    [[ $(cat "$home/ran") == proof ]] || { echo "it ran: $(cat "$home/ran")"; return 1; }
    [[ -z $(find "$home/.var" -name 'emukeep-check-*') ]] || { echo 'test files are left'; return 1; }
}

# A stop while the plan is read for a Flatpak must not pass for a plan without one.
case_a_stop_before_the_sandbox_is_proved_starts_nothing() {
    stand_in unproved
    mkdir -p "$home/none/app/org.DolphinEmu.dolphin-emu/current/active/files"
    cat >"$home/bin/flatpak" <<SH
#!/bin/sh
case "\$*" in ps*) ;; run*) printf 'started ' >>"$home/ran"; exit 1 ;; esac
SH
    cat >"$home/bin/jq" <<SH
#!/bin/sh
case "\$*" in *'| .changes[].path'*) : >"$home/reading"; exec /usr/bin/sleep 20 ;; esac
exec /usr/bin/jq "\$@"
SH
    chmod +x "$home/bin/jq"
    local check end=$((SECONDS + 30))
    env -i HOME="$home" PATH="$home/bin:/usr/bin:/bin" XDG_RUNTIME_DIR="$home/run" \
        FLATPAK_SYSTEM_DIR="$home/none" "$root/scripts/check-real-emulators.sh" dolphin >"$home/out" 2>&1 &
    check=$!
    while [[ ! -e $home/reading ]] && ((SECONDS < end)); do sleep 0.1; done
    kill -TERM "$check"
    wait "$check"
    code=$?
    [[ -e $home/reading ]] || { echo 'the plan was never read'; cat "$home/out"; return 1; }
    [[ ! -e $home/ran ]] || { echo "it ran: $(cat "$home/ran")"; return 1; }
    expect 130 'stopped  dolphin'
}

# A stop that comes while a target is being set up reaches that target too.
case_a_stop_between_two_starts_reaches_the_second() {
    stand_in between
    emulator eden <<<'exec /usr/bin/sleep 61'
    emulator DuckStation <<SH
: >"$home/started"
mkdir -p "\$HOME/.local/share/duckstation"
printf '[GPU]\nResolutionScale = 1\n' >"\$HOME/.local/share/duckstation/settings.ini"
SH
    cat >"$home/bin/mkdir" <<'SH'
#!/bin/sh
case "$*" in */duckstation/home) kill -TERM "$PPID" ;; esac
exec /usr/bin/mkdir "$@"
SH
    chmod +x "$home/bin/mkdir"
    names=(eden duckstation)
    run
    [[ ! -e $home/started ]] || { echo 'the second was started'; cat "$home/out"; return 1; }
    expect 130 'stopped  eden' 'stopped  duckstation'
}

case_nothing_installed_fails() {
    stand_in nothing
    names=()
    run
    expect 1 'nothing ran'
}

case_one_named_and_not_installed_fails() {
    stand_in named
    names=(retroarch)
    run
    expect 1 'FAILED   retroarch: it is not installed'
}

case_one_that_already_runs_is_refused_and_left_running() {
    stand_in running
    cp /usr/bin/sleep "$home/PPSSPPSDL"
    "$home/PPSSPPSDL" 60 &
    local pid=$! alive=0
    names=(ppsspp)
    run
    kill -0 "$pid" 2>/dev/null && alive=1
    kill "$pid"
    ((alive)) || { echo 'it was closed'; return 1; }
    expect 1 'already running: ppsspp' 'nothing was started'
}

# Ctrl-C ends the emulator the check started, and no other process of the same program.
case_ctrl_c_stops_what_it_started_and_nothing_else() {
    stand_in stop
    emulator eden <<'SH'
printf '%s' "$$" >"$HOME/pid"
exec /usr/bin/sleep 61
SH
    /usr/bin/sleep 62 &
    local other=$! check pid='' end=$((SECONDS + 30)) alive=0
    set -m
    # A job in the background is started with SIGINT ignored, which a terminal's is not.
    env --default-signal=INT -i HOME="$home" PATH="$home/bin:/usr/bin:/bin" XDG_RUNTIME_DIR="$home/run" \
        FLATPAK_SYSTEM_DIR="$home/none" "$root/scripts/check-real-emulators.sh" eden >"$home/out" 2>&1 &
    check=$!
    set +m
    while [[ -z $pid ]] && ((SECONDS < end)); do
        pid=$(cat "$home"/.cache/emukeep-real-check/run.*/eden/home/pid 2>/dev/null)
        sleep 0.1
    done
    kill -INT -- "-$check"
    wait "$check"
    code=$?
    kill -0 "$other" 2>/dev/null && alive=1
    kill "$other"
    [[ -n $pid ]] || { echo 'the emulator never started'; cat "$home/out"; return 1; }
    [[ ! -e /proc/$pid ]] || { echo "the emulator $pid still runs"; kill "$pid"; return 1; }
    ((alive)) || { echo 'it stopped a process it did not start'; return 1; }
    expect 130 'stopping what the check started' 'stopped  eden'
}

[[ -x $root/target/debug/emukeep ]] || { echo 'run `make build` first' >&2; exit 1; }
cases=$(declare -F | sed -n 's/^declare -f \(case_\)/\1/p')
alone=case_one_that_already_runs_is_refused_and_left_running
for one in $cases; do
    [[ $one == "$alone" ]] || ("$one" >"$top/$one.log" 2>&1; echo $? >"$top/$one.code") &
done
wait
("$alone" >"$top/$alone.log" 2>&1; echo $? >"$top/$alone.code")
bad=0
for one in $cases; do
    if [[ $(cat "$top/$one.code") == 0 ]]; then
        printf 'ok      %s\n' "${one#case_}"
    else
        printf 'FAILED  %s\n' "${one#case_}"
        sed 's/^/        /' "$top/$one.log"
        bad=1
    fi
done
exit "$bad"
