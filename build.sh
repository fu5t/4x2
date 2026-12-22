#!/usr/bin/env bash
# Builds the simulation bridge and the Godot project.
#   ./build.sh          Linux library, for running in the editor
#   ./build.sh windows  Windows game in build/windows
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p game/bin
cargo build --release -p client
cp target/release/libclient.so game/bin/
if [[ "${1:-}" == windows ]]; then
	cargo build --release -p client -p server --target x86_64-pc-windows-gnu
	cp target/x86_64-pc-windows-gnu/release/client.dll game/bin/
	mkdir -p build/windows
	godot --headless --path game --import >/dev/null 2>&1
	godot --headless --path game --export-release Windows ../build/windows/PhysicalRealms.exe
	ls -la build/windows
fi
