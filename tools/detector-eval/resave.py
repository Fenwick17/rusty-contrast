"""Save a picture again as JPEG in memory and write the bytes to standard output.

Usage: python3 resave.py <picture> <quality>
Used by `cargo eval-detect --thin-sweep <folder> --copies`. Needs Pillow, which is the
encoder named in the registered sets of docs/DETECTOR-EVAL.md. No file is written.
"""

import io
import sys

from PIL import Image

copy = io.BytesIO()
Image.open(sys.argv[1]).convert("RGB").save(copy, "JPEG", quality=int(sys.argv[2]), subsampling="4:2:0")
sys.stdout.buffer.write(copy.getvalue())
