#!/usr/bin/env bash
# Install from an inspected release directory, or explicitly fetch one pinned release.
set -euo pipefail
version=0.1.0-alpha.1
prefix=${PREFIX:-"$HOME/.local"}
[[ $prefix = /* && $prefix != / ]] || { echo "Use an absolute prefix other than /" >&2; exit 2; }
arch=$(uname -m)
[[ $arch == x86_64 ]] || { echo 'No validated binary for this architecture' >&2; exit 1; }
file=systrace-v$version-linux-$arch
bin=$prefix/bin/systrace
state=$prefix/share/systrace
action=${1:-install}
matches_install() {
    [[ -f $bin && ! -L $bin && -f $state/sha256 ]] &&
        [[ $(sha256sum < "$bin" | cut -d' ' -f1) == "$(cat "$state/sha256")" ]]
}
case "$action" in
    uninstall)
        matches_install || { echo 'No managed, unmodified installation here' >&2; exit 1; }
        rm -- "$bin" "$state/sha256" "$state/version" "$state/LICENSE" "$state/THIRD_PARTY.txt"
        rmdir "$state" 2>/dev/null || true
        echo 'Removed SysTrace. User configuration and recordings preserved.'
        exit 0 ;;
    version) matches_install && cat "$state/version" || exit 1; exit 0 ;;
    install|update|download) ;;
    *) echo "Usage: $0 [install|update|download|version|uninstall] [release-dir]" >&2; exit 2 ;;
esac
if [[ -e $bin || -L $bin ]]; then
    matches_install || { echo "Refusing to overwrite unmanaged $bin" >&2; exit 1; }
fi
temp=$(mktemp -d)
stage=
cleanup() { rm -rf -- "$temp"; if [[ -n $stage ]]; then rm -f -- "$stage"; fi; }
trap cleanup EXIT
if [[ $action == download ]]; then
    for f in "$file" SHA256SUMS LICENSE THIRD_PARTY.txt; do
        curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
            "https://github.com/rafael12g/SysTrace/releases/download/v$version/$f" -o "$temp/$f"
    done
else
    source_dir=${2:-"$(dirname -- "$0")"}
    cp -- "$source_dir"/{"$file",SHA256SUMS,LICENSE,THIRD_PARTY.txt} "$temp/"
fi
for f in "$file" LICENSE THIRD_PARTY.txt; do
    digest=$(awk -v name="$f" '$2 == name {print $1}' "$temp/SHA256SUMS")
    [[ $digest =~ ^[0-9a-f]{64}$ ]] || { echo "Missing or ambiguous checksum for $f" >&2; exit 1; }
    printf '%s  %s\n' "$digest" "$f" | (cd "$temp"; sha256sum --check --strict -)
done
mkdir -p -- "$prefix/bin" "$state"
stage=$(mktemp "$prefix/bin/.systrace.XXXXXXXX")
install -m 755 "$temp/$file" "$stage"
"$stage" --version | grep -Fx "systrace $version"
install -m 644 "$temp"/{LICENSE,THIRD_PARTY.txt} "$state/"
mv -T -- "$stage" "$bin"
sha256sum < "$bin" | cut -d' ' -f1 > "$state/sha256"
printf '%s\n' "$version" > "$state/version"
printf 'Installed %s\n' "$bin"
