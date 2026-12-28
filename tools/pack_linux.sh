#!/usr/bin/env bash
# Builds the experimental Linux version and packs it in dist/. Run it on the oldest distribution
# to support: the program asks for a C library at least as recent as the one there.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(cargo metadata --no-deps --format-version 1 --locked |
  grep -oP '"name":"aaru","version":"\K[^"]+')
case $(uname -m) in
  x86_64) arch=x64 ;;
  aarch64) arch=arm64 ;;
  *) arch=$(uname -m) ;;
esac
name="aaru-$version-linux-$arch"
target=${CARGO_TARGET_DIR:-target}

cargo build --release --locked -p aaru

rm -rf "dist/$name"
mkdir -p "dist/$name"
install -m 755 "$target/release/aaru" "dist/$name/aaru"
strip "dist/$name/aaru"
install -m 755 tools/setup_linux.sh "dist/$name/setup.sh"
cp app/assets/logo/aaru.svg "dist/$name/"
cp LICENSE NOTICE.md keys/LICENSE-irminsul "dist/$name/"
cp docs/linux.md "dist/$name/README.md"
tar -C dist --owner=0 --group=0 -czf "dist/$name.tar.gz" "$name"
(cd dist && sha256sum "$name.tar.gz" | tee "$name.tar.gz.sha256")

# What the program needs from the system, to compare with docs/linux.md.
objdump -p "dist/$name/aaru" | grep NEEDED
objdump -T "dist/$name/aaru" | grep -oP 'GLIBC_[0-9.]+' | sort -uV | tail -1
