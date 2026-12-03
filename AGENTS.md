# Agent instructions

## Sources of truth

`ROADMAP.md`, `docs/DECISIONS.md` and `docs/TESTING.md` are the sources of truth. If they disagree, `docs/DECISIONS.md` wins.

## Standing rules

- `framecheck-core` is pure and WASM-safe: raw RGBA buffers in, findings, reports and buffers out. No filesystem, process spawning, threads, `Instant`/`SystemTime`, `image` crate or ffmpeg. It must keep building for `wasm32-unknown-unknown`.
- Never add `#[allow]` and never weaken lints, tests, tolerances or CI config to make a check pass. Ask first.
- Expected test values come from independent arithmetic (published WCAG references, hand calculations), never from the tool's own output.
- Never loosen a test tolerance to make a test pass. Report the mismatch instead.
- The toolchain is pinned in `rust-toolchain.toml`; do not float it. Upgrades are a separate, deliberate commit.

## Definition of done

Run these in order before calling work done:

1. `cargo fmt --all -- --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --workspace`
4. `cargo build -p framecheck-core --target wasm32-unknown-unknown`
5. `cargo build -p framecheck-wasm --target wasm32-unknown-unknown`
6. `cargo web-test`
7. `cargo mutants -p framecheck-core` — required when `framecheck-core` changes

## Rust style

Read `.agents/skills/rust-skills/AGENTS.md` for Rust style.
