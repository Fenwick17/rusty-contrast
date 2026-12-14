# Web-only audit (2026-12-14)

Frame Check is a web app only. This is a record of everything in the repository
that was about a desktop or standalone app, and what was done with it. Line
numbers are those of commit `ae6a3d6`, before the clean-up.

**Result:** there was no desktop code, dependency, script, directory or CI job.
Only planning text mentioned one. The decision is "Web app only" in
`docs/DECISIONS.md`.

## How it was searched

All tracked files, ignoring case, for: tauri, desktop, standalone, native,
electron, installer, distribution, code signing, auto-update, src-tauri, webview,
bundle, `.dmg`, `.msi`, AppImage, ffmpeg, file system and sidecar. Then, by hand:
the Cargo and npm manifests, `.gitignore`, `.cargo/config.toml`, the xtask
commands, the GitHub workflows, `netlify.toml` and `ROADMAP.md` slice 6.

## Remove

| Where | What it says | Final action |
|---|---|---|
| `ROADMAP.md:36` | Slice 6 "(optional Tauri wrapper)" | removed |
| `ROADMAP.md:201` | "optional Tauri wrapper for a desktop app" | removed |
| `ROADMAP.md:200` | `cargo install` instructions in the README, for handing out the CLI | removed |
| `CLAUDE.md:25` | "a Tauri desktop wrapper" as later work | removed; an optional PWA is listed instead |
| `CLAUDE.md:229` | "Tauri wrapper" in the open list | removed; an optional PWA is listed instead |

## Rewrite

| Where | What it says | Final action |
|---|---|---|
| `ROADMAP.md:3` | "later a browser UI (WASM) and optionally a desktop app" | rewritten: a web app, with the CLI as a development tool |
| `ROADMAP.md:36`, `198` | Slice 6 "distribution" | rewritten as web polish and hosting: compression check, web address, model cache update, favicon, optional PWA, manual audit |
| `ROADMAP.md:74` | CLI described only as a "native binary" | rewritten: development and test tool |
| `ROADMAP.md:191` | the model runs "in the browser or desktop app" | rewritten: in the browser |
| `ROADMAP.md:34` | slice 5c.2 status is out of date | updated from `docs/DECISIONS.md`; the flat-versus-photo check (5c.2-2d) is listed as still open |
| `AGENTS.md:11` | a model runs "locally (browser or desktop)" | rewritten: in the browser; "Web app only" added to the constraints |
| `docs/DECISIONS.md:8` | "CLI, then browser UI via WASM" does not say which is the product | rewritten: in the web app |
| `docs/DECISIONS.md:10` | CLI described only as a "native binary" | rewritten: development and test tool |
| `docs/DECISIONS.md:19` | a model may run in the browser "or the desktop app" | rewritten: in the browser |
| `README.md:1` | does not say that the product is a web app | rewritten: says so, and what the CLI is for |
| `CLAUDE.md:21` | does not say that the CLI is a development tool | rewritten: says so, and that the product is a web app only |
| `CLAUDE.md:64` | says `ROADMAP.md` is out of date, which the clean-up fixes | rewritten |
| `docs/DECISIONS.md:35` | PNG and JPEG decoding lives in the CLI "(and the browser later)" | rewritten: in the CLI and the browser |

## Keep

| Where | Why |
|---|---|
| `crates/framecheck-cli/`, with its `clap` and `image` dependencies, and "native-only" in its manifest and `clippy.toml:10` | Development tool: the parity, truth and fixture tests use it |
| `framecheck-core` rules: no file system, processes, threads or clock (`AGENTS.md:18`, `ROADMAP.md:84`, `docs/DECISIONS.md:34`, `clippy.toml`) | The web app runs core as WASM, where these fail |
| RTen fallback note (`CLAUDE.md:79`, `docs/DECISIONS.md:309`) | It is a browser runtime option |
| `tools/detector-eval/`, `onnxruntime-node` and "native" timings in `docs/DETECTOR-EVAL.md` | Development only. That document never mentions a desktop app, so it needs no note |
| Model consent, cache, remove button and the privacy rules | They describe the web app |
| `[profile.release]`, xtask commands, `.cargo/config.toml`, `.gitignore` | Web build, tests and evaluation; nothing is desktop-only |
| `.github/workflows/` (`ci.yml`, `mutants.yml`, `evaluation.yml`), `netlify.toml`, `tools/netlify-build.sh` | Checks and hosting; no packaging, signing or release job |
| `windows-sys` and similar in `Cargo.lock` | Platform support of ordinary crates used by the CLI and tools |
| "native" `<dialog>`, file and colour inputs in `docs/`, `web/` | Means built-in browser controls |
| "no bundler" in `CLAUDE.md:22`, `docs/DECISIONS.md:168`, `docs/TESTING.md:262` | About JavaScript bundling |
| `docs/TESTING.md:133`, `crates/framecheck-xtask/src/main.rs:575`, `web/tests/layout.spec.js:71` | "desktop" means the developer's computer, or a wide browser window |
| `docs/DECISIONS.md:22` "redistributed" | About licences |
| `web/models/` and `web/third-party/` licence texts | Legal text; must not change |
| `.agents/skills/` | Read-only reference material from other projects |

## Ask Adam

| Where | Question | Final action |
|---|---|---|
| `ROADMAP.md:44`, `226-232`, `docs/DECISIONS.md:643-648` | The deferred video plan runs `ffmpeg` from the CLI. A web page cannot do that, and the CLI is now only a development tool. Drop the video phase, or plan it again for the browser? | removed: Adam dropped the video phase, and the product checks images only |
