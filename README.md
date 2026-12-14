# What is this

A web app that checks the colour contrast of text in complex images and visuals.
It runs in the browser. The command-line tool in this repository is for
development and testing.

Supported input formats: PNG and JPEG. Heatmap output is PNG.

## Features

- Load a PNG or JPEG and draw one or more area boxes over the text, with the
  mouse or the keyboard.
- Check each area's background against its text colour with the same core
  analysis as the command-line tool, and see a heatmap and a failing-regions
  table. An area with no pixels matching its text colour is shown as unverified
  with a message that names the colour and tolerance; the other areas are still
  measured.
- Find text. The optional text detection model finds the lines on this device,
  and each one becomes an area and is measured. The model is opt-in, downloads
  once with a visible size, is stored in the browser, and can be removed at any
  time. A confident text colour is filled in and marked as estimated; an
  uncertain one is left for you to choose. An estimate can be wrong and text can
  be missed, so check the result. Flat graphics can also be searched without the
  model, under More.

## Privacy

Everything runs on your device. There are no accounts, no API keys, no
analytics and no hosted processing. The only network requests are for this
site's own files: the page, the optional model and its runtime.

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
