#!/usr/bin/env bash
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"
source "$HOME/ai/pocketchess/export-esp.sh"

cd "$HOME/ai/pocketchess/firmware"
cargo +esp build --release --target xtensa-esp32s3-none-elf

mkdir -p "$HOME/ai/pocketchess/release"
ELF="target/xtensa-esp32s3-none-elf/release/pocketchess"
espflash save-image --chip esp32s3 --flash-size 8mb --flash-mode dio --flash-freq 80mhz   --partition-table partitions.csv --merge --skip-padding   "$ELF" "$HOME/ai/pocketchess/release/pocketchess-app-merged.bin"

echo "Build complete:"
ls -lh "$ELF" "$HOME/ai/pocketchess/release/pocketchess-app-merged.bin"
