> **Referenz** — Linux-Entwicklungsweg, Ergänzung zu `ANDROID_POC.md`; kein living Betriebsdokument.

# Linux-Entwicklung: webagent-rs

Arbeitsanweisung für einen Linux-Coder. Das ist **nicht** der Android-Weg aus `ANDROID_POC.md` / `ANDROID_POC_WORK_INSTRUCTION.md`.

Android-NDK, `cargo-ndk`, `cargo-zigbuild` und die Targets `aarch64-linux-android` / `armv7-linux-androideabi` erzeugen kein Linux-Binary und installieren kein WebKitGTK. Diesen Weg für Linux nicht verwenden.

## Was gebaut wird

Es gibt zwei getrennte Linux-Ergebnisse:

| Ziel | Features | Systempakete | Wofür |
|---|---|---|---|
| Kern, REPL, CLI, Tests | `--no-default-features` (TUI optional: `--features tui`) | Rust-Toolchain, `pkg-config` nicht nötig | Alltag, CI-Job `build & test` |
| Produkt-Binary mit eingebettetem Browser | `--no-default-features --features tui,webview` | WebKitGTK-**Dev**-Pakete (siehe unten) | CI-Job `build (Linux, WebView via WebKitGTK)`, Release `webagent-linux-x86_64` |

Default in `Cargo.toml` ist `default = ["webview", "tui"]`. Ein nacktes `cargo build` oder `cargo test` auf Linux zieht deshalb WebKitGTK. Ohne die Dev-Pakete scheitert das schon beim Kompilieren, nicht erst beim Start.

Der eingebettete Browser ist unter Linux **WebKitGTK über `wry`**, nicht WebView2 und nicht das Android-WebView. Der Linux-WebView-Build wird in CI kompiliert. Ein laufender Desktop-Login ist damit nicht bewiesen (siehe README, „Linux status“).

## Distribution

**Empfohlen:** Debian oder Ubuntu, echtes glibc-System (VM, Rechner, Container mit normalem apt — nicht Alpine als Host).

**Nicht empfohlen:** Alpine Linux. Alpine ist musl. WebKitGTK/`wry` und ein großer Teil der GUI-Toolchain erwarten glibc plus die Debian/Ubuntu-Paketnamen unten. Der Kern ohne `webview` kann auf Alpine gehen, der Produkt-Build nicht.

**proot / proot-distro (Debian oder Ubuntu unter Alpine oder Termux):** nicht als Entwicklungsumgebung für den WebView-Build verwenden. Fehlendes Sysroot, kaputter Linker, kein sinnvolles Display und WebKit-Sandbox sind der Normalfall. Wenn Debian unter proot schon scheitert, nicht weiter daran schrauben. Entweder nur den browserfreien Kern bauen, oder auf ein echtes Debian/Ubuntu wechseln.

## Voraussetzungen

- Git
- Stabile Rust-Toolchain (`rust-toolchain.toml`: channel `stable`), plus `rustfmt` und `clippy`
- Für den WebView-Build: `sudo`, apt, die Pakete im nächsten Abschnitt

```bash
rustup default stable
rustup component add rustfmt clippy
```

Kein Android-Target, kein `ANDROID_NDK_HOME`, kein `cargo-ndk`.

## 1. Browserfreier Kern (Alpine möglich)

Das ist der Weg, wenn die Maschine Alpine, musl oder ein unvollständiges proot ist. Damit lässt sich der größte Teil der Logik entwickeln und prüfen. Eingebettete Brains (ChatGPT-Login im Fenster) gehen so nicht.

```bash
cargo fmt --all -- --check
cargo clippy --locked --no-default-features --all-targets -- -D warnings
cargo build --locked --no-default-features
cargo test --locked --no-default-features
```

TUI ohne Browser, falls gebraucht:

```bash
cargo build --locked --no-default-features --features tui
cargo test --locked --no-default-features --features tui
```

Unit-Tests dürfen keinen echten Browser, Login, Netzzugriff oder Provider voraussetzen. Wenn ein Test das verlangt, ist das ein Testfehler, kein fehlendes WebKit.

## 2. WebView-Build (nur echtes Debian/Ubuntu)

Dev-Pakete, dieselben wie in `.github/workflows/ci.yml` und `release.yml`:

```bash
sudo apt-get update
sudo apt-get install -y \
  libwebkit2gtk-4.1-dev \
  libgtk-3-dev \
  libsoup-3.0-dev \
  pkg-config \
  build-essential
```

`libwebkit2gtk-4.1-0` aus dem README reicht zum **Starten** eines fertigen Release-Binary. Zum **Kompilieren** braucht es die `-dev`-Pakete plus `pkg-config`.

Build wie der Linux-Release-Job:

```bash
cargo build --locked --no-default-features --features tui,webview
```

Release:

```bash
cargo build --locked --release --no-default-features --features tui,webview
# Binary: target/release/webagent
```

Nicht `cargo build --features webview` allein auf ein schmutziges Default setzen und hoffen. Explizit `--no-default-features --features tui,webview` ist der CI-Befehl und vermeidet, dass Windows-only-Crates oder ein anderes Feature-Set mitgezogen werden. Die Windows-GUI-Crates sind hinter `cfg(windows)` und dürfen den Linux-Build nicht brechen. Tun sie es doch, ist das ein Bug, kein Anlass, das NDK zu installieren.

Laufzeit prüfen (braucht eine grafische Session, kein Headless-proot):

```bash
./target/release/webagent oobe
./target/release/webagent diagnose --brain chatgpt
```

`login` öffnet ein Fenster. Zugangsdaten werden nicht abgefragt und nicht gespeichert. Ein grüner `cargo build` beweist nicht, dass das Fenster auf dem Desktop läuft.

## Was dieser Weg nicht ist

- Kein APK, kein `cargo ndk -t arm64-v8a build`, kein Crate `webagent-android-poc` als Linux-Ersatz.
- Kein Cross-Compile von Alpine nach glibc als Ersatz für ein Debian-System.
- Kein `cargo-zigbuild`, um WebKitGTK zu umgehen. zigbuild linkt das System-WebKit nicht herbei.
- Termux-Binary (`aarch64-linux-android`, Features `tui`, ohne `webview`) ist ein anderes Artefakt. Es hat keinen eingebetteten Browser.

## Wenn der Build scheitert

Zuerst einordnen, welcher der zwei Wege gemeint war.

**Kern (`--no-default-features`) scheitert**

- `rustc -vV` und `cargo --version` mitschicken
- die erste echte Fehlermeldung, nicht das ganze Scrollback
- ob `--locked` benutzt wurde

Das darf nicht an GTK oder am NDK liegen. Liegt es daran, wurde `webview` doch aktiviert (nacktes `cargo build`).

**WebView-Build scheitert beim Kompilieren**

Typisch: `pkg-config` findet `webkit2gtk-4.1` / `javascriptcoregtk-4.1` / `gtk+-3.0` / `libsoup-3.0` nicht.

```bash
pkg-config --modversion webkit2gtk-4.1
pkg-config --libs webkit2gtk-4.1
```

Wenn das fehlschlägt: Pakete oben nicht installiert, falsche Distribution (Alpine), oder proot ohne funktionierendes `/usr/lib/*/pkgconfig`. Nicht mit `CARGO_TARGET_*_RUSTFLAGS=--sysroot` oder Android-NDK flicken.

**Binary startet nicht**

Laufzeitbibliothek fehlt, nicht der Linker:

```bash
ldd target/release/webagent | grep -E 'not found|webkit|gtk'
```

Dann `libwebkit2gtk-4.1-0` (Runtime) installieren. Ein fehlendes Display (`DISPLAY`/`WAYLAND_DISPLAY` leer) ist kein Compile-Problem.

**proot-Debian scheitert weiter**

Aufhören. Kern auf dem Host mit `--no-default-features` bauen. WebView nur auf einem normalen Debian/Ubuntu. Die Android-Workarounds (manuelles Sysroot, zigbuild) nicht auf diesen Build übertragen.

## Abnahme, die zum Linux-Alltag passt

Vor dem Zurückgeben einer Änderung am Kern:

```bash
cargo fmt --all -- --check
cargo clippy --locked --no-default-features --all-targets -- -D warnings
cargo test --locked --no-default-features
git diff --check
```

Zusätzlich, wenn WebView, Feature-Grenzen, `cfg(target_os)` oder die gemeinsame Config angefasst wurden und ein echtes Debian/Ubuntu da ist:

```bash
cargo build --locked --no-default-features --features tui,webview
```

Volle Default-Tests (`cargo test` ohne Flags) sind die Windows-Matrix. Auf Linux ohne die Dev-Pakete nicht als Pflicht ausgeben.

## Kurzfassung für den Coder unter Alpine

1. Android-Anleitung ignorieren.
2. `cargo test --locked --no-default-features` — das ist die Linux-Entwicklung, die auf Alpine gehen soll.
3. WebView nicht unter Alpine und nicht unter proot erzwingen.
4. Für `tui,webview` ein echtes Debian oder Ubuntu nehmen und die `-dev`-Pakete aus der CI installieren.
