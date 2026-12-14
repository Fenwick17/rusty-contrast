#!/usr/bin/env bash
# The build command for Netlify (see netlify.toml). It installs what the build
# image lacks, then builds the site into dist/. Locally, use `cargo site`.
set -euo pipefail
cd "$(dirname "$0")/.."

# Keep the version and the checksum in step. The checksum is the one GitHub
# lists for this file on the wasm-pack release page.
version=0.15.1
sha256=410101009739b9d01c7d5affaaad6e9c9a24b4cba6791a4805db8e89b9bf7af2

# Netlify keeps ~/.cargo/bin between builds.
bin="$HOME/.cargo/bin"
if [ "$("$bin/wasm-pack" --version 2>/dev/null || true)" != "wasm-pack $version" ]; then
  name="wasm-pack-v$version-x86_64-unknown-linux-musl"
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  curl -fsSL --retry 3 -o "$work/wasm-pack.tar.gz" \
    "https://github.com/wasm-bindgen/wasm-pack/releases/download/v$version/$name.tar.gz"
  echo "$sha256  $work/wasm-pack.tar.gz" | sha256sum --check --quiet
  mkdir -p "$bin"
  tar -xzf "$work/wasm-pack.tar.gz" -C "$work" "$name/wasm-pack"
  install -m 755 "$work/$name/wasm-pack" "$bin/wasm-pack"
fi
export PATH="$bin:$PATH"

# Only the model runtime is needed, not the test tools.
npm ci --prefix web --omit=dev --no-audit --no-fund
cargo site
