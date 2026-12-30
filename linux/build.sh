#!/bin/sh
# Compila o app e gera o .deb e o .tar.gz em dist/. Requer Rust com o alvo
# x86_64-pc-windows-gnu, MinGW-w64, Python, dpkg-deb e os pacotes -dev listados no README.
# A glibc do sistema em que ele roda vira a mínima: para distribuir, use o Ubuntu 22.04.
set -eu
umask 022
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
target=${CARGO_TARGET_DIR:-$PWD/target}
name=SimRacing-Analysis-$version-linux-x86_64

cargo build --release --locked -p simracing-analysis
cargo build --release --locked -p sra-bridge --bin sra-bridge --target x86_64-pc-windows-gnu

out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
files=$out/$name
mkdir -p "$files" dist
install -m 755 "$target/release/simracing-analysis" linux/simracing-analysis-game linux/install.sh "$files/"
install -m 644 "$target/x86_64-pc-windows-gnu/release/sra-bridge.exe" "$files/bridge.exe"
install -m 644 linux/simracing-analysis.desktop "$files/"
install -m 644 crates/app/assets/icone.png "$files/simracing-analysis.png"
python3 -I instalador/licencas.py "$out/crates.txt" x86_64-unknown-linux-gnu
for f in LICENSE crates/core/data/CREDITOS.md crates/app/assets/m4gt3/CREDITOS.md \
    crates/app/src/ui/LICENSE crates/app/assets/Inter-LICENSE.txt "$out/crates.txt"; do
    printf '\n======== %s ========\n\n' "$(echo "$f" | sed "s|^$out/||")"
    cat "$f"
done > "$files/LICENSES.txt"
# No .deb, a libxdo vem do sistema; no .tar.gz, vai junto (ver crates/app/build.rs).
cp -L "$(ldd "$files/simracing-analysis" | awk '/libxdo/ { print $3 }')" "$files/libxdo.so.3"
{ printf '\n======== libxdo ========\n\n'; cat /usr/share/doc/libxdo3/copyright; } >> "$files/LICENSES.txt"
tar -C "$out" --owner=0 --group=0 -czf "dist/$name.tar.gz" "$name"

deb=$out/deb
lib=$deb/usr/lib/simracing-analysis
mkdir -p "$deb/DEBIAN" "$lib" "$deb/usr/bin"
install -m 755 "$files/simracing-analysis" "$files/simracing-analysis-game" "$lib/"
install -m 644 "$files/bridge.exe" "$lib/"
ln -s ../lib/simracing-analysis/simracing-analysis ../lib/simracing-analysis/simracing-analysis-game "$deb/usr/bin/"
install -Dm 644 "$files/simracing-analysis.desktop" "$deb/usr/share/applications/simracing-analysis.desktop"
install -Dm 644 "$files/simracing-analysis.png" "$deb/usr/share/icons/hicolor/256x256/apps/simracing-analysis.png"
install -Dm 644 "$files/LICENSES.txt" "$deb/usr/share/doc/simracing-analysis/copyright"
glibc=$(objdump -T "$lib/simracing-analysis" | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -1 | cut -d_ -f2)
cat > "$deb/DEBIAN/control" <<EOF
Package: simracing-analysis
Version: $version
Architecture: amd64
Maintainer: Rafael Felps <RafaelFelps@users.noreply.github.com>
Installed-Size: $(du -sk "$deb/usr" | cut -f1)
Depends: libc6 (>= $glibc), libwebkit2gtk-4.1-0, libgtk-3-0 | libgtk-3-0t64, libxdo3, libgl1, libegl1, libxkbcommon-x11-0, libx11-xcb1, libxcursor1, libxi6
Section: utils
Priority: optional
Homepage: https://github.com/RafaelFelps/simracing-analysis
Description: Telemetria, análise de voltas e overlay para simuladores
 Grava a telemetria do Le Mans Ultimate, do Assetto Corsa EVO, do Assetto Corsa
 e do Automobilista 2 rodando no Proton, e mostra onde você perde tempo.
EOF
dpkg-deb --root-owner-group -Zxz --build "$deb" "dist/$name.deb" >/dev/null
cd dist
sha256sum "$name.deb" "$name.tar.gz"
