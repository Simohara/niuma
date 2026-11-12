#!/bin/sh
# Release build in its own target directory (target/release may be running), then both programs in the main checkout's root, where the user looks for them.
# niuma.exe goes there packed (tools/pack.py): its first run restores the full program in its place.
# Copying fails while the root's niuma.exe is running: quit it from the tray first.
set -e
cd "$(dirname "$0")/.."
cargo build --release -p niuma --target-dir target/dist
python tools/pack.py target/dist/release/niuma.exe target/dist/niuma-packed.exe
root="$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")"
cp target/dist/niuma-packed.exe "$root/niuma.exe"
cp target/dist/release/niuma-holidays.exe "$root/"
echo "copied to $root"
