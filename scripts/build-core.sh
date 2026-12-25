#!/bin/sh
# Builds the Rust core as build/lib/libamiga.a (and macamiga-cli).
#   scripts/build-core.sh              this Mac's architecture
#   PROFILE=quick scripts/build-core.sh  the same, in seconds, and a little slower to run
#   UNIVERSAL=1 scripts/build-core.sh  Apple silicon and Intel
set -e
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=26.0
mkdir -p build/lib build/bin
if [ -n "$UNIVERSAL" ]; then
    for t in aarch64-apple-darwin x86_64-apple-darwin; do cargo build --release --target $t -p amiga-ffi -p macamiga-cli; done
    lipo -create target/aarch64-apple-darwin/release/libamiga.a target/x86_64-apple-darwin/release/libamiga.a -output build/lib/libamiga.new
    lipo -create target/aarch64-apple-darwin/release/macamiga-cli target/x86_64-apple-darwin/release/macamiga-cli -output build/bin/macamiga-cli
else
    PROFILE=${PROFILE:-release}
    cargo build --profile "$PROFILE" -p amiga-ffi -p macamiga-cli
    cp "target/$PROFILE/libamiga.a" build/lib/libamiga.new
    cp "target/$PROFILE/macamiga-cli" build/bin/
fi
# SwiftPM doesn't notice when a library it links changes, so make it link again.
if cmp -s build/lib/libamiga.new build/lib/libamiga.a; then
    rm build/lib/libamiga.new
else
    mv build/lib/libamiga.new build/lib/libamiga.a
    rm -f .build/out/Products/*/MacAmiga .build/out/Products/*/macamiga-mcp
    rm -rf .build/out/Products/*/*.xctest
fi
