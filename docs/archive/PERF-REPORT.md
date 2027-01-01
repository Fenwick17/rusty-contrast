# Performance report (2026-12-15, `main` at `96d7789`)

Measured on the developer's 16-core Linux machine, headless Chromium, `cargo site` output served
by `node web/serve.mjs dist` on localhost (no network throttling). Compression: `gzip -9` and
`brotli -q 11`. No code was changed for this report.

## What the page downloads (bytes)

| File | Raw | gzip | brotli |
|---|---:|---:|---:|
| `pkg/contrasty_wasm_bg.wasm` (release, `lto = "fat"`, `wasm-opt`) | 463,788 | 190,099 | 152,147 |
| `main.js` | 81,929 | 21,108 | 18,010 |
| `index.html` (inline CSS) | 43,343 | 9,476 | 8,055 |
| `pkg/contrasty_wasm.js` | 23,950 | 5,652 | 4,888 |
| 12 other page modules (`state.js` 20,489 is the largest) | 110,570 | 35,257 | 29,908 |
| **Page, 16 files, always loaded** | **723,580** | **261,592** | **213,008** |
| `vendor/ort-wasm-simd-threaded.wasm` (opt-in) | 14,848,852 | 3,799,585 | 2,390,236 |
| `models/PP-OCRv6_tiny_det.onnx` (opt-in) | 1,780,590 | 1,589,497 | 1,549,024 |
| `vendor/ort.wasm.min.mjs`, `ort-wasm-simd-threaded.mjs`, `manifest.json` | 79,196 | 26,785 | 23,922 |
| **Model download, 5 files, once, after consent** | **16,708,638** | **5,415,867** | **3,963,182** |

Licence and notice files add 12,539 raw. The dialog's "16.7 MB, usually about 4 MB" matches.

## Times

- Page: DOM interactive 8 ms, load event 18 ms, image loaded and ready to check 65 ms (medians
  of 5 fresh contexts; the first run was 85 ms).
- Detection on `tests/corpus/real/photo-contrast-2.jpg` (1280x720): first Find text 0.83 s
  including the local model download and session start; later runs 0.31 s (median of 5; all
  308 to 314 ms), including the colour estimates. Both lines found with estimated colours.

## Slowest tests

Rust (`cargo nextest`, 8 threads, 611 tests, 34.3 s wall), all in `contrasty-cli`, seconds:
`rotation_parity` every corpus image 34.1, every model box 12.2, every flat case 6.7;
`manifest_cases` 3.3; `text_on_sky` script on clouds 1.0; `detect` real image pale half 0.7;
`colour_method_c` High within sixteen 0.4, core matches Method C 0.4, top two on Low lines 0.1;
`manifest` generated fixtures match 0.1.

Playwright (204 tests, 8 workers, 44.7 s): `dogfood` UI text colours 14.3; `parity` flat mode
7.3; `performance` slow check 4.8; `rotation` axe states 4.3; `low-confidence-suggestions`
typed colour 4.1; `find-text-model-accessibility` 3.7; `outlined-text` FAIL case 3.5;
`find-text-model` real model High colour 3.4; `corpus-classification` 3.3; `estimate-areas`
empty sky 3.1. `node --test`: 120 tests, under 0.1 s.

## Findings: possible saving and risk to results

| Finding | Possible saving | Risk to results |
|---|---|---|
| The corpus angle-0 parity test sets the Rust suite's wall time | About 22 s of 34 s per `cargo test`, by running it only on GitHub or only when core changes | None to the app; less local cover of the angle-0 guarantee. Ask Adam |
| The ONNX runtime `.wasm` is 60% of the model download (2.39 MB brotli) | A reduced-operator ORT build could cut it a lot (not measured) | Medium: a new runtime build needs the detector boxes re-checked against the corpus |
| The model barely compresses (1.55 MB brotli) | An int8 model would be smaller | High: boxes change, so the evaluation would have to be redone. Not recommended |
| `netlify.toml` sets no `Cache-Control` for `pkg/` and the page modules | Faster repeat visits (213 KB brotli) | None; needs file names that change with content, or revalidation |
| Compression on the host is unchecked (open item in ROADMAP slice 6) | 724 KB to 213 KB for the page if brotli is served | None |
| The `dogfood` browser test takes 14 s | A few seconds per `cargo web-test` | Low; it checks the page's own colours. Keep |
| `contrasty_wasm_bg.wasm` is already `lto = "fat"` and `wasm-opt`ed | `opt-level = "s"` would save more (`Cargo.toml` notes it), but a check runs about 60% slower | None to results; slower checks. Keep |
