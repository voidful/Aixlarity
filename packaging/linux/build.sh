#!/bin/sh
# Puts a Debian package of Aixlarity into a folder:
#
#   packaging/linux/build.sh target/release/aixlarity dist
#
# It holds the program, an icon and an entry for the menu. The window is one of a
# Chromium browser without tabs, or a tab in the user's own browser, see
# `crates/aixlarity-cli/src/desktop.rs`. So there is no browser to bring along.
set -eu
[ $# = 2 ] || { echo "usage: $0 <aixlarity program> <folder>" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
version=$("$1" --version | cut -d' ' -f2)
debian=$(dpkg --print-architecture)
arch=$debian
[ "$arch" != amd64 ] || arch=x64
# A program runs only where the C library is at least as new as where it was built.
glibc=$(objdump -T "$1" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -n 1 | cut -d_ -f2)

root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
chmod 755 "$root"
install -Dm755 "$1" "$root/usr/bin/aixlarity"
install -Dm644 "$here/aixlarity.desktop" "$root/usr/share/applications/aixlarity.desktop"
install -Dm644 "$here/../../docs/assets/aixlarity-icon-512.png" \
	"$root/usr/share/icons/hicolor/512x512/apps/aixlarity.png"
mkdir -p "$root/usr/share/doc/aixlarity-app"
cat >"$root/usr/share/doc/aixlarity-app/copyright" <<EOF
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Source: https://github.com/voidful/Aixlarity

Files: *
Copyright: the authors of Aixlarity
License: Apache-2.0
 On Debian systems the text is in /usr/share/common-licenses/Apache-2.0.
EOF

# The older IDE is the package `aixlarity` and has a program of the same name.
mkdir "$root/DEBIAN"
cat >"$root/DEBIAN/control" <<EOF
Package: aixlarity-app
Version: $version
Architecture: $debian
Maintainer: voidful <voidful@users.noreply.github.com>
Homepage: https://aixlarity.com
Section: devel
Priority: optional
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: libc6 (>= $glibc), git, bubblewrap, socat, procps, xdg-utils
Conflicts: aixlarity
Replaces: aixlarity
Description: Many coding agents on one project
 Aixlarity splits a wish into tickets, lets agents work on them side by side,
 checks every result in a clean copy, and shows all of it on one screen.
EOF

package=$out/Aixlarity-app-linux-$arch.deb
dpkg-deb --root-owner-group --build "$root" "$package" >/dev/null
echo "$package"
