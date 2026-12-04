#!/usr/bin/env bash
# Package a locally verified release binary for Debian-family systems.
set -euo pipefail
export LC_ALL=C
if [[ $# != 3 || ! $2 =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-exp\.(0|[1-9][0-9]*))?$ ]]; then
    echo 'Usage: build-deb.sh VERIFIED_BINARY VERSION NEW_OUTPUT.deb' >&2
    exit 2
fi
binary=$1
version=${2/-exp./~exp.}
output=$3
if [[ ! -f $binary || ! -x $binary || $output != *.deb || -e $output || -L $output ]]; then
    echo 'Expected an executable ELF binary and a new .deb output path.' >&2
    exit 2
fi
if ! readelf -hW "$binary" | grep -Eq 'Machine:[[:space:]]+Advanced Micro Devices X86-64[[:space:]]*$'; then
    echo 'Only Linux x86-64 ELF binaries are supported.' >&2
    exit 2
fi
libc=$(readelf --version-info --wide "$binary" | grep -Eo 'GLIBC_[0-9]+\.[0-9]+(\.[0-9]+)?' | sed 's/^GLIBC_//' | sort -V | tail -n 1)
libs=$(readelf -dW "$binary" | sed -n 's/^.*library: \[\([^]]*\)\].*$/\1/p')
if [[ -z $libc || -z $libs ]] || grep -qvE '^(libc\.so\.6|libm\.so\.6|libgcc_s\.so\.1|libpthread\.so\.0|libdl\.so\.2|librt\.so\.1|ld-linux-x86-64\.so\.2)$' <<<"$libs"; then
    echo 'Expected a glibc build with GMP/MPFR statically linked and no other dynamic libraries.' >&2
    exit 2
fi
depends="libc6 (>= $libc)"
if grep -Fqx 'libgcc_s.so.1' <<<"$libs"; then depends+=', libgcc-s1'; fi
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)
install -d -m 755 "$root/DEBIAN" "$root/usr/bin" "$root/usr/share/doc/kalker-toolkit"
chmod 755 "$root"
install -m 755 -- "$binary" "$root/usr/bin/kalker-toolkit"
install -m 644 -- "$repo/LICENSE" "$root/usr/share/doc/kalker-toolkit/copyright"
printf '%s\n' \
    'Package: kalker-toolkit' \
    "Version: $version" \
    'Section: math' \
    'Priority: optional' \
    'Architecture: amd64' \
    'Maintainer: Local Kalker Toolkit build <local@localhost>' \
    "Depends: $depends" \
    'Homepage: https://github.com/3gauss14/kalker' \
    'Description: command-line scientific calculator (Toolkit fork)' \
    ' Interactive calculator with complex arithmetic and user-defined functions.' \
    > "$root/DEBIAN/control"
chmod 644 "$root/DEBIAN/control"
dpkg-deb --root-owner-group --build "$root" "$output"
