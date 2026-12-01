# Testing

The project has two layers of tests:

- Unit and integration tests in `crates/*/tests/` and `#[cfg(test)]` modules.
  These are the fast, code-level checks.
- A data-driven manifest suite in `tests/` that runs the real CLI binary against
  committed images and checks hand-derived expectations.

This document covers the data-driven suite and the visual check.

## Layout

```
tests/
  cases.toml                 manifest: one [[case]] per scenario
  fixtures/
    generated/               small PNGs written by the generator
    real/                    real-world images you add by hand
crates/framecheck-cli/
  examples/gen_fixtures.rs   deterministic fixture generator
  examples/visual_check.rs   HTML contact sheet
  tests/manifest.rs          the runner
  tests/common/manifest.rs   shared manifest loading and checking
```

## How it works

`cargo test` runs `tests/manifest.rs`. It loads `tests/cases.toml`, runs each
case through `env!("CARGO_BIN_EXE_framecheck")`, and checks every expectation
present in the case.

- Exit 0/1 cases are checked through `--format json`, which the runner adds. The
  text summary is never parsed.
- Exit 2 cases are checked for the exit code, a stderr substring, that no output
  files were created, and that the input files are byte-identical afterwards.
- Heatmap probes are checked against the written heatmap and the composited
  frame.
- A failure names the case, the field, the expected value and the actual value.

The runner also has two guard tests:

- `generated_fixtures_match_generator` regenerates every fixture in memory and
  compares the decoded pixels (or raw bytes for the corrupt PNG) with the
  committed files, so the fixtures cannot drift from the generator.
- `every_case_has_provenance_and_expectation` requires a provenance and at least
  one expectation beyond the exit code for every case.

Cases that reference `real/` files which are not present are skipped with a
notice locally, but fail when the `CI` environment variable is set.

## Adding a case in three steps

1. **Add the images.** Either run `cargo fixtures` to regenerate the generated
   set, or put real images in `tests/fixtures/real/`. Generated fixtures are
   produced by `examples/gen_fixtures.rs`; add a new fixture there and run
   `cargo fixtures` so the committed PNGs match the generator.

2. **Add a manifest entry.** Add a `[[case]]` to `tests/cases.toml` with a
   `name`, `description`, `provenance`, `args`, and `expect`. The provenance
   says where the expected values come from: a WCAG reference, a hand
   calculation, or a manual check in a tool such as WebAIM. Never copy values
   from the tool's own output.

   ```toml
   [[case]]
   name = "my_case"
   description = "What this case demonstrates."
   provenance = "WCAG reference: #777777 on white is about 4.48:1."
   args = ["--bg", "generated/solid_white_400x200.png", "--text", "generated/rect_777777_400x200.png"]

   [case.expect]
   exit_code = 1

   [case.expect.result]
   pass = false
   worst_ratio = { value = 4.48, tolerance = 0.01 }
   median_ratio = { value = 4.48, tolerance = 0.01 }
   failing_pct = { min = 100.0, max = 100.0 }
   solid_opacity = { value = 1.0, tolerance = 0.01 }
   text_pixels = { value = 5000 }

   [case.expect.bands]
   pass = { value = 0 }
   fail = { value = 5000 }
   severe = { value = 0 }

   regions_total = { value = 1 }
   ```

3. **Run the suite.** `cargo test -p framecheck-cli --test manifest`.

If a case fails on its first run, stop and check the arithmetic. Do not change
the expectation to match the tool and do not change production code to match the
expectation; report the discrepancy instead.

### Choosing assertions

Median and p05 are poor assertions on two-valued fixtures: the median of an
even-sized set is the average of the two middle values, so it can describe a
ratio no pixel has. For fixtures with two distinct colours, assert the band
counts, the failing percentage and the regions instead. Keep a dedicated case if
you want to cover the interpolated median on purpose.

## Manifest schema

Each `[[case]]` has:

- `name`, `description`, `provenance` (required).
- `args`: CLI arguments. Fixture paths are relative to `tests/fixtures/`.
- `expect.exit_code`: 0, 1 or 2.
- `expect.stderr_contains`: required for most exit 2 cases.
- `expect.no_output_files`: true for error cases.
- For exit 0/1 cases:
  - `expect.result`: `pass`, `worst_ratio`, `median_ratio`, `failing_pct`,
    `solid_opacity`, `text_pixels`.
  - `expect.bands`: `pass`, `fail`, `severe` pixel counts or ranges.
  - `expect.regions_total`: a count or range.
  - `expect.regions`: optional list of bounding boxes and severities.
  - `expect.heatmap_probes`: optional list of pixel probes. Use
    `unchanged = true` for a pixel that must equal the composited frame, or
    `rgba = [r, g, b, a]` with an optional `tolerance`.

Counts accept either `{ value = N }` or `{ min = A, max = B }`. Ratios accept
`{ value = X, tolerance = T }`. Percentages accept `{ min = A, max = B }`.

## Visual check

`cargo visual` reads the same manifest, runs each non-error case through the
core library (not the CLI binary), and writes:

```
target/visual-check/
  index.html
  <case>/bg.png
  <case>/text.png
  <case>/heatmap.png
  <case>/report.json
```

`index.html` has one section per case with the description, provenance,
background, text layer, heatmap, result, band counts, top regions, and whether
the case met its expectations. It is plain semantic HTML with alt text on every
image, no external resources, and a light/dark colour scheme. The command prints
the path and tries `xdg-open`; failure to open a browser is ignored.

Generated output lives under `target/` and is not committed.

## Fixture generator

`cargo fixtures` runs `examples/gen_fixtures.rs`. The generator is
deterministic: fixed sizes, fixed colours, no randomness and no clock input. It
writes the PNGs in `tests/fixtures/generated/`. The total size is kept well
under 1 MB.

The gradient fixture is 16-bit grayscale. Its 8-bit value is
`(v + 128) / 257`, matching the `image` crate's conversion. The manifest's
gradient case documents the hand calculation for the probe positions.
