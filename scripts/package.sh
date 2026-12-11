#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -m) == x86_64 ]]
# Keep local workspace and Cargo registry paths out of panic strings.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/builder --remap-path-prefix=$PWD=/src"
cargo build --release --locked
binary=target/release/systrace
version=$("$binary" --version | cut -d' ' -f2)
[[ $version == 0.1.0-alpha.1 ]]
name=systrace-v$version-linux-x86_64
mkdir -p dist
install -m755 "$binary" "dist/$name"
cp LICENSE THIRD_PARTY.txt scripts/install.sh dist/
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
base=$temp/deb
mkdir -p "$base/DEBIAN"
install -Dm755 "$binary" "$base/usr/bin/systrace"
install -Dm644 -t "$base/usr/share/doc/systrace" LICENSE THIRD_PARTY.txt
glibc=$(readelf --version-info "$binary" | grep -oE 'GLIBC_[0-9.]+' | cut -d_ -f2 | sort -V | tail -1)
cat > "$base/DEBIAN/control" <<CONTROL
Package: systrace
Version: 0.1.0~alpha.1-1
Architecture: amd64
Maintainer: rafael12g <183065918+rafael12g@users.noreply.github.com>
Description: Local Linux performance and energy monitor
Depends: libc6 (>= $glibc), libgcc-s1
CONTROL
dpkg-deb --root-owner-group --build "$base" "dist/$name.deb"
mkdir -p "$temp"/{SOURCES,BUILD,RPMS,SPECS,SRPMS}
cp "$binary" LICENSE THIRD_PARTY.txt "$temp/SOURCES/"
rpmbuild --define "_topdir $temp" -bb packaging/systrace.spec
cp "$temp"/RPMS/x86_64/*.rpm "dist/$name.rpm"
(cd dist && sha256sum "$name" "$name.deb" "$name.rpm" LICENSE THIRD_PARTY.txt install.sh > SHA256SUMS)
