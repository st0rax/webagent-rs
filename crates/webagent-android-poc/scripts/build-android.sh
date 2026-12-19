#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ANDROID_DIR="$ROOT/android"

if ! command -v cargo >/dev/null 2>&1; then
    for candidate in "$HOME/.cargo/bin/cargo" "/usr/local/cargo/bin/cargo" "/opt/homebrew/bin/cargo"; do
        if [[ -x "$candidate" ]]; then
            export PATH="$(dirname "$candidate"):$PATH"
            break
        fi
    done
fi
if ! command -v cargo >/dev/null 2>&1; then
    echo "cargo not found in PATH" >&2
    exit 1
fi
ANDROID_HOME="${ANDROID_HOME:-/opt/android-sdk}"
export ANDROID_HOME
export JAVA_HOME="${JAVA_HOME:-/usr/lib/jvm/java-17-openjdk}"

NDK="${ANDROID_NDK_HOME:-$ANDROID_HOME/ndk/26.3.11579264}"
export ANDROID_NDK_HOME="$NDK"

export WRY_ANDROID_PACKAGE="com.example.webagent_android_poc"
export WRY_ANDROID_LIBRARY="webagent_android_poc"
export WRY_ANDROID_KOTLIN_FILES_OUT_DIR="$ANDROID_DIR/app/src/main/kotlin/com/example/webagent_android_poc"
mkdir -p "$WRY_ANDROID_KOTLIN_FILES_OUT_DIR"

GRADLE="${GRADLE:-/opt/gradle-8.7/bin/gradle}"
if [[ ! -x "$GRADLE" ]]; then
    GRADLE="gradle"
fi

ABI_TRIPLES=(
    "arm64-v8a:aarch64-linux-android"
    "armeabi-v7a:armv7-linux-androideabi"
    "x86_64:x86_64-linux-android"
)

cd "$ROOT"

for entry in "${ABI_TRIPLES[@]}"; do
    abi="${entry%%:*}"
    triple="${entry##*:}"
    echo "== Building native library for $abi ($triple)"
    cargo ndk -t "$abi" build --release --locked
    mkdir -p "$ANDROID_DIR/app/src/main/jniLibs/$abi"
    cp "$ROOT/target/$triple/release/libwebagent_android_poc.so" \
        "$ANDROID_DIR/app/src/main/jniLibs/$abi/"
done

printf 'sdk.dir=%s\n' "$ANDROID_HOME" > "$ANDROID_DIR/local.properties"

echo "== Building debug APK"
(
    cd "$ANDROID_DIR"
    if [[ ! -x ./gradlew ]]; then
        "$GRADLE" wrapper --gradle-version 8.7
    fi
    ./gradlew :app:assembleDebug
)

mkdir -p "$ROOT/artifacts"
APK="$ANDROID_DIR/app/build/outputs/apk/debug/app-debug.apk"
cp "$APK" "$ROOT/artifacts/webagent-android-poc-debug.apk"
sha256sum "$ROOT/artifacts/webagent-android-poc-debug.apk"

echo
echo "OK: $ROOT/artifacts/webagent-android-poc-debug.apk"