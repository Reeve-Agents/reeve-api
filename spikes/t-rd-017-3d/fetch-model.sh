#!/usr/bin/env bash
set -euo pipefail
mkdir -p "$(dirname "$0")/assets"
OUT="$(dirname "$0")/assets/WaterBottle.glb"
URL="https://raw.githubusercontent.com/KhronosGroup/glTF-Sample-Assets/main/Models/WaterBottle/glTF-Binary/WaterBottle.glb"
if [ ! -s "$OUT" ]; then
  echo "Fetching WaterBottle.glb (CC0 1.0, Khronos glTF-Sample-Assets)..."
  curl -fSL "$URL" -o "$OUT"
fi
ls -lh "$OUT"
