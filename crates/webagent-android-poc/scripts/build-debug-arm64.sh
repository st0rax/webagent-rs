#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if ! command -v cargo >/dev/null 2>&1; then
    for candidate in "$HOME/.cargo/bin/cargo" "/usr/local/cargo/bin/cargo"; do
        if [[ -x "$candidate" ]]; then
            export PATH="$(dirname "$candidate"):$PATH"
            break
        fi
    done
fi

export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-/opt/android-sdk/ndk/26.3.11579264}"
export WRY_ANDROID_PACKAGE="com.example.webagent_android_poc"
export WRY_ANDROID_LIBRARY="webagent_android_poc"
export WRY_ANDROID_KOTLIN_FILES_OUT_DIR="$ROOT/android/app/src/main/kotlin/com/example/webagent_android_poc"
mkdir -p "$WRY_ANDROID_KOTLIN_FILES_OUT_DIR"

exec cargo ndk -t arm64-v8a build "$@"