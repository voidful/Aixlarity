#!/bin/sh
# Puts Aixlarity.app and a disk image of it into a folder:
#
#   packaging/macos/build.sh target/release/aixlarity dist
#
# Needs only Apple's command line tools. Without CODESIGN_IDENTITY the signature is
# "ad hoc": the app runs where it was built, and macOS warns about a downloaded one.
set -eu
[ $# = 2 ] || { echo "usage: $0 <aixlarity program> <folder>" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
version=$("$1" --version | cut -d' ' -f2)
arch=$(lipo -archs "$1")

app=$out/Aixlarity.app
local_preview=0
if [ "${AIXLARITY_LOCAL_PREVIEW:-}" = 1 ]; then
	local_preview=1
	app="$out/Aixlarity Local.app"
fi
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Helpers" "$app/Contents/Resources"
sed "s/VERSION/$version/" "$here/Info.plist" >"$app/Contents/Info.plist"
if [ "$local_preview" = 1 ]; then
	plutil -replace CFBundleIdentifier -string ai.aixlarity.app.localpreview "$app/Contents/Info.plist"
	plutil -replace CFBundleName -string "Aixlarity Local" "$app/Contents/Info.plist"
fi
plutil -lint -s "$app/Contents/Info.plist"
cp "$1" "$app/Contents/Helpers/aixlarity"
cp "$here/Aixlarity.icns" "$app/Contents/Resources/Aixlarity.icns"
plutil -lint -s "$here/zh-Hant.lproj/Localizable.strings"
cp -R "$here/zh-Hant.lproj" "$app/Contents/Resources/"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
set -- "$here/Aixlarity.swift"
if [ "$local_preview" = 1 ]; then
	# Swift requires the file with top-level code to be named main.swift
	# when compiling more than one source file into an executable.
	cp "$here/Aixlarity.swift" "$stage/main.swift"
	set -- -D AIXLARITY_LOCAL_PREVIEW "$stage/main.swift" "$here/PhonePreview.swift"
fi
swiftc -O -swift-version 5 -target "$arch-apple-macos13.0" \
	-o "$app/Contents/MacOS/Aixlarity" "$@"

# From the inside out: the signature of the app covers that of the helper.
identity=${CODESIGN_IDENTITY:--}
for part in "$app/Contents/Helpers/aixlarity" "$app"; do
	if [ "$identity" = - ]; then
		codesign --force --sign - "$part"
	else
		codesign --force --options runtime --timestamp --sign "$identity" "$part"
	fi
done
codesign --verify --strict "$app"

[ "$arch" != x86_64 ] || arch=x64
image=$out/Aixlarity-app-mac-$arch.dmg
if [ "$local_preview" = 1 ]; then
	# This test client talks only to the disposable loopback relay.
	# Keep it out of the public install image and its update checks.
	echo "$app"
	exit 0
fi
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
hdiutil create -quiet -ov -volname Aixlarity -srcfolder "$stage" -format UDZO "$image"
echo "$image"
