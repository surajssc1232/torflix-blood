#!/bin/sh
# Build the engine library and put it where `blood build` links it from.
set -e
cd "$(dirname "$0")"
export CARGO_TARGET_DIR="$PWD/target"
cargo build --release --locked "$@"
mkdir -p ../lib
for f in libtorflix_engine.a torflix_engine.lib; do
    if [ -f "target/release/$f" ]; then cp "target/release/$f" ../lib/; fi
done
