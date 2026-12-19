#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APK="${1:-$ROOT/artifacts/webagent-android-poc-debug.apk}"
BUILD_TOOLS="${BUILD_TOOLS:-/opt/android-sdk/build-tools/34.0.0}"

test -f "$APK"
"$BUILD_TOOLS/apksigner" verify "$APK" >/dev/null
"$BUILD_TOOLS/zipalign" -c -p 4 "$APK"
# pipefail temporarily off: grep -q closes the pipe early, causing SIGPIPE
set +o pipefail
unzip -l "$APK" | grep -q 'lib/arm64-v8a/libwebagent_android_poc.so'
unzip -l "$APK" | grep -q 'lib/armeabi-v7a/libwebagent_android_poc.so'
unzip -l "$APK" | grep -q 'lib/x86_64/libwebagent_android_poc.so'
set -o pipefail

for so in \
    "$ROOT/target/aarch64-linux-android/release/libwebagent_android_poc.so" \
    "$ROOT/target/armv7-linux-androideabi/release/libwebagent_android_poc.so" \
    "$ROOT/target/x86_64-linux-android/release/libwebagent_android_poc.so"; do
    set +o pipefail
    nm -D --defined-only "$so" | grep -q 'Java_com_example_webagent_1android_1poc_WryActivity_create'
    set -o pipefail
done

echo "OK: $APK"
sha256sum "$APK"