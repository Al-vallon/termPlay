#!/bin/sh
# Remove the prefix created by `termplay install`.
# Linux and macOS. On Windows, prefer packaging/uninstall.cmd.
set -eu
cd "$(dirname "$0")/.."
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*)
    bin=./target/release/termplay.exe
    ;;
  *)
    bin=./target/release/termplay
    ;;
esac
if [ ! -x "$bin" ]; then
  echo "No release binary at $bin. Run packaging/install.sh or: cargo build --release" >&2
  exit 1
fi
exec "$bin" uninstall "$@"
