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
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Helpers" "$app/Contents/Resources"
sed "s/VERSION/$version/" "$here/Info.plist" >"$app/Contents/Info.plist"
plutil -lint -s "$app/Contents/Info.plist"
cp "$1" "$app/Contents/Helpers/aixlarity"
cp "$here/../../aixlarity-ide/resources/darwin/code.icns" "$app/Contents/Resources/Aixlarity.icns"
plutil -lint -s "$here/zh-Hant.lproj/Localizable.strings"
cp -R "$here/zh-Hant.lproj" "$app/Contents/Resources/"
swiftc -O -swift-version 5 -target "$arch-apple-macos13.0" \
	-o "$app/Contents/MacOS/Aixlarity" "$here/Aixlarity.swift"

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
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
hdiutil create -quiet -ov -volname Aixlarity -srcfolder "$stage" -format UDZO "$image"
echo "$image"
