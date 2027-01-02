#!/usr/bin/env bash
# Makes the download for players on Windows: DragonMMO-windows.zip in the folder that it is given. It runs in Git Bash
# and needs `cargo install --locked cargo-about --features cli`.
set -euo pipefail
mkdir -p "${1:?Which folder is it for?}"
out=$(cd "$1" && pwd)
cd "$(dirname "$0")/.."
game=$out/DragonMMO
rm -rf "$game" "$out/DragonMMO-windows.zip"
mkdir -p "$game/assets" "$game/licences"

# Without what only developers need, and with the C library inside, so that it also starts on a PC that doesn't have the
# one of Visual C++.
RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --locked -p client --no-default-features --target-dir "$out/build"
cp "$out/build/release/client.exe" "$game/DragonMMO.exe"

# The large assets stay out. The game gets them when it starts.
cp -r assets/data assets/fonts assets/packs.ron "$game/assets/"

cp LICENSE "$game/licences/DragonMMO.txt"
cp assets/fonts/Rubik-OFL.txt "$game/licences/Rubik.txt"
cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$game/licences/Rust.html"
(cd crates/client && cargo about generate --locked --no-default-features --fail -c ../../download/about.toml ../../download/about.hbs -o "$game/licences/libraries.html")

{ cat download/README.txt; echo; git log -1 --format='Version of %cd, %h' --date=format:'%d %B %Y'; } | sed 's/\r*$/\r/' > "$game/README.txt"
(cd "$out" && "${SYSTEMROOT:?This makes the download for Windows, on Windows}/System32/tar.exe" -a -cf DragonMMO-windows.zip DragonMMO)
ls -l "$out/DragonMMO-windows.zip"
