# Contrasty: Agent instructions

## Sources of truth

`ROADMAP.md`, `docs/DECISIONS.md` and `docs/TESTING.md` are the sources of truth. If they disagree, `docs/DECISIONS.md` wins.

## Product constraints

- Web app only; no desktop or native build. The CLI is a development and test tool, not a product.
- Images only; no video, animation or flash detection.
- No paid, metered or hosted services: no LLM/AI API calls, no server-side processing, no accounts, no API keys, no analytics. The tool stays free to use and free to run.
- User images never leave the device. No network request may carry image data or anything derived from it.
- Any ML model runs locally in the browser, is opt-in, downloads once with a visible size, is cached, is clearable, and has weights licensed for free commercial use. Record each model's licence and source in `docs/DECISIONS.md` before use. Prefer classical methods; compare any model against a classical baseline.
- Detection limits: cap image side length before processing, run heavy work in a Web Worker, support cancel, never block the page, and show download progress.
- UI wording must be honest about what is downloaded and what runs on the user's device.
- Dependencies: permissive licences only (MIT, Apache-2.0, BSD); record each new dependency's licence in `docs/DECISIONS.md`.

## Standing rules

- `contrasty-core` is pure and WASM-safe: raw RGBA buffers in, findings, reports and buffers out. No filesystem, process spawning, threads, `Instant`/`SystemTime` or `image` crate. It must keep building for `wasm32-unknown-unknown`.
- Never add `#[allow]` and never weaken lints, tests, tolerances or CI config to make a check pass. Ask first.
- Expected test values come from independent arithmetic (published WCAG references, hand calculations), never from the tool's own output.
- Never loosen a test tolerance to make a test pass. Report the mismatch instead.
- The toolchain is pinned in `rust-toolchain.toml`; do not float it. Upgrades are a separate, deliberate commit.
- The web UI targets WCAG 2.2 AA. Never weaken an accessibility test, disable an axe rule or hide a violation; fix the page or report it. The checklist and the manual audit live in `docs/ACCESSIBILITY.md`.

## Definition of done

Run these in order before calling work done:

1. `cargo fmt --all -- --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --workspace`
4. `cargo build -p contrasty-core --target wasm32-unknown-unknown`
5. `cargo build -p contrasty-wasm --target wasm32-unknown-unknown`
6. `cargo web-test`
7. The "Mutation tests" workflow on GitHub — starts by itself when a pull
   request changes `contrasty-core` and tests only the changed lines. The pull
   request run is advisory: surviving mutants are a test-quality note, listed in
   the pull request (warnings and the job summary), and do not block merging.
   The weekly full run is where they are reviewed. Do not run `cargo mutate`
   locally unless asked, and do not wait for the workflow: open the pull request
   and say the run is still going.

### When to run what

Long runs are for the end of a task, not for every edit.

- While working: `cargo check-fast` (fmt, clippy and the tests for the crates
  that changed against `main`) and only the browser test files the change
  affects, for example `cargo web-test palette outlined-text`.
- Once, when the work is finished: the list above. After a fix, repeat only
  the steps the fix can affect.
- Once, and only when text finding or colour logic in `contrasty-core`
  changed: the evaluation samples in `docs/TESTING.md` "Gradient text". The
  full sets run on GitHub ("Evaluation sets", started with "Run workflow").
- Keep the testing in proportion: a fix gets a few ordinary tests and the corpus
  check (`cargo eval-detect --gradient --real`). Ask before drawing a new picture
  set or planning a large experiment.
- Nothing on the developer's computer may use all of its cores for more than
  about two minutes. Never pass `--full` to the evaluation there, and never
  get round its limits with another program. Ask first if a plan needs more.
- One long run at a time. Evaluation and browser tests slow each other down
  and can cause false timeouts.
- Do not repeat a run that passed when nothing it covers has changed since.
- Do not wait for GitHub. Open the pull request and report what is still
  running.

Exclusions in `.cargo/mutants.toml` need a written reason and must never be
added to get a green result without asking.

## Rust style

Read `.agents/skills/rust-skills/AGENTS.md` for Rust style.
