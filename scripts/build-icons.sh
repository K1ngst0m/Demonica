#!/usr/bin/env bash
# Generate the Windows and Linux icons from the same SVG.
set -euo pipefail
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -r -- "$tmp"' EXIT
layers=()
for size in 256 128 64 48 32 24 16; do
    rsvg-convert -w "$size" -h "$size" demonica.svg -o "$tmp/$size.png"
    layers+=("$tmp/$size.png")
done
magick "${layers[@]}" -depth 8 "$tmp/demonica.ico"
cp "$tmp/256.png" demonica.png
cp "$tmp/demonica.ico" demonica.ico
