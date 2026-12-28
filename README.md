# Contrasty

Contrasty checks the colour contrast of text over images, in the browser, with nothing uploaded.

The command-line tool in this repository is for
development and testing.

Supported input formats: PNG, JPEG, WebP and HEIC on the page; PNG and JPEG in the
command-line tool. Heatmap output is PNG.

## Features

- Load a PNG, JPEG, WebP or HEIC and draw one or more area boxes over the text, with the
  mouse or the keyboard.
- Check each area's background against its text colour with the same core
  analysis as the command-line tool, and see a heatmap and a failing-regions
  table. An area with no pixels matching its text colour is shown as unverified
  with a message that names the colour and tolerance; the other areas are still
  measured.
- Find text. It needs a text detection model: a one-time download that you start
  yourself, with its size shown first. The model runs on this device, is stored in
  the browser, and can be removed at any time. Your images never leave the device.
  Each line it finds becomes an area and is measured. A confident text colour is
  filled in and marked as estimated; an uncertain one is left for you to choose.
  An estimate can be wrong and text can be missed, so check the result. Without
  the model you can still draw areas by hand, or search flat graphics with
  "Search without the model", under More.
- When a colour estimate is uncertain, up to two possible text colours are offered
  as buttons; nothing is set until you choose one. After every search the page asks
  you to check the boxes and offers to add an area for missed text.
- Turn an area to fit slanted text, with the rotate handle, the angle field or the
  `[` and `]` keys.
- Mark text that has an outline, shadow or glow. It then never
  fails, and passes only when it does not need the effect to be readable.
- Save the areas to a small JSON file and load them again. The file holds the
  boxes, colours and settings, never the image.

## Privacy

Everything runs on your device. There are no accounts, no API keys, no
analytics and no hosted processing. The only network requests are for this
site's own files: the page, and the text detection model and its runtime, which
Find text needs and which download only when you start it.

## Development

Run `npm ci` in `web/` once. Then:

- `cargo web` builds the WASM and serves the page.
- `cargo web-test` runs the unit and browser tests, including axe.
- `cargo check-fast` runs format, lint and tests for the crates you changed.

`AGENTS.md` and `docs/TESTING.md` describe the full checks.

## Publishing

`cargo site` builds the page into `dist/`. Run `npm ci` in `web/` first. To try
the result, run `node web/serve.mjs dist`.

Netlify reads its settings from `netlify.toml`:

1. In Netlify, choose "Add new project", then "Import an existing project", and
   pick this repository.
2. Leave the build settings as they are and deploy.

Each merge to `main` then updates the site, and each pull request gets its own
preview link. Changes that do not affect the site, such as docs and tests, are
skipped.
