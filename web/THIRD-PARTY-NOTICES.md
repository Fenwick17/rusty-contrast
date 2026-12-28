# Third-party notices

The web app ships four third-party components. All are served from this app's
own origin; none is fetched from a third party at runtime.

## onnxruntime-web 1.31.1

- Licence: MIT
- Source: <https://github.com/microsoft/onnxruntime>
- Files served: `vendor/ort.wasm.min.mjs`, `vendor/ort-wasm-simd-threaded.mjs`,
  `vendor/ort-wasm-simd-threaded.wasm`
- Licence text: `third-party/onnxruntime-web.LICENSE.txt`

Copyright (c) Microsoft Corporation. Licensed under the MIT License.

## PP-OCRv6 tiny detection model

- Licence: Apache-2.0
- Source: <https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx>
- File served: `models/PP-OCRv6_tiny_det.onnx`
- Licence text: `models/LICENSE-APACHE-2.0.txt`
- Attribution: `models/NOTICE`

Copyright (c) PaddlePaddle Authors. Licensed under the Apache License,
Version 2.0.

## Lexend 1.007 (font)

- Licence: SIL Open Font License 1.1
- Source: <https://fonts.google.com/specimen/Lexend> and
  <https://github.com/googlefonts/lexend>
- File served: `fonts/lexend-latin.woff2` (the Latin subset made by Google
  Fonts, unchanged)
- Licence text: `third-party/Lexend.OFL.txt`

Copyright 2018 The Lexend Project Authors
(https://github.com/googlefonts/lexend), with Reserved Font Name
"RevReading Lexend". Licensed under the SIL Open Font License, Version 1.1.

## heic-rs 0.2.0 (HEIC reader)

- Licence: MIT (also offered under Apache-2.0)
- Source: <https://github.com/tbraun96/heic-rs>
- File served: `pkg-heic/contrasty_heic_bg.wasm`, which is compiled from it
- Licence text: `third-party/heic-rs.LICENSE.txt`

Copyright (c) 2026 Thomas Braun. Licensed under the MIT License.
