#!/bin/sh
# Build test clients only. Never target a connected phone, pick a signing
# team, start a model, deploy a Worker or replace the App Store archive.
set -eu
here=$(CDPATH='' cd -P "$(dirname "$0")" && pwd)
cd "$here/../.."
out=$PWD/target/local-preview
mkdir -p "$out"
api=http://127.0.0.1:61979
case "${1:-all}" in
    all|mac|ios|android) part=${1:-all} ;;
    *) echo "Usage: $0 [all|mac|ios|android]" >&2; exit 2 ;;
esac

if [ "$part" = all ] || [ "$part" = mac ]; then
    cargo build --locked --release -p aixlarity
    AIXLARITY_LOCAL_PREVIEW=1 CODESIGN_IDENTITY=- packaging/macos/build.sh target/release/aixlarity "$out"
    app="$out/Aixlarity Local.app"
    test "$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")" = ai.aixlarity.app.localpreview
    codesign --verify --strict --deep "$app"
    ditto -c -k --sequesterRsrc --keepParent "$app" "$out/Aixlarity-Local-macOS.zip"
fi

if [ "$part" = all ] || [ "$part" = ios ]; then
    (cd mobile && flutter build ios --simulator --debug --no-pub --dart-define=AIXLARITY_API="$api")
    (cd "$here" && python3 -B -c 'from ios_smoke import preview_bundle; preview_bundle()')
    app="mobile/build/ios/iphonesimulator/Aixlarity Local.app"
    test "$(plutil -extract CFBundleIdentifier raw "$app/Info.plist")" = ai.aixlarity.mobile.localpreview
    ditto -c -k --sequesterRsrc --keepParent "$app" "$out/Aixlarity-Local-iOS-Simulator.zip"
fi

if [ "$part" = all ] || [ "$part" = android ]; then
    (cd mobile && AIXLARITY_LOCAL_PREVIEW=1 flutter build apk --debug --no-pub --dart-define=AIXLARITY_API="$api")
    sdk=${ANDROID_SDK_ROOT:-${ANDROID_HOME:-}}
    if [ -z "$sdk" ]; then sdk=$(sed -n 's/^sdk.dir=//p' mobile/android/local.properties); fi
    tools=$(find "$sdk/build-tools" -type f -name aapt | sort | tail -1)
    test -x "$tools"
    apk=mobile/build/app/outputs/flutter-apk/app-debug.apk
    "$tools" dump badging "$apk" | grep -F "package: name='ai.aixlarity.mobile.localpreview'" >/dev/null
    "$(dirname "$tools")/apksigner" verify "$apk"
    cp "$apk" "$out/Aixlarity-Local-Android.apk"
fi
cp "$here/preview.command" "$out/啟動本機測試.command"
cp "$here/README.md" "$out/README.md"
# Hash just the artifacts in the preview, including after a single-platform
# refresh. Never pick up unrelated files a tester may have saved alongside.
(
    cd "$out"
    set -- "啟動本機測試.command" README.md
    for archive in Aixlarity-Local-macOS.zip Aixlarity-Local-iOS-Simulator.zip Aixlarity-Local-Android.apk; do
        if [ -f "$archive" ]; then set -- "$@" "$archive"; fi
    done
    shasum -a 256 "$@" > SHA256SUMS
    shasum -a 256 -c SHA256SUMS
)
echo "$out"
