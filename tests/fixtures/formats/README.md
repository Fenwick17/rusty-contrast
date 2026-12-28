# Image format fixtures

Each file is `../generated/flat_parity_split_400x200.png` in another format, made
once with libheif's `heif-enc` (x265) and ImageMagick, not with the reader the page uses:

```
heif-enc -L -p chroma=444 --matrix_coefficients=0 IN.png -o flat_parity_split_lossless.heic
heif-enc -L -p chroma=444 --matrix_coefficients=0 --rotate-cw 90 IN.png -o flat_parity_split_turned.heic
heif-enc -q 90 --cut-tiles 128 IN.png -o flat_parity_split_tiles.heic
magick IN.png -define webp:lossless=true flat_parity_split_lossless.webp
```

The lossless files hold exactly the pixels of the PNG. The tiles file is stored as
phone photos are: many small tiles, with less colour detail than brightness detail.
