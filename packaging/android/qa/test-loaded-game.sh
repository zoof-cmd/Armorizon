#!/usr/bin/env bash
set -euo pipefail
dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
cat > "$tmp/adb" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
[[ $1 == -s && $2 == test-serial && $3 == shell ]] || exit 99
shift 3
case "$1" in
  pidof)
    [[ $# == 2 && $2 == io.github.zoofcmd.armorizon.dev ]] || exit 98
    [[ $SCENARIO != no_pid ]] || exit 1
    echo 123
    ;;
  run-as)
    [[ $2 == io.github.zoofcmd.armorizon.dev ]] || exit 97
    if [[ $3 == cat && $4 == /proc/123/maps && $# == 4 ]]; then
      case "$SCENARIO" in
        bundled|mismatch) path=/data/app/~~abc/io.github.zoofcmd.armorizon.dev-abc/lib/arm64/libhorizon_game.so ;;
        downloaded|ambiguous) path=/data/user/0/io.github.zoofcmd.armorizon.dev/files/game-lib/nightly-test.so ;;
        unsafe) path='/data/user/0/io.github.zoofcmd.armorizon.dev/files/game-lib/$(bad).so' ;;
      esac
      printf '1234-5678 r-xp 00000000 00:01 123 %s\r\n' "$path"
      printf '5678-9876 r--p 00001000 00:01 123 %s\r\n' "$path"
      if [[ $SCENARIO == ambiguous ]]; then
        printf '9876-abcd r-xp 00000000 00:01 123 /data/app/~~abc/package/lib/arm64/libhorizon_game.so\n'
      fi
    elif [[ $3 == sha256sum && $# == 4 ]]; then
      printf '%064d  %s\n' 0 "$4"
    else exit 96
    fi
    ;;
  *) exit 95 ;;
esac
EOF
chmod +x "$tmp/adb"
export PATH="$tmp:$PATH"
zero=$(printf '%064d' 0)
one=$(printf '%064d' 1)
run_case() {
  local scenario=$1 hash=$2 expected_status=$3 expected_text=$4 output status=0
  output=$(SCENARIO=$scenario bash "$dir/verify-loaded-game.sh" test-serial "$hash" 2>&1) || status=$?
  if [[ $status != "$expected_status" || $output != *"$expected_text"* ]]; then
    printf 'FAIL %s (status %s): %s\n' "$scenario" "$status" "$output" >&2
    exit 1
  fi
  printf 'PASS %s\n' "$scenario"
}
run_case bundled "$zero" 0 'source: bundled'
run_case downloaded "$zero" 0 'source: downloaded'
run_case mismatch "$one" 1 'MISMATCH'
run_case no_pid "$zero" 2 'NO_PID'
run_case unsafe "$zero" 3 'found 0'
run_case ambiguous "$zero" 3 'found 2'
