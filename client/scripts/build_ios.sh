#!/usr/bin/env bash
# build_ios.sh sim|device [cargo options]. Needs Xcode, and
# `rustup target add aarch64-apple-ios-sim aarch64-apple-ios`.
#   sim     an .app for the simulator: `xcrun simctl install booted <app>`, then
#           `SIMCTL_CHILD_MELD_BATTLE=1 xcrun simctl launch booted com.meldworld.client`
#   device  an UNSIGNED .ipa, which a phone refuses until somebody signs it
set -euo pipefail
cd "$(dirname "$0")/.."
case "${1:-}" in
    sim) TARGET=aarch64-apple-ios-sim PLATFORM=iPhoneSimulator ;;
    device) TARGET=aarch64-apple-ios PLATFORM=iPhoneOS ;;
    *) echo "usage: $0 sim|device [cargo options]" >&2; exit 2 ;;
esac
KIND="$1"
shift
export IPHONEOS_DEPLOYMENT_TARGET=17.0

cargo build -p meld-client --bin meld-client --release --target "$TARGET" "$@"

BUILT="${CARGO_TARGET_DIR:-target}"
OUT="$BUILT/ios-$KIND"
APP="$OUT/Payload/Meldworld.app"
rm -rf "$OUT"
mkdir -p "$APP"
cp "$BUILT/$TARGET/release/meld-client" "$APP/meldworld"
strip -x "$APP/meldworld"
cp -R crates/meld-client/assets "$APP/assets"
cp ios/Info.plist "$APP/Info.plist"
plutil -insert CFBundleSupportedPlatforms -json "[\"$PLATFORM\"]" "$APP/Info.plist"
if [ "$KIND" = sim ]; then
    codesign --force --sign - "$APP"
    echo "$APP"
else
    (cd "$OUT" && zip -q -r meldworld.ipa Payload)
    ls -lh "$OUT/meldworld.ipa"
fi
