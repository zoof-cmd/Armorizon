# Loaded game library QA

After manually pressing **Play**, while the game is running:

```sh
bash packaging/android/qa/verify-loaded-game.sh SERIAL EXPECTED_SHA256 [PACKAGE]
```

`PACKAGE` defaults to `io.github.zoofcmd.armorizon.dev`. Requires `adb`, a
debuggable package supporting `run-as`, and `sha256sum` on the device. The
script obtains a single PID with `pidof`, reads only `/proc/<pid>/maps` via
`run-as`, identifies a mapped bundled `libhorizon_game.so` or a downloaded
`files/game-lib/<name>.so`, and hashes that mapped file via `run-as`. It does
not inspect accounts, logcat, or other application files. Input and mapped
paths are restricted before being sent to the device shell.

Exit codes: `0` match, `1` mismatch, `2` no process, `3` usage, access,
ambiguity, unsupported mapping or other error. The path and digest are
observations at separate instants: process termination or file replacement
can invalidate the evidence. Deleted mappings, APK-internal mappings,
multiple PIDs or multiple distinct candidate paths are not supported and
fail closed. A release package usually cannot use `run-as`.

Run local tests without a device:

```sh
bash packaging/android/qa/test-loaded-game.sh
```
