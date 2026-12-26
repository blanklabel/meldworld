#!/usr/bin/env bash
# Needs the Android SDK and NDK, and `rustup target add aarch64-linux-android`.
# Settings go in a file, since an app has no environment:
#   adb push meld.env /sdcard/Android/data/com.meldworld.client/files/meld.env
# `adb reverse tcp:8080 tcp:<server port>` lets it reach a server on this machine.
set -euo pipefail
cd "$(dirname "$0")/.."
SDK="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
NDK="${ANDROID_NDK_HOME:-$(ls -d "$SDK"/ndk/* | sort -V | tail -1)}"
TOOLS="$(ls -d "$SDK"/build-tools/* | sort -V | tail -1)"
JAR="$(ls "$SDK"/platforms/android-*/android.jar | sort -V | tail -1)"
BIN="$(echo "$NDK"/toolchains/llvm/prebuilt/*/bin)"
API=29
export CC_aarch64_linux_android="$BIN/aarch64-linux-android$API-clang"
export CXX_aarch64_linux_android="$BIN/aarch64-linux-android$API-clang++"
export AR_aarch64_linux_android="$BIN/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"
# Android 15 devices can use 16 KB pages, and refuse a library aligned to 4.
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"

cargo build -p meld-android --profile android --target aarch64-linux-android "$@"

OUT="${CARGO_TARGET_DIR:-target}/android-apk"
rm -rf "$OUT"
mkdir -p "$OUT/lib/arm64-v8a"
# Half the library is symbols. The unstripped one stays in target/ for reading crashes.
"$BIN/llvm-strip" --strip-all -o "$OUT/lib/arm64-v8a/libmeldworld.so" \
    "${CARGO_TARGET_DIR:-target}/aarch64-linux-android/android/libmeldworld.so"
"$TOOLS/aapt2" link -I "$JAR" --manifest android/AndroidManifest.xml \
    --min-sdk-version "$API" --target-sdk-version 34 --version-code 1 --version-name 0.1 \
    -A crates/meld-client/assets -o "$OUT/raw.apk"
(cd "$OUT" && zip -q -0 raw.apk lib/arm64-v8a/libmeldworld.so)
"$TOOLS/zipalign" -f -P 16 4 "$OUT/raw.apk" "$OUT/aligned.apk" 2>/dev/null \
    || "$TOOLS/zipalign" -f -p 4 "$OUT/raw.apk" "$OUT/aligned.apk"
"$TOOLS/apksigner" sign --ks "$HOME/.android/debug.keystore" --ks-pass pass:android \
    --out "$OUT/meldworld.apk" "$OUT/aligned.apk"
rm -rf "$OUT/raw.apk" "$OUT/aligned.apk" "$OUT/lib"
ls -lh "$OUT/meldworld.apk"
