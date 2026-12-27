#!/usr/bin/env bash
set -euo pipefail
PORT="${1:-/dev/ttyUSB0}"
export PATH="$HOME/.cargo/bin:$PATH"
ESPTOOL="$HOME/ai/pocketchess/venv/bin/esptool"
MERGED="$HOME/ai/pocketchess/release/pocketchess-app-merged.bin"
WEIGHTS="$HOME/ai/pocketchess/weights/david.bin"

if [ ! -f "$MERGED" ]; then
  echo "ERROR: $MERGED not found. Run ~/ai/pocketchess/build.sh first." >&2
  exit 1
fi
if [ ! -f "$WEIGHTS" ]; then
  echo "ERROR: $WEIGHTS not found." >&2
  exit 1
fi

echo "Flashing PocketChess firmware + partition table + bootloader to $PORT..."
"$ESPTOOL" --chip esp32s3 --port "$PORT" --baud 921600 write-flash   0x0 "$MERGED"   0x300000 "$WEIGHTS"
echo "Flash complete! Connect at 115200 baud to view serial logs."
