#!/usr/bin/env bash
# Read-only evidence for the library actually mapped by the running game process.
set -u
export LC_ALL=C
usage() { echo "Usage: $0 SERIAL EXPECTED_SHA256 [PACKAGE]" >&2; exit 3; }
[[ $# == 2 || $# == 3 ]] || usage
serial=$1 expected=${2,,} package=${3:-io.github.zoofcmd.armorizon.dev}
[[ -n $serial && $serial != -* && $serial =~ ^[A-Za-z0-9._:-]+$ ]] || usage
[[ $expected =~ ^[0-9a-f]{64}$ ]] || usage
[[ $package =~ ^[A-Za-z][A-Za-z0-9_]*(\.[A-Za-z][A-Za-z0-9_]*)+$ ]] || usage

# Values sent through adb shell must be restricted, since adb joins its arguments.
pid_output=$(adb -s "$serial" shell pidof "$package" 2>&1)
status=$?
pid_output=${pid_output//$'\r'/}
if (( status != 0 )); then
  if (( status == 1 )) && [[ -z $pid_output ]]; then
    echo "NO_PID: $package is not running" >&2
    exit 2
  fi
  echo "ERROR: adb pidof failed: $pid_output" >&2
  exit 3
fi
if [[ -z $pid_output ]]; then
  echo "NO_PID: $package is not running" >&2
  exit 2
fi
if [[ ! $pid_output =~ ^[0-9]+$ ]]; then
  echo "ERROR: expected exactly one PID, got: $pid_output" >&2
  exit 3
fi
pid=$pid_output
if ! maps=$(adb -s "$serial" shell run-as "$package" cat "/proc/$pid/maps"); then
  echo "ERROR: cannot read maps via run-as (debuggable package required)" >&2
  exit 3
fi
declare -A candidates=()
while IFS= read -r line; do
  line=${line%$'\r'}
  # maps has five metadata fields followed by an optional path.
  if [[ $line =~ ^[^[:space:]]+[[:space:]]+[^[:space:]]+[[:space:]]+[^[:space:]]+[[:space:]]+[^[:space:]]+[[:space:]]+[^[:space:]]+[[:space:]]+(/[^[:space:]]+)$ ]]; then
    path=${BASH_REMATCH[1]}
    # Forbid shell metacharacters and traversal, including device-provided paths.
    [[ $path =~ ^/[A-Za-z0-9._/~+=@-]+$ && /$path/ != *'/../'* && /$path/ != *'/./'* ]] || continue
    if [[ $path == "/data/user/0/$package/files/game-lib/"* || $path == "/data/data/$package/files/game-lib/"* ]]; then
      name=${path##*/}
      if [[ ${path%/*} == */files/game-lib && $name =~ ^[A-Za-z0-9_][A-Za-z0-9._-]*\.so$ ]]; then
        candidates["$path"]=downloaded
      fi
    elif [[ $path == /data/app/*/lib/*/libhorizon_game.so ]]; then
      candidates["$path"]=bundled
    fi
  fi
done <<< "$maps"
if (( ${#candidates[@]} != 1 )); then
  echo "ERROR: expected one distinct supported game library mapping; found ${#candidates[@]}" >&2
  exit 3
fi
for path in "${!candidates[@]}"; do source=${candidates[$path]}; done
if ! sum_output=$(adb -s "$serial" shell run-as "$package" sha256sum "$path"); then
  echo "ERROR: cannot hash mapped library via run-as" >&2
  exit 3
fi
sum_output=${sum_output//$'\r'/}
if [[ ! $sum_output =~ ^([0-9a-fA-F]{64})[[:space:]] ]]; then
  echo "ERROR: invalid sha256sum output" >&2
  exit 3
fi
actual=${BASH_REMATCH[1],,}
printf 'pid: %s\nsource: %s\npath: %s\nsha256: %s\nexpected: %s\n' "$pid" "$source" "$path" "$actual" "$expected"
if [[ $actual != "$expected" ]]; then
  echo "MISMATCH"
  exit 1
fi
echo "MATCH"
