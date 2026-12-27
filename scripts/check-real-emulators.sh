#!/usr/bin/env bash
# Usage: check-real-emulators.sh [target | target=/path/to/build]...
#
# Runs the emukeep of this checkout against the real emulators installed here, each on a decoy home
# where it was never run: `doctor` says apply will start it once, `apply --dry-run` creates nothing,
# `apply` starts it and writes a one-key intent, and a second `apply` changes nothing. The user's
# real emulator folders are listed before and after: any difference fails the check. That detects a
# leak, it does not undo one.
#
# Targets: cemu azahar eden dolphin pcsx2 duckstation retroarch ryubing ppsspp; all of them when
# none is named. A target that is not installed is skipped, or fails when it was named. A path is
# an AppImage, or Ryubing's unpacked `publish` folder; no Flatpak or ~/Applications build of that
# target is then used. Every build a target has is checked, but Ryubing's Flatpak, which has no
# first run, and PPSSPP's when it has an AppImage too, as its intent names one build.
#
# Exits 0 when all that ran passed, 1 on a failure or when nothing ran, 2 on a wrong argument,
# 130 when it was stopped.
#
# EMUKEEP_BIN runs another emukeep, for test-check-real-emulators.sh.
set -uo pipefail

# Read whole before any of it runs, so an edit made during a run cannot change that run.
{
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
emukeep=${EMUKEEP_BIN:-$root/target/debug/emukeep}
real_home=${HOME:?HOME is not set}

ALL=(cemu azahar eden dolphin pcsx2 duckstation retroarch ryubing ppsspp)

# Seconds each step may take. An apply starts each build a target has once, at most 60 s each.
ASK_CAP=60
APPLY_CAP=180
PROOF_CAP=30
GONE_CAP=10
STOP_CAP=30

die() {
    printf 'check-real-emulators: %s\n' "$1" >&2
    exit "${2:-1}"
}

usage() {
    sed -n '2,/^set /{/^set /d;s/^# \{0,1\}//;p}' "${BASH_SOURCE[0]}"
}

# What is known of a target, in these variables:
#   app      its Flatpak app id
#   prefix   how its AppImages in ~/Applications begin, in any case
#   names    the names its process goes by
#   file     its main config, and the format it has
#   section  key  value   what the intent writes: a value the emulator does not default to
#   seeds    `section|key` emukeep writes before the first start and removes after it
describe() {
    seeds=()
    format=ini
    case $1 in
        cemu)
            app=info.cemu.Cemu prefix=cemu names=(Cemu cemu) file=settings.xml format=xml
            section=content key=fullscreen value=true
            seeds=('content|check_update' 'content|mlc_path')
            ;;
        azahar)
            app=org.azahar_emu.Azahar prefix=azahar names=(azahar) file=qt-config.ini
            section=Renderer key=resolution_factor value=2
            seeds=('Miscellaneous|check_for_update_on_start' 'Data%20Storage|use_custom_storage')
            ;;
        eden)
            app=dev.eden_emu.eden prefix=eden names=(eden) file=qt-config.ini
            section=Renderer key=use_vsync value=0
            seeds=('UI|check_for_updates')
            ;;
        dolphin)
            app=org.DolphinEmu.dolphin-emu prefix= names=(dolphin-emu dolphin-emu-nogui)
            file=Dolphin.ini section=Core key=AutoDiscChange value=True
            seeds=('Analytics|PermissionAsked' 'Analytics|Enabled')
            ;;
        pcsx2)
            app=net.pcsx2.PCSX2 prefix=pcsx2 names=(pcsx2-qt) file=PCSX2.ini
            section=EmuCore key=EnableCheats value=true
            ;;
        duckstation)
            app=org.duckstation.DuckStation prefix=duckstation names=(duckstation-qt)
            file=settings.ini section=GPU key=ResolutionScale value=3
            ;;
        retroarch)
            app=org.libretro.RetroArch prefix=retroarch names=(retroarch) file=retroarch.cfg
            section='' key=video_smooth value=true
            ;;
        ryubing)
            app=io.github.ryubing.Ryujinx prefix=ryujinx names=(Ryujinx ryujinx) file=Config.json
            format=json section='' key=show_console value=false
            ;;
        ppsspp)
            app=org.ppsspp.PPSSPP prefix=ppsspp names=(PPSSPPSDL PPSSPPQt ppsspp) file=ppsspp.ini
            section=Graphics key=InternalResolution value=3
            ;;
        *) return 1 ;;
    esac
}

# --- Arguments ---------------------------------------------------------------------------------

selected=()
named=0
declare -A build
for arg in "$@"; do
    case $arg in
        -h | --help)
            usage
            exit 0
            ;;
    esac
    name=${arg%%=*}
    describe "$name" || die "unknown target \`$name\`; the targets are: ${ALL[*]}" 2
    [[ " ${selected[*]-} " != *" $name "* ]] || die "$name is given twice" 2
    if [[ $arg == *=* ]]; then
        path=$(realpath -e -- "${arg#*=}" 2>/dev/null) || die "no build at ${arg#*=}" 2
        [[ $name == ryubing && -f $path && ${path##*/} == Ryujinx ]] && path=${path%/*}
        if [[ -d $path ]]; then
            [[ $name == ryubing && -x $path/Ryujinx ]] ||
                die "$path is a folder: only ryubing takes one, holding Ryujinx" 2
        else
            [[ -x $path ]] || die "$path is not executable" 2
            [[ $name != dolphin ]] || die "dolphin has no AppImage emukeep knows of" 2
        fi
        build[$name]=$path
    fi
    selected+=("$name")
    named=1
done
((named)) || selected=("${ALL[@]}")

for tool in jq gamescope timeout sha256sum; do
    command -v "$tool" >/dev/null || die "$tool is needed and is not installed"
done
[[ -x $emukeep ]] || die "no emukeep at $emukeep: run \`make build\`"
[[ -n ${XDG_RUNTIME_DIR:-} ]] || die "XDG_RUNTIME_DIR is not set: run it from a graphical session"

# --- What runs ---------------------------------------------------------------------------------

flatpak_apps() {
    command -v flatpak >/dev/null || return 0
    timeout "$PROOF_CAP" flatpak ps --columns=application
}

# Prints each name a process of this machine goes by: its command name, its first argument's and
# its executable's.
process_names() {
    local dir comm first exe
    for dir in /proc/[0-9]*; do
        { read -r comm <"$dir/comm"; } 2>/dev/null && printf '%s\n' "$comm"
        { IFS= read -r -d '' first <"$dir/cmdline"; } 2>/dev/null && printf '%s\n' "${first##*/}"
        exe=$(readlink "$dir/exe" 2>/dev/null) && printf '%s\n' "${exe##*/}"
    done
}

refuse_running() {
    local apps processes name one running=()
    apps=$(flatpak_apps) || die "flatpak ps failed, so what runs is not known"
    processes=$(process_names)
    for name in "${selected[@]}"; do
        describe "$name"
        for one in "${names[@]}"; do
            if grep -qxF -- "$one" <<<"$processes" || grep -qxF -- "${one:0:15}" <<<"$processes"; then
                running+=("$name (the process $one)")
                continue 2
            fi
        done
        grep -qxF -- "$app" <<<"$apps" && running+=("$name (the Flatpak $app)")
    done
    if ((${#running[@]})); then
        printf 'already running: %s\n' "${running[@]}" >&2
        die "close it first; nothing was started"
    fi
}

# The processes started for the decoy home $1, told by the HOME they were given.
started_for() {
    local dir
    for dir in /proc/[0-9]*; do
        if grep -qzxF -- "HOME=$1" "$dir/environ" 2>/dev/null; then
            printf '%s\n' "${dir#/proc/}"
        fi
    done
}

# Waits until nothing started for the decoy home $1 is left. What is left after $2 seconds is
# ended and named, and that is a failure.
all_ended() {
    local end=$((SECONDS + $2)) pids pid what=
    while pids=$(started_for "$1") && [[ -n $pids ]]; do
        if ((SECONDS >= end)); then
            for pid in $pids; do
                what+=" $pid ($(tr '\0' ' ' <"/proc/$pid/cmdline" 2>/dev/null))"
            done
            # shellcheck disable=SC2086
            kill -TERM $pids 2>/dev/null
            sleep 3
            pids=$(started_for "$1")
            # shellcheck disable=SC2086
            [[ -z $pids ]] || kill -KILL $pids 2>/dev/null
            printf 'still running, ended by the check:%s\n' "$what"
            return 1
        fi
        sleep 0.2
    done
}

# --- The real home -----------------------------------------------------------------------------

# Every file and link in the emulators' real folders with its size and modification time, and
# every folder by name.
list_real() {
    local config=${XDG_CONFIG_HOME:-$real_home/.config} data=${XDG_DATA_HOME:-$real_home/.local/share}
    local cache=${XDG_CACHE_HOME:-$real_home/.cache} state=${XDG_STATE_HOME:-$real_home/.local/state}
    local base name roots=("$real_home/Applications" "$config/emukeep" "$state/emukeep")
    for base in "$config" "$data" "$cache" "$state"; do
        for name in Cemu azahar-emu eden dolphin-emu PCSX2 duckstation retroarch Ryujinx ppsspp; do
            roots+=("$base/$name")
        done
    done
    roots+=("$real_home/.ppsspp" "$real_home/.dolphin-emu")
    for name in "${ALL[@]}"; do
        describe "$name"
        roots+=("$real_home/.var/app/$app")
    done
    for base in "${roots[@]}"; do
        [[ -e $base ]] || continue
        # A trailing slash follows a folder that is a link.
        find "$base/" \( -type d -printf '%p\n' \) -o -printf '%p\t%s bytes\t%T+\n' || return 1
    done | LC_ALL=C sort
}

# --- One target --------------------------------------------------------------------------------
# Runs in a process of its own, in the variables of `describe`. `home` is its decoy home, `work`
# the folder holding it, and `result` says how it ended.

finish() {
    take_back
    printf '%s\n' "$1" >"$work/result"
    exit 0
}

# $1 is the step that failed, $2 what emukeep or the check said. A step cut short by a stop did not
# fail.
failed() {
    stop_asked
    all_ended "$home" 0 >/dev/null
    printf '%s\n' "$2" >"$work/said"
    finish "failed $1"
}

stop_asked() {
    if ((stopped)); then
        all_ended "$home" 5 >/dev/null
        finish 'stopped'
    fi
}

# Runs a command on the decoy home with only what a session has, within $1 seconds; its output is in
# `said`, and its result is the command's.
on_decoy() {
    local cap=$1 code
    shift
    stop_asked
    local system=${FLATPAK_SYSTEM_DIR:-}
    [[ -z $only_given ]] || system=$work/no-flatpak
    (cd "$home" && exec timeout --foreground -k 10 "$cap" env -i HOME="$home" PATH="$PATH" \
        XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" ${LANG:+LANG="$LANG"} ${system:+FLATPAK_SYSTEM_DIR="$system"} \
        "$@") >"$work/out" 2>"$work/err" </dev/null
    code=$?
    said=$(cat "$work/out" "$work/err")
    ((code != 124 && code != 137)) || said+=$'\n'"(stopped by the check after $cap s)"
    stop_asked
    return "$code"
}

# The target's outcome in the JSON report of the last command, through the jq filter $1.
outcome() {
    jq -r --arg name "$target" ".targets[] | select(.target == \$name) | $1" "$work/out" 2>/dev/null
}

prepare_home() {
    local toml="$home/.config/emukeep/emulators/$target.toml" given=${build[$target]-} image start path
    mkdir -p "$home/Applications" "$home/.local/share" "${toml%/*}" "$work/no-flatpak"
    only_given=$given
    # Builds are copied, not linked: a folder beside one, such as a portable one, is then the
    # decoy's too.
    if [[ -d $given ]]; then
        cp -a --reflink=auto -- "$given" "$home/Applications/publish" || return 1
        rm -rf "$home/Applications/publish/portable" "$home/Applications/publish/Config.json"
    elif [[ -n $given ]]; then
        cp --reflink=auto -- "$given" "$home/Applications/$prefix.AppImage" || return 1
    else
        if [[ -n $prefix ]]; then
            while IFS= read -r -d '' image; do
                cp -L --reflink=auto -- "$image" "$home/Applications/" || return 1
            done < <(find -L "$real_home/Applications" -maxdepth 1 -type f \
                -iname "$prefix*.AppImage" -print0 2>/dev/null)
        fi
        if [[ $target == ryubing ]]; then
            # Its Flatpak has no first run, so it is not shown to emukeep.
            only_given=1
            if [[ -f $real_home/Applications/publish/Ryujinx ]]; then
                cp -a --reflink=auto -- "$real_home/Applications/publish/." "$home/Applications/publish" || return 1
                rm -rf "$home/Applications/publish/portable" "$home/Applications/publish/Config.json"
            fi
        elif [[ -d $real_home/.local/share/flatpak ]]; then
            ln -s "$real_home/.local/share/flatpak" "$home/.local/share/flatpak"
        fi
    fi

    if [[ $target == ppsspp ]]; then
        image=$(find "$home/Applications" -iname '*.AppImage' -print -quit)
        if [[ -n $image ]]; then
            start="command = [\"$image\"]" path="~/.config/ppsspp/PSP/SYSTEM/ppsspp.ini"
        else
            start="flatpak = \"$app\"" path="~/.var/app/$app/config/ppsspp/PSP/SYSTEM/ppsspp.ini"
        fi
        cat >"$toml" <<TOML
first_run = { $start }
[paths]
"$file" = { path = "$path", format = "ini" }
[process]
name = "PPSSPPSDL"
flatpak = "$app"
TOML
    fi
    local quoted=$value
    [[ $target == retroarch || $value == True ]] && quoted="\"$value\""
    if [[ -n $section ]]; then
        printf '["%s".%s]\n%s = %s\n' "$file" "$section" "$key" "$quoted"
    else
        printf '["%s"]\n%s = %s\n' "$file" "$key" "$quoted"
    fi >>"$toml"
}

has_flatpak() {
    [[ -z $only_given ]] && command -v flatpak >/dev/null && on_decoy "$PROOF_CAP" flatpak info "$app"
}

# Whether the target has a build here. emukeep says so for those it finds itself.
installed() {
    if [[ $target == ppsspp ]]; then
        [[ -n $(find "$home/Applications" -iname '*.AppImage' -print -quit) ]] || has_flatpak
        return
    fi
    on_decoy "$ASK_CAP" "$emukeep" apply --dry-run --json
    [[ $(outcome .status) != skipped ]]
}

# Removes the sandbox's test files from the real home, and names in `leaked` those that were there.
take_back() {
    local folder path
    [[ -n $marker ]] || return 0
    for folder in config data cache; do
        path=$real_home/.var/app/$app/$folder/$marker
        if [[ -e $path ]]; then
            rm -f -- "$path"
            leaked+=" $path"
        fi
    done
}

# Writes a file from inside the sandbox, starting no emulator, and looks for it in the decoy home.
prove_sandbox() {
    local folder end wrote=1
    marker=emukeep-check-$BASHPID-$RANDOM
    # shellcheck disable=SC2016 # expanded inside the sandbox
    on_decoy "$PROOF_CAP" flatpak run --command=sh "$app" -c \
        'for d in "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME"; do touch "$d/$1" || exit 1; done' sh "$marker" ||
        wrote=0
    take_back
    [[ -z $leaked ]] || failed 'the sandbox test write' \
        "it landed in the real home, so $target was not started (the test files were removed):$leaked"
    ((wrote)) || failed 'the sandbox test write' "$said"
    for folder in config data cache; do
        [[ -f $home/.var/app/$app/$folder/$marker ]] ||
            failed 'the sandbox test write' "it did not land in $home/.var/app/$app/$folder, so $target was not started"
        rm -f "$home/.var/app/$app/$folder/$marker"
    done
    # Flatpak lists an app for most of a second after it has ended.
    end=$((SECONDS + GONE_CAP))
    while flatpak_apps | grep -qxF -- "$app"; do
        ((SECONDS < end)) || failed 'the sandbox test write' "$app is still listed as running"
        sleep 0.2
        stop_asked
    done
}

# Every config of the target the decoy home holds.
configs() {
    find "$home" -path "$home/Applications" -prune -o -type f -name "$file" -print
}

# The value of a key in a config, or nothing: $1 the config, $2 the section, $3 the key.
value_of() {
    case $format in
        xml) sed -n "s|.*<$3>\(.*\)</$3>.*|\1|p; s|.*<$3 */>.*|(empty)|p" "$1" ;;
        json) jq -r --arg key "$3" 'if has($key) then .[$key] else empty end' "$1" ;;
        ini)
            awk -v section="$2" -v key="$3" '
                /^\[/ { current = $0; gsub(/^\[|\][ \t\r]*$/, "", current); next }
                current == section {
                    at = index($0, "=")
                    if (!at) next
                    name = substr($0, 1, at - 1); held = substr($0, at + 1)
                    gsub(/^[ \t]+|[ \t]+$/, "", name); gsub(/^[ \t"]+|[ \t"\r]+$/, "", held)
                    if (name == key || name == key "\\default" && held == "true")
                        print (held == "" ? "(empty)" : held)
                }' "$1"
            ;;
    esac
}

# The bytes of every file in the folders the configs are in.
config_bytes() {
    local path
    while IFS= read -r path; do
        find "${path%/*}" -type f -print0
    done < <(configs) | sort -zu | xargs -0r sha256sum
}

check() {
    local status path seed held before after changed marker='' leaked=''
    describe "$target"
    prepare_home || failed 'the decoy home' "$(cat "$work/log")"
    installed || finish 'absent'

    on_decoy "$ASK_CAP" "$emukeep" doctor --json
    jq -e --arg name "$target" 'any(.features[] | select(.feature == "apply") | .checks[];
        .target == $name and .name == "files of \($name)"
        and (.detail | contains("apply will start \($name) once")))' "$work/out" >/dev/null 2>&1 ||
        failed 'doctor' "it does not say apply will start $target once:"$'\n'"$said"

    on_decoy "$ASK_CAP" "$emukeep" apply --dry-run --json "$target" || failed 'apply --dry-run' "$said"
    [[ $(outcome '[.changes[] | select(.kind == "first_run")] | length') -gt 0 ]] ||
        failed 'apply --dry-run' "it does not say it would start $target:"$'\n'"$said"
    path=$(configs) || failed 'apply --dry-run' 'the decoy home could not be searched'
    [[ -z $path ]] || failed 'apply --dry-run' "it created $path"$'\n'"$said"

    # Asked of emukeep's own plan, so no Flatpak it would start is missed.
    path=$(outcome '.changes[].path') || failed 'apply --dry-run' "its paths could not be read:"$'\n'"$said"
    if [[ $path == */.var/app/* ]]; then
        prove_sandbox
    fi

    on_decoy "$APPLY_CAP" "$emukeep" apply --json "$target" || failed 'apply' "$said"
    status=$(outcome .status)
    [[ $status == written ]] || failed 'apply' "$target is reported $status, not written:"$'\n'"$said"
    [[ $(outcome '[.changes[] | select(.kind == "first_run")] | length') -gt 0 ]] ||
        failed 'apply' "it does not say it started $target:"$'\n'"$said"
    while IFS= read -r path; do
        # The intent's value is one the emulator does not write itself, so the key must be listed.
        changed=$(jq -r --arg path "$path" \
            '[.targets[].changes[] | select(.kind == "keys" and .path == $path) | .keys[]] | join(" ")' "$work/out")
        [[ -n $changed ]] || failed 'apply' "$key is not among the changes of $path:"$'\n'"$said"
        held=$(value_of "$path" "$section" "$key")
        [[ $held == "$value" ]] || failed 'apply' "$key is \"$held\" in $path, not \"$value\":"$'\n'"$said"
        for seed in ${seeds[@]+"${seeds[@]}"}; do
            held=$(value_of "$path" "${seed%%|*}" "${seed#*|}")
            [[ -z $held ]] || failed 'apply' "the seeded key ${seed#*|} is left in $path, as \"$held\":"$'\n'"$said"
        done
    done < <(outcome '.changes[] | select(.kind == "first_run") | .path')

    before=$(config_bytes)
    on_decoy "$ASK_CAP" "$emukeep" apply --json "$target" || failed 'the second apply' "$said"
    status=$(outcome .status)
    [[ $status == unchanged ]] || failed 'the second apply' "$target is reported $status, not unchanged:"$'\n'"$said"
    after=$(config_bytes)
    [[ $before == "$after" ]] || failed 'the second apply' \
        "files changed:"$'\n'"$(diff <(printf '%s\n' "$before") <(printf '%s\n' "$after"))"
    said=$(all_ended "$home" "$GONE_CAP") || failed 'the end' "$said"
    finish 'passed'
}

# --- The run -----------------------------------------------------------------------------------

refuse_running

base=${XDG_CACHE_HOME:-$real_home/.cache}/emukeep-real-check
mkdir -p "$base" || exit 1
run=$(mktemp -d "$base/run.XXXXXX") || exit 1

list_real >"$run/before" || die "the real emulator folders could not be listed"
printf 'listed %s files and folders of the real home\n' "$(wc -l <"$run/before")"

declare -A pids
stopping=0

# Each target runs in a process group of its own, so what is stopped is what this started. emukeep
# closes its emulator when it is asked to end; whatever is left is found by its decoy home.
stop() {
    stopping=1
    trap '' INT TERM HUP
    printf '\nstopping what the check started\n' >&2
    local name end=$((SECONDS + STOP_CAP))
    for name in "${!pids[@]}"; do
        kill -TERM -- "-${pids[$name]}" 2>/dev/null
    done
    for name in "${!pids[@]}"; do
        while kill -0 "${pids[$name]}" 2>/dev/null && ((SECONDS < end)); do
            sleep 0.2
        done
        kill -KILL -- "-${pids[$name]}" 2>/dev/null
        all_ended "$run/$name/home" 0 >/dev/null
    done
}
trap stop INT TERM HUP

set -m
for target in "${selected[@]}"; do
    ((stopping)) && break
    work=$run/$target home=$run/$target/home
    mkdir -p "$home"
    (
        stopped=$stopping
        trap 'stopped=1' INT TERM HUP
        check
    ) >"$work/log" 2>&1 </dev/null &
    pids[$target]=$!
    # A stop that came since the top of the loop has not seen this one.
    ((!stopping)) || stop
done
set +m
for target in "${!pids[@]}"; do
    wait "${pids[$target]}" 2>/dev/null
done

list_real >"$run/after" || die "the real emulator folders could not be listed again"

passed=0
bad=0
for target in "${selected[@]}"; do
    result=$(cat "$run/$target/result" 2>/dev/null || echo 'failed the check itself')
    case $result in
        passed)
            printf 'passed   %s\n' "$target"
            passed=$((passed + 1))
            rm -rf "${run:?}/$target"
            ;;
        absent)
            if ((named)); then
                printf 'FAILED   %s: it is not installed\n' "$target"
                bad=1
            else
                printf 'skipped  %s: it is not installed\n' "$target"
            fi
            rm -rf "${run:?}/$target"
            ;;
        stopped)
            printf 'stopped  %s: its decoy home is %s\n' "$target" "$run/$target/home"
            bad=1
            ;;
        *)
            printf 'FAILED   %s at %s\n' "$target" "${result#failed }"
            cat "$run/$target/said" "$run/$target/log" 2>/dev/null | sed 's/^/             /'
            printf '         its decoy home is %s\n' "$run/$target/home"
            bad=1
            ;;
    esac
done

if ! difference=$(diff "$run/before" "$run/after"); then
    printf 'FAILED   the real home changed (< before, > after):\n%s\n' "$(grep '^[<>]' <<<"$difference")"
    printf '         both lists are in %s\n' "$run"
    bad=1
else
    printf 'the real home is unchanged\n'
    rm -f "$run/before" "$run/after"
fi
rmdir "$run" "$base" 2>/dev/null

((stopping)) && exit 130
if ((!passed && !bad)); then
    printf 'FAILED   nothing ran\n'
    bad=1
fi
exit "$bad"
}
