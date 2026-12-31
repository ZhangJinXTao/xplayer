#!/bin/bash
# Local checks only. No playback windows, capture, packaging or installation.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ! -f target/Frameworks/libmpv.2.dylib ]]; then
    echo "Run bash scripts/deps.sh before checking Xplayer." >&2
    exit 1
fi
for script in scripts/*.sh tests/*.sh; do
    bash -n "$script"
done
python3 -m py_compile scripts/*.py tests/*.py
MACOSX_DEPLOYMENT_TARGET=14.0 DYLD_LIBRARY_PATH="$PWD/target/Frameworks" \
    cargo test --release --locked
python3 scripts/rust_licenses.py --check
