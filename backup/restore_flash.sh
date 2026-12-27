#!/usr/bin/env bash
set -euo pipefail
PORT="${1:-/dev/ttyUSB0}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BACKUP="${SCRIPT_DIR}/original_flash.bin"
EXPECTED_SHA256="74e14af9e25dd9caa4b6a8b397673af0337cf7c550802ccafaefe4019d62aa53"
ESPTOOL="${HOME}/ai/pocketchess/venv/bin/esptool"

echo "Verifying SHA256 of ${BACKUP}..."
ACTUAL_SHA256="$(sha256sum "${BACKUP}" | awk '{print $1}')"
if [ "${ACTUAL_SHA256}" != "${EXPECTED_SHA256}" ]; then
  echo "ERROR: SHA256 mismatch! Expected ${EXPECTED_SHA256}, got ${ACTUAL_SHA256}" >&2
  exit 1
fi
echo "SHA256 verified (${ACTUAL_SHA256}). Restoring full 8MB flash to ${PORT}..."
"${ESPTOOL}" --chip esp32s3 --port "${PORT}" --baud 921600 write-flash 0x0 "${BACKUP}"
echo "Restore complete."
