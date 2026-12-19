> **Referenz** — Build and platform guide, consolidated from `webagent-rs-xcomp.txt` (2026-12-19). The door is still the README, section "Sent here to contribute?"; this page answers "how do I build or run this on my machine".

# Build and platforms (Windows, Linux, Android)

What is "runnable" is defined by [GOALS.md](../GOALS.md) G-003, not by this
page. This page answers: which artifact exists per platform, which host can
link it, and how to verify it.

## The three release artifacts

| Platform | Artifact | Embedded browser | Status |
|---|---|---|---|
| Windows x86_64 | `webagent-windows-x86_64.exe` + `WebView2Loader.dll` (same folder) | WebView2 | Used regularly |
| Linux x86_64 | `webagent-linux-x86_64` | WebKitGTK | CI build green; not yet exercised on a real Linux desktop |
| Android aarch64 (Termux) | `webagent-aarch64-linux-android` | none (no APK) | Binary ships; core/REPL/CLI only — browser brains do not run there |

There is no single binary for everything. Android has no embedded browser;
that is a design boundary, not a missing package.

## Path 1 — use release binaries (no local cross-build)

The supported path that does not prescribe a coder machine: download from
[GitHub Releases](https://github.com/st0rax/webagent-rs/releases/latest) (built
by `.github/workflows/release.yml` from `v*` tags).

- **Windows:** put the `.exe` and `WebView2Loader.dll` in the same directory.
  Without the DLL the start fails with `0xC0000135` (DLL not found), not with
  an access violation.
- **Linux:** `chmod +x webagent-linux-x86_64`; runtime package
  `libwebkit2gtk-4.1-0`; then `oobe` / `login` / `run` as in the README.
- **Android:** copy the binary to Termux (aarch64), make it executable. Do not
  expect a WebView window.

## Path 2 — who can link which artifact

The host is free; the link dependency is not.

| Artifact | Linker host that actually builds the release |
|---|---|
| Windows exe + DLL | Windows (`release.yml`: windows-latest) |
| Linux gnu + WebKitGTK | glibc Linux with the WebKit dev packages (ubuntu-latest) |
| Android/Termux aarch64 | Cross from a host that can run the NDK clang (ubuntu-latest, NDK r26d, API 24) |

A host does not need all three. Whatever it cannot link, take from the
release — not from a guessed sysroot.

- **Alpine/musl** cannot replace the official Linux artifact:
  `webagent-linux-x86_64` is gnu and linked against WebKitGTK. A musl binary
  with `--no-default-features` is a different program (core/TUI yes, embedded
  browser no) and is not the release artifact.
- **proot-Debian on Alpine or Termux** is not a supported linker host. If
  `apt`, `pkg-config`, or the NDK clang already fails there, do not patch it:
  build the artifact elsewhere and copy the finished file.
- **Termux cannot host the Android target.** The NDK prebuilt in the release
  job is linux-x86_64 (glibc); it does not run under Termux. The runnable
  Android file is built elsewhere and copied into Termux.
- `.cargo/config.toml` in this tree is a Termux PoC (forces `ANDROID_NDK_HOME`,
  cargo-ndk linker). It is **not** the release configuration. For the commands
  below, set the workflow environment — do not treat that file as truth.

## Linux artifact (build)

Host: glibc Linux where `pkg-config` finds `webkit2gtk-4.1`, `gtk+-3.0`,
`libsoup-3.0`. Debian/Ubuntu names, as in the workflow:

```
sudo apt-get update
sudo apt-get install -y \
  libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev pkg-config build-essential

rustup default stable
cargo build --locked --release --no-default-features --features tui,webview
```

Binary: `target/release/webagent` — release name `webagent-linux-x86_64`.

Starting only needs `libwebkit2gtk-4.1-0`; linking needs the `-dev` packages.
On other distributions: find the same pkg-config modules; do not reimplement
the apt line and do not link via the Android NDK.

Checks:

```
pkg-config --modversion webkit2gtk-4.1
ldd target/release/webagent | grep -E 'not found|webkit|gtk'
```

## Android/Termux artifact (cross)

Host as in the workflow: ubuntu-latest, NDK r26d, target `aarch64-linux-android`,
API 24. No cargo-ndk, no webview, no armv7 in the release.

```
rustup target add aarch64-linux-android

export ANDROID_NDK_HOME=/path/to/ndk/r26d
export TC="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TC/aarch64-linux-android24-clang"
export CC_aarch64_linux_android="$TC/aarch64-linux-android24-clang"
export AR_aarch64_linux_android="$TC/llvm-ar"

cargo build --locked --release \
  --target aarch64-linux-android \
  --no-default-features --features tui
```

Binary: `target/aarch64-linux-android/release/webagent` — release name
`webagent-aarch64-linux-android`.

The clang under `prebuilt/linux-x86_64` is a glibc-x86_64 program. It does not
start on Alpine/musl or in Termux. Then do the cross-build on a glibc
x86_64 Linux (real Debian/Ubuntu, CI) and copy only the finished binary into
Termux. A Windows host as NDK host is not covered by the release job (the
prebuilt folder there is windows-x86_64, not linux-x86_64): do not guess —
either reproduce the Linux job or take the release binary.

Do **not** build these when "Android runnable" is meant: `cargo ndk`, APK,
wry, android-activity, `webagent-android-poc`, `armv7-linux-androideabi`,
`cargo-zigbuild`.

## Windows artifact (build)

Release job, native on windows-latest, not cross-built from Linux:

```
rustup default stable
cargo build --locked --release --features tui

scripts/copy-webview2-loader.ps1 -Profile release
```

Result: `target\release\webagent.exe` and beside it `WebView2Loader.dll` —
release names `webagent-windows-x86_64.exe` and `WebView2Loader.dll`.

`build.rs` copies the DLL in the WebView build; the script stays the fallback.
Without the DLL the EXE does not start. A Linux host does not produce this EXE
in the workflow. `build.rs` knows a GNU/mingw branch for the version resource;
that is not a proven cross-release. As long as no Windows machine is available:
load the release EXE, do not guess from Alpine to `x86_64-pc-windows-gnu`.

**First-build failures on Windows** (most common newcomer trap): the MSVC
toolchain needs Visual Studio Build Tools (`link.exe`); the GNU toolchain
additionally needs `gcc`/`dlltool` on PATH. Missing either produces
`link.exe not found` or `error calling dlltool 'dlltool.exe'`. Install the
Build Tools workload or the GNU C tools — the code is fine.

## Weak-host development (anything with rustc, including Alpine)

Core without browser, on any host that has rustc:

```
cargo test --locked --no-default-features
cargo build --locked --no-default-features --features tui
```

That checks core, REPL, and CLI. It is **not** `webagent-linux-x86_64` and not
the Windows product. Bare `cargo build` pulls `default = webview,tui` and wants
WebKitGTK on Linux; on Alpine and in proot always set the flags.

Do not locally force a platform you cannot link. Take the artifact from Path 1
or the sections above and only start it on the target.

## Acceptance ("runnable" per GOALS G-003)

Book "runnable" only after a full SDLC run with REVIEW_OK, a merged PR, a
`v*` tag, a green release workflow, and documentation matching the measured
SHA. The platform smoke of that run, on the release asset:

- **Windows:** exe and DLL in the same folder, `webagent --version`, `oobe`.
- **Linux:** `ldd` without "not found", `libwebkit2gtk-4.1-0` installed,
  `webagent --version`, `oobe`. Login needs a graphical session.
- **Android:** `file(1)` says aarch64, ELF for Android; start in Termux;
  REPL/CLI. A WebView window is an expectation failure, not a missing package.

Not success: a compile of `webagent-android-poc`, a musl binary, a
proot-Debian that only reaches `pkg-config`, or three artifacts without the
SDLC run.
