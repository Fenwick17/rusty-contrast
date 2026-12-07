# Text detection model

This folder holds the opt-in text detection model that the web app downloads
when the user asks for it. It is committed so the app can serve it from its own
origin. Nothing here is fetched from a third party at runtime.

## PP-OCRv6 tiny detection

| Field | Value |
| --- | --- |
| File | `PP-OCRv6_tiny_det.onnx` |
| Source | <https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx> |
| Licence | Apache-2.0 (see `LICENSE-APACHE-2.0.txt` and `NOTICE`) |
| SHA-256 | `193bab7a04fca699a6c82e6abb5b81bdb28177f0abd4062552b04908dafb19f8` |
| Size | 1,780,590 bytes |

The model is the PP-OCRv6 tiny DBNet text detector evaluated in
`docs/DETECTOR-EVAL.md`. The app runs it locally with `onnxruntime-web`; the
image and anything derived from it never leave the device.

The SHA-256 is pinned in `web/tests/unit/detector-manifest.test.js` and in the
build-time manifest. If the file is replaced, update the README, the pinned
checksum in the test and the manifest source in `crates/framecheck-xtask`.

## Licence texts

- `LICENSE-APACHE-2.0.txt` — the Apache License, Version 2.0.
- `NOTICE` — attribution for the model.
- `../third-party/onnxruntime-web.LICENSE.txt` — the MIT licence for
  `onnxruntime-web`.
- `../THIRD-PARTY-NOTICES.md` — the combined third-party notice.
