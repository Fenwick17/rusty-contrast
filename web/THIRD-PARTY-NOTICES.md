# Third-party notices

The web app ships two third-party components. Both are served from this app's
own origin; neither is fetched from a third party at runtime.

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
