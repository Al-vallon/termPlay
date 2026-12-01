#!/bin/sh
# termPlay installer entry point. Builds locally then runs `termplay install`.
# No silent dnf; no shell used by termPlay itself.
set -eu
cd "$(dirname "$0")/.."
cargo build --release
exec ./target/release/termPlay install "$@"
