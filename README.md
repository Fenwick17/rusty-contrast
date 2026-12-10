# What is this

A colour contrast checker for complex images and visuals.

Supported input formats: PNG and JPEG. Heatmap output is PNG.

## Features

- Load a PNG or JPEG and draw one or more area boxes over the text, with the
  mouse or the keyboard.
- Check each area's background against its text colour with the same core
  analysis as the CLI, and see a heatmap and a failing-regions table. An area
  with no pixels matching its text colour is shown as unverified with a message
  that names the colour and tolerance; the other areas are still measured.
- Find text automatically. On a flat graphic the classical detector suggests
  text lines. On a photo, the optional text detection model can suggest text
  lines on this device. A second button, Find text with the text detection
  model, always uses the model, so it also works on a photo the classical
  check calls a flat graphic. The model is opt-in, downloads once with a
  visible size, is stored in the browser, and can be removed at any time.
  When the model is confident about a line's text colour, the suggestion
  pre-fills it and marks it as estimated; you can edit or clear it. An
  estimate can be wrong, so check it. Suggestions are a starting point, not a
  pass: nothing is measured until you add an area.
- Save and load the area boxes and settings as a small JSON file. The file
  contains no image pixels, and no image data leaves the device.

## Privacy

Everything runs on your device. There are no accounts, no API keys, no
analytics and no hosted processing. The only network requests are for this
site's own files: the page, the optional model and its runtime.
