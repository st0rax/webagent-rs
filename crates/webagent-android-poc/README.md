# webagent-android-poc

**Referenz:** Android-PoC als Machbarkeitsnachweis, nicht Produkt.

Minimaler Android-PoC, der eine `wry`-WebView in einer Android-Activity startet.
Ziel ist der Machbarkeitsnachweis für eine spätere Android-Version von
webagent-rs – nicht die volle webagent-Funktionalität.

- Rust: `wry` 0.47, `tao` 0.29
- Android: `minSdk 24`, `targetSdk 34`, `compileSdk 34`
- ABIs: `arm64-v8a`, `armeabi-v7a`, `x86_64`
- Start-URL: `https://example.com`
- Activity: `com.example.webagent_android_poc.MainActivity`
  (erbt von wrys generiertem `WryActivity`)

## Status

- Native Release-Build für alle drei ABIs (`arm64-v8a`, `armeabi-v7a`, `x86_64`): **grün**
- Debug-APK: **gebaut, mit debug-Key signiert, per zipalign geprüft**
- JNI-Symbole für `WryActivity_create/start/resume/pause/stop/save/destroy/memory/focus`
  und die wry-Helper: **vorhanden**
- `cargo fmt --check`: **grün**
- CI-Workflow: `.github/workflows/android-build.yml` (Format-Check, 3-ABI-Release-Build,
  APK-Build, APK-Verifikation)
- JS-Bridge (IPC): **implementiert** — JS sendet `window.ipc.postMessage(...)`,
  Rust loggt und antwortet per `webview.evaluate_script()` zurück an
  `window.ipc.receive()` (Echo-Test, ca. 2 s nach Start)
- Runtime auf Gerät/Emulator: **in dieser Umgebung nicht verifiziert**
  (Alpine-Linux ohne KVM; der Emulator bricht hier mit SIGSEGV ab. Siehe unten.)

## Bauen

Der Crate ist ein eigenständiges Workspace. Er wird bewusst nicht dem Desktop-
Workspace von `/root/webagent-rs` hinzugefügt, damit ein Host-`cargo build`
nicht zwingend Android-Dependencies oder Android-Linker konfigurieren muss.

### Automatisiert

```bash
cd crates/webagent-android-poc
export ANDROID_HOME=/opt/android-sdk
export ANDROID_NDK_HOME=/opt/android-sdk/ndk/26.3.11579264
export JAVA_HOME=/usr/lib/jvm/java-17-openjdk
./scripts/build-android.sh
```

Das Skript:

1. baut die Native-Lib für `arm64-v8a`, `armeabi-v7a` und `x86_64` mit
   `cargo ndk ... build --release`,
2. kopiert die `.so`-Dateien nach
   `android/app/src/main/jniLibs/<abi>/`,
3. lässt wry die Kotlin-Helfer (`WryActivity`, `RustWebView`, ...) in
   `android/app/src/main/kotlin/...` erzeugen,
4. baut ein Debug-APK mit Gradle und kopiert es nach
   `artifacts/webagent-android-poc-debug.apk`,
5. gibt die SHA-256 des APKs aus.

`ANDROID_HOME`, `ANDROID_NDK_HOME`, `JAVA_HOME` und `GRADLE` sind
überschreibbar. `cargo-ndk` muss installiert sein (`cargo install cargo-ndk`).

### Manuell / nur Build-Test

wry 0.47 braucht für den Android-Build drei Umgebungsvariablen, u. a. den
absoluten Output-Ordner für die erzeugten Kotlin-Dateien. Für den schnellen
arm64-Debug-Build:

```bash
cd crates/webagent-android-poc
./scripts/build-debug-arm64.sh
```

Das entspricht `cargo ndk -t arm64-v8a build`, setzt aber die erforderlichen
`WRY_ANDROID_*`-Variablen (inklusive absolutem Pfad) voraus. Manuell geht auch:

```bash
cd crates/webagent-android-poc
export ANDROID_NDK_HOME=/pfad/zu/ndk
export WRY_ANDROID_PACKAGE=com.example.webagent_android_poc
export WRY_ANDROID_LIBRARY=webagent_android_poc
export WRY_ANDROID_KOTLIN_FILES_OUT_DIR="$PWD/android/app/src/main/kotlin/com/example/webagent_android_poc"
cargo ndk -t arm64-v8a build
```

Für den Release-APK-Build (alle ABIs) das Skript `scripts/build-android.sh`
verwenden oder die drei Befehle mit `--release` aus der Verifikationstabelle.
Die Kotlin-Helfer werden von wrys Build-RS bei jedem Android-Build in den
angegebenen Ordner geschrieben.

Der APK-Build benötigt zusätzlich Android SDK Platform 34, Build-Tools 34.0.0,
ein JDK 17 und Gradle (oder den Wrapper, den das Skript bei Bedarf erzeugt).

## CI (GitHub Actions)

`.github/workflows/android-build.yml` läuft bei jedem Push/PR, der
`crates/webagent-android-poc/` oder die Workflow-Datei selbst berührt:

1. `cargo fmt -- --check` (Format-Prüfung)
2. `cargo ndk -t <abi> build --release` für `arm64-v8a`, `armeabi-v7a`, `x86_64`
3. `./scripts/build-android.sh` (Debug-APK über Gradle)
4. `./scripts/verify-apk.sh` (Signatur, Alignment, JNI-Symbole)

Der Workflow läuft auf `ubuntu-latest` (glibc, nicht Alpine) mit
Android NDK r26d, SDK Platform 34, Build-Tools 34.0.0, JDK 17 und Gradle 8.7.

## APK

```
artifacts/webagent-android-poc-debug.apk
```

Der APK ist ein Debug-APK mit dem standardmäßigen Android-Debug-Key. Er ist
nicht für Produktion bestimmt. `minifyEnabled` ist bewusst aus; die wry/Kotlin-
Helfer werden aktuell nicht reduziert.

Stand dieser Arbeitskopie: **11.043.657 Bytes**,
SHA-256 `46ce127707fc1f6e522b98849b1b97ab0d3cb28e48f407b23248cd8f64f61bf4`.

## Verifikation in diesem Arbeitskopie

Befehle und Ergebnisse:

```bash
cargo ndk -t arm64-v8a build --release
cargo ndk -t armeabi-v7a build --release
cargo ndk -t x86_64 build --release
# alle drei: "Finished `release` profile"

./scripts/verify-apk.sh
# oder direkt:
/opt/android-sdk/build-tools/34.0.0/apksigner verify --print-certs artifacts/webagent-android-poc-debug.apk
/opt/android-sdk/build-tools/34.0.0/zipalign -c -p 4 artifacts/webagent-android-poc-debug.apk
/opt/android-sdk/build-tools/34.0.0/aapt dump badging artifacts/webagent-android-poc-debug.apk
```

`scripts/verify-apk.sh` prüft Signatur, Alignment, alle drei ABI-Libs und die
JNI-Symbol `...WryActivity_create` in jeder Native-Lib.

Geprüft:

- APK enthält `lib/arm64-v8a`, `lib/armeabi-v7a` und `lib/x86_64` mit je
  `libwebagent_android_poc.so`.
- Die Shared-Objekte sind für Android 21 (API 21+) gebaut.
- `apksigner verify` erfolgreich, `zipalign -c -p 4` erfolgreich.
- Manifest: Package `com.example.webagent_android_poc`, minSdk 24,
  targetSdk/compileSdk 34, `android.permission.INTERNET`, MainActivity als
  Launcher-Aktivität.
- `nm -D` der drei `.so`-Dateien zeigt die JNI-Einträge, insbesondere
  `Java_com_example_webagent_1android_1poc_WryActivity_create`.

## Runtime-Test auf einem Gerät/Emulator

Sobald ein adb-Gerät verfügbar ist:

```bash
adb install -r artifacts/webagent-android-poc-debug.apk
adb shell am start -n com.example.webagent_android_poc/.MainActivity
adb logcat -c
adb logcat | grep -E 'webagent-android-poc|AndroidRuntime|FATAL'
```

Erwartete Logmeldungen (sofern WebView starten kann):

- `webagent-android-poc: page started: https://example.com/`
- `webagent-android-poc: page finished: https://example.com/`
- nach ca. 2 s: `webagent-android-poc: ipc POST /` (der Init-Script ruft
  `window.ipc.postMessage('webagent-android-poc: ipc-test')` auf)
- Rust antwortet per `webview.evaluate_script()` zurück an JS;
  auf der JS-Konsole erscheint: `webagent-android-poc: echo received: webagent-android-poc: echo-pong`

Falls die App sofort abstürzt, ist zuerst die JNI-Zuordnung der
`WryActivity`-Lifecycle-Methoden zu prüfen; die Symbole liegen in der obigen
`nm`-Ausgabe.

## Alpine-Hinweise (wichtig für diese Umgebung)

Diese Arbeitskopie ist Alpine/musl. Der NDK-Clang ist ein glibc-Binary und
benötigt unter Alpine zusätzlich `gcompat`:

```bash
apk add gcompat
```

Damit konnten die NDK-Cross-Builds durchgeführt werden. Für den Emulator ist
Alpine hier jedoch ungeeignet: `emulator -accel off` bricht mit SIGSEGV ab
(no-KVM und gcompat/Kompatibilität). Für einen echten Runtime-Test wird
empfohlen:

- Ubuntu 22.04/24.04 oder Debian mit glibc,
- KVM (`/dev/kvm`) für einen flachen Emulatorstart, oder
- ein echtes Android-Gerät.

Das war genau der in der Arbeitsanweisung genannte Alpine-Risiko. Der
Rust-/APK-Build ist davon unabhängig funktionsfähig; der WebView-Runtime-Check
bleibt offen.

## Nächste Schritte

1. Runtime auf Gerät/Emulator verifizieren (siehe Abschnitt
   „Runtime-Test auf einem Gerät/Emulator“) und ggf. JNI-/Lifecycle-Fixe
   einarbeiten.
2. JS-Bridge-Echo ist implementiert (Init-Script → `ipc_handler` →
   `evaluate_script` → `window.ipc.receive`). Bei Bedarf um echte
   Nachrichten (JSON-RPC-ähnlich) erweitern.
3. `webagent-core`/Transport schrittweise einbinden, statt die Beispiel-URL
   hart zu codieren.
4. Release-Build mit Minify/ProGuard (wries ProGuard-Regeln) und möglichst
   weniger ABIs.
5. Entscheidung NativeActivity vs. GameActivity und Integration in die bestehende
   Crate-Struktur.
