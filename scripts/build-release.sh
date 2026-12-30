#!/usr/bin/env bash
# One-command release build. Produces release/MWToolBox.exe.
#
# Static CRT is passed only to the final binary: applying it to host
# proc-macros makes rustc crash with STATUS_ACCESS_VIOLATION on Windows.
# `cargo rustc -- <flags>` forwards the flags to the target crate only,
# so dependencies keep the dynamic host CRT while the exe links /MT.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# `--locked` keeps the build reproducible against the committed Cargo.lock.
cargo rustc --locked --release --bin MWToolBox -- -C target-feature=+crt-static

mkdir -p release
cp -f target/release/MWToolBox.exe release/MWToolBox.exe

# Fail loudly if the artifact is not a GUI-subsystem binary: a console
# subsystem build would pop a terminal window on every launch.
python - "$ROOT/release/MWToolBox.exe" <<'PY'
import struct, sys
path = sys.argv[1]
data = open(path, "rb").read()
pe = struct.unpack_from("<I", data, 0x3C)[0]
subsystem = struct.unpack_from("<H", data, pe + 24 + 68)[0]
if subsystem != 2:
    sys.exit(f"expected Windows GUI subsystem (2), got {subsystem}")
print(f"PE subsystem = GUI, size = {len(data)/1024/1024:.2f} MiB")
PY

echo "Built: $ROOT/release/MWToolBox.exe"
