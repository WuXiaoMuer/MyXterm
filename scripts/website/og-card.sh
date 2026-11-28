#!/bin/sh
# Make the 1200x630 Open Graph card (website/assets/og-card.png) by cropping the top-left of the real
# Hosts screenshot at its native scale (no resampling, nothing drawn on top). macOS only (sips).
# Usage: sh scripts/website/og-card.sh   (re-run after docs/screenshots/hosts-dark.png changes)
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
src="$root/docs/screenshots/hosts-dark.png"
out="$root/website/assets/og-card.png"
sips --cropToHeightWidth 630 1200 --cropOffset 1 1 "$src" --out "$out" >/dev/null
sips -g pixelWidth -g pixelHeight "$out" | tail -2
