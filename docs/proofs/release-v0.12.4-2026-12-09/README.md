**Referenz.** Release-Beleg v0.12.4 (Wake-Renderer-Fix, Fehlerbild 33) — Integrator opencode, 2026-12-09.

# Release v0.12.4 (2026-12-09)

## Inhalt

- **PR #174** (Merge `ea89a33`): `fix(transport): wake renderer in every
  ensure_ready round` — `wake_renderer()` am Anfang jeder `ensure_ready`-Runde
  in `crates/webagent-transport/src/browser/backend.rs` plus Fortschritts-Event,
  Regressionstest in `surface.rs`; Dogfood-Doku (`tagebuch.md` Eintrag 12,
  `uebergabe-fehlerbild-33.md`, `howtocall.md`, `wholetthedogsout.md`,
  Beleg `docs/proofs/ankh-dogfood-20261209/`).
- **CI PR #174:** alle 5 Checks grün (build & test, Windows volle Features,
  Linux WebView, Android aarch64, dependency audit). Erster Lauf rot wegen
  fehlendem Referenz-Banner in neuen Root-Markdowns → Fix-Commit `04804ad`.
- **Version:** `a68cf60` bump auf `0.12.4` (Cargo.toml + Cargo.lock);
  `scripts/verify-release-version.ps1 -Tag v0.12.4` → exit 0.
- **Tag:** `v0.12.4` auf `a68cf60`, gepusht.

## Release-Workflow (Tag-Push)

- Run `48341292843` (workflow `release`), alle Jobs success:
  verify (Tag/Manifest/Tests), windows-x86_64, linux-x86_64, android-aarch64,
  github-release.
- GitHub-Release https://github.com/st0rax/webagent-rs/releases/tag/v0.12.4
  (published 2026-12-09T15:56:59Z), Assets:
  - `webagent-windows-x86_64.exe` — 11.961.344 B,
    SHA-256 `115655488060c208c23c76ff80793fd6831c155b54a38edee581e50909afbd2a`
    (entspricht `webagent 0.12.4 (a68cf6081)`)
  - `WebView2Loader.dll` — 165.336 B,
    SHA-256 `465a7ddfb3a0da4c3965daf2ad6ac7548513f42329b58aebc337311c10ea0a6f`
    (identisch zum bisherigen Loader)
  - `webagent-linux-x86_64`, `webagent-aarch64-linux-android` + je `.sha256`

## Lokale Build-Einschränkung (dokumentiert)

Voller Feature-Build lokal nicht möglich: `ring` braucht einen echten
C-Compiler, die rustup-self-contained-`gcc.exe` ist nur ein Linker-Treiber
(kein `cc1`). CI deckt den vollen Build ab; lokaler Gate-Lauf:
`cargo +stable-x86_64-pc-windows-gnu test -p webagent-transport --lib`
→ 284 passed / 0 failed; `clippy -p webagent-transport --all-targets -- -D warnings` → exit 0.
