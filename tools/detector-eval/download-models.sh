#!/bin/sh
# Download the detector models used by the evaluation spike.
#
# Model files are not committed. This script downloads them into the
# gitignored `models/` folder, verifies a pinned SHA-256 and prints each
# model's source URL, licence and size. If a download is blocked it says so
# and continues; the evaluation then runs the candidates that are available.
#
# Usage: tools/detector-eval/download-models.sh

set -u

DIR="$(cd "$(dirname "$0")" && pwd)/models"
mkdir -p "$DIR"

fetch() {
    name="$1"
    url="$2"
    expected="$3"
    licence="$4"

    dest="$DIR/$name"
    if [ -f "$dest" ]; then
        actual="$(sha256sum "$dest" | cut -d' ' -f1)"
        if [ "$actual" = "$expected" ]; then
            echo "ok       $name  $(du -h "$dest" | cut -f1)  licence $licence"
            echo "         source $url"
            return 0
        fi
        echo "replacing $name: SHA-256 mismatch (expected $expected, got $actual)"
        rm -f "$dest"
    fi

    echo "download $name"
    echo "         source $url"
    echo "         licence $licence"
    if ! curl -fsSL --max-time 300 -o "$dest.part" "$url"; then
        echo "BLOCKED  $name could not be downloaded; continuing without it" >&2
        rm -f "$dest.part"
        return 0
    fi
    actual="$(sha256sum "$dest.part" | cut -d' ' -f1)"
    if [ "$actual" != "$expected" ]; then
        echo "ERROR    $name SHA-256 mismatch: expected $expected, got $actual" >&2
        rm -f "$dest.part"
        return 0
    fi
    mv "$dest.part" "$dest"
    echo "ok       $name  $(du -h "$dest" | cut -f1)  licence $licence"
}

# ocrs detection model. The ocrs CLI downloads this file from the same URL.
# The weights are CC-BY-SA-4.0 (see docs/DETECTOR-EVAL.md); the crate is
# MIT OR Apache-2.0.
fetch \
    "ocrs-text-detection.onnx" \
    "https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx" \
    "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe" \
    "CC-BY-SA-4.0"

# PP-OCRv6 tiny detection model (Apache-2.0).
fetch \
    "paddle-tiny-det.onnx" \
    "https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx/resolve/main/inference.onnx" \
    "193bab7a04fca699a6c82e6abb5b81bdb28177f0abd4062552b04908dafb19f8" \
    "Apache-2.0"

# PP-OCRv6 small detection model (Apache-2.0).
fetch \
    "paddle-small-det.onnx" \
    "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_det_onnx/resolve/main/inference.onnx" \
    "d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e" \
    "Apache-2.0"

echo
echo "Models are in $DIR"
