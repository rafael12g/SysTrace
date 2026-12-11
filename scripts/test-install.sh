#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
export HOME=$temp/home
unset XDG_CONFIG_HOME XDG_STATE_HOME PREFIX
mkdir -p "$HOME" "$temp/rpm"
(cd dist && sha256sum --strict -c SHA256SUMS)
dist/install.sh install
dist/install.sh version
dist/install.sh update
"$HOME/.local/bin/systrace" --json doctor
dist/install.sh uninstall
test ! -e "$HOME/.local/bin/systrace"
cp -r dist "$temp/bad"
printf 'x' >> "$temp"/bad/*x86_64
if "$temp/bad/install.sh" install; then exit 1; fi
test ! -e "$HOME/.local/bin/systrace"
touch "$HOME/.local/bin/systrace"
if dist/install.sh install; then exit 1; fi
dpkg-deb -x dist/*.deb "$temp/deb"
# Alpha artifacts are unsigned. Check both digests and compare the extracted payload.
LC_ALL=C rpm -Kv dist/*.rpm > "$temp/rpm-check" || cat "$temp/rpm-check"
grep -E "Header SHA256 digest: OK" "$temp/rpm-check"
grep -E "Payload SHA256 (ALT )?digest: OK" "$temp/rpm-check"
rpm2cpio dist/*.rpm | (cd "$temp/rpm"; cpio -idm --quiet)
for pkg in rpm deb; do
    "$temp/$pkg/usr/bin/systrace" --version
    cmp target/release/systrace "$temp/$pkg/usr/bin/systrace"
done
