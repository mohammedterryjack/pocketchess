# PocketChess: a whole AI chess computer that is nothing but an e-ink screen

PocketChess turns an **Elecrow CrowPanel 2.13" E-Paper HMI** (ESP32-S3) into a standalone, fully offline chess computer. The board, the menus and both AI opponents all live on the small e-ink screen, and you play with the board's own buttons and navigation switch. There is no phone, no PC, no Wi-Fi and no cloud: the firmware leaves Wi-Fi and Bluetooth out completely.

Two different kinds of chess AI run on the chip itself:

- **AI 1: Rust NNUE.** Alpha-beta search with an NNUE neural-network evaluation, from [ESP32 Rust Chess](https://github.com/j3corre/esp32-rust-chess).
- **AI 2: TinyPawn.** The *David* INT8 transformer network, from [TinyPawn](https://github.com/Xtardy/tinypawn), run with the ESP32-S3's PIE SIMD instructions.

Each side, White and Black, can be a **player**, a **player with AI Assist** (a live hint you can follow or ignore) or a **full AI**, using AI 1, AI 2 or a Hybrid of both. You can start from a fresh board or set up any position for practice.

| | |
| --- | --- |
| ![CrowPanel board, back, with LiPo battery](docs/images/pocketchess-1.jpg) | ![PocketChess mid-game with an AI 2 hint](docs/images/pocketchess-4.jpg) |
| The CrowPanel board (back) and its LiPo battery | Mid-game: AI 2 suggests e3, with the last move and move list |

![Choosing a move: piece-type strip at the bottom of the screen](docs/images/pocketchess-3.jpg)

*Choosing a move: pick a piece type (P N B R Q K), then the piece, then the destination.*

## Demo video

[Watch the PocketChess demo video](https://github.com/mohammedterryjack/pocketchess/blob/main/docs/media/pocketchess-demo.mp4) (89 s). It opens with photos of the real device. The gameplay is rendered by the project's host simulator, using the same game and graphics code as the firmware.

## Hardware

| Part | Role |
| --- | --- |
| Elecrow CrowPanel 2.13" E-Paper HMI, V1.2 (ESP32-S3, dual core 240 MHz, 8 MB flash, 8 MB PSRAM, 250x122 JD79661 e-paper) | The whole computer: screen, controls, both AI engines |
| Single-cell LiPo battery on the board's battery connector | Portable power (the board also runs from USB) |
| USB-C cable | Flashing and serial logs |

No soldering, wiring or extra parts are needed. Everything is on the CrowPanel: the 3-way navigation switch (UP / DOWN / OK), the MENU and BACK buttons, and the status LED, which blinks while an AI is thinking.

### Pinout used by the firmware (V1.2)

| Signal | GPIO |
| --- | --- |
| Display power enable | GPIO7 |
| Display SPI SCK / MOSI | GPIO12 / GPIO11 |
| Display CS / DC / RES | GPIO14 / GPIO13 / GPIO10 |
| Display BUSY | GPIO9 |
| Nav switch UP / DOWN / OK | GPIO6 / GPIO4 / GPIO5 |
| MENU / BACK | GPIO2 / GPIO1 |
| Status LED | GPIO19 |

## Build and flash

These steps were checked on the development machine (Linux, aarch64) and rebuild the released firmware byte for byte (SHA256 `eef860e46ed72f098a58de77a3a45123eb71b2aa1b01cd7a4394211242535b82`).

### 1. Toolchain

- [espup](https://github.com/esp-rs/espup), which installs the `esp` Rust toolchain for Xtensa chips and the Xtensa GCC/Clang used to compile the TinyPawn C code. The checked build used `esp` cargo 1.100.0-nightly with GCC esp-16.1.0.
- [espflash](https://github.com/esp-rs/espflash) (checked with 4.7.0) to make the merged image.
- [esptool](https://github.com/espressif/esptool) (checked with 5.7.0) to flash. The helper script expects it in a local virtual environment:

```bash
git clone https://github.com/mohammedterryjack/pocketchess.git
cd pocketchess
python3 -m venv venv
venv/bin/pip install esptool
```

### 2. Build

`build.sh` expects the project at `~/ai/pocketchess` and sources `export-esp.sh`, which points at the espup install paths. If you cloned somewhere else, edit those two paths first.

```bash
./build.sh
```

This builds `firmware/` for `xtensa-esp32s3-none-elf` and writes `release/pocketchess-app-merged.bin` (bootloader, partition table and firmware in one image).

### 3. Flash

Connect the CrowPanel over USB. It usually appears as `/dev/ttyUSB0`.

```bash
./flash.sh /dev/ttyUSB0
```

`flash.sh` writes the firmware at `0x0` and the TinyPawn weights `weights/david.bin` at `0x300000`. The weights only need flashing once. To watch the logs: `espflash monitor --port /dev/ttyUSB0` (115200 baud).

### 4. Restore the factory firmware (optional)

The original Elecrow factory flash was backed up before the first flash. It is not in this repository. `backup/restore_flash.sh` restores it from `backup/original_flash.bin` if you have that backup.

### Host simulator and tests

`sim/` builds the same game and graphics code for a PC and renders the screen to image files, which is handy for UI work without the board:

```bash
cd sim
cargo run --release     # renders sample screens to ../ux-review
cargo test --release    # 10 adversarial tests, including a 10,000-step random input fuzz
```

## How to play

**Controls**

| Control | In a game | In a menu |
| --- | --- | --- |
| UP / DOWN | Move through the choices | Move through the menu |
| OK | Select | Choose the highlighted item |
| OK, long press (0.7 s or more) | Play the AI hint, or stop the AI early while it thinks | |
| BACK | Go back one step; with nothing selected, undo the last move | Close the menu |
| MENU | Open the menu | Close the menu |

**Making a move** takes up to three steps:

1. **Piece type.** A strip at the bottom shows only the piece types that can move (`P N B R Q K`). UP/DOWN choose, OK confirms. If only one piece of that type can move, this step jumps straight to the destinations.
2. **Piece.** If several pieces of that type can move, choose one, ordered left to right.
3. **Destination.** Legal destinations are marked on the board. UP/DOWN cycle through them, with a preview such as `Bxf7+`, and OK plays the move.

For example, `1. e4` from the start is just OK, OK.

**Menu** (MENU): White side, Black side, White engine, Black engine, Play As, Play Hint, New Game, Setup Board / Practice, Undo, Think Time, Difficulty, Flip Board, Save Game, Sleep.

- **Sides.** White and Black are each set to `Player`, `Player + AI Assist` or `Full AI`. The default is White as Player + AI Assist (AI 1) against Black as Full AI (AI 2).
- **Engines.** Each side's engine is `AI 1 (Rust NNUE)`, `AI 2 (TinyPawn)` or `Hybrid (AI 1+2)`.
- **AI Assist** shows `HINT`, the evaluation and the search depth on the right panel. Play any move you like, or long-press OK to play the hint.
- **AI vs AI.** If both sides are Full AI, the engines play each other, for example AI 1 against AI 2. OK pauses and resumes.
- **Play As** switches you to Black and flips the board.
- **Setup Board / Practice** lets you place pieces to start from any position, with presets: K+Q vs K mate, K+R vs K mate, pawn endgame, Italian middlegame and a back-rank tactic.
- **Think Time** sets the AI's time per move (from instant up to 30 s or unlimited). **Difficulty** goes from 1 to 8.
- The game and settings are saved to flash automatically, so they survive a power cycle. After 10 minutes idle the board saves and goes to sleep.

## How the AI runs on the device

- **Two cores.** Core 0 runs the UI, the buttons, the e-paper refresh and saving. Core 1 is a dedicated engine worker that runs whichever engine the side to move uses.
- **AI 1, Rust NNUE.** Iterative-deepening alpha-beta search with an NNUE evaluation. Its transposition table sits in PSRAM: 611,669 entries, about 7.2 MB. Hot NNUE code uses the ESP32-S3 SIMD instructions.
- **AI 2, TinyPawn *David*.** A 0.88M-parameter transformer stored as INT8 weights (955,504 bytes) in its own flash partition at `0x300000`. At boot the weights are copied into a 1 MB PSRAM buffer, and inference uses the ESP32-S3 PIE SIMD kernels from TinyPawn. It scores the legal moves in one forward pass, with no search tree.
- **Hybrid.** TinyPawn gives a quick neural move, then the Rust NNUE search refines the choice.

### Memory (8 MB flash, 8 MB PSRAM)

| Partition | Offset | Size | Use |
| --- | --- | --- | --- |
| `factory` | `0x010000` | 3,008 KB | Firmware (about 462 KB of the app image) |
| `tinypawn` | `0x300000` | 1,024 KB | TinyPawn `david.bin` (955,504 B) |
| `savegame` | `0x400000` | 64 KB | Saved game and settings, with CRC32 |

In PSRAM, 1 MB holds the TinyPawn weights and about 7.2 MB the Rust NNUE transposition table. About 121 KB of the 160 KB internal heap stays free while both engines are loaded.

### Measured on the CrowPanel (ESP32-S3 at 240 MHz)

| Engine | Position | Time | Result |
| --- | --- | --- | --- |
| AI 1 Rust NNUE | Start position, 3 s budget | 3,002 ms | depth 9, 71,168 nodes, about 23,700 nodes/s, e4 |
| AI 1 Rust NNUE | Italian middlegame, 1 s | 1,002 ms | depth 7, about 22,000 nodes/s |
| AI 1 Rust NNUE | Italian middlegame, 5 s | 5,008 ms | depth 11, about 23,700 nodes/s |
| AI 2 TinyPawn | Start position | 661 ms | d4, 55% win estimate |
| AI 2 TinyPawn | Italian middlegame | 662 ms | Ba4, 53% win estimate |

On-chip self-tests passed 7/7, including cancelling a search (a 5 s search stopped within about 10 ms), castling, en passant, promotion, checkmate, stalemate, threefold repetition, undo and flash save/load. The host test suite passed 10/10. More detail is in [docs/development-notes.md](docs/development-notes.md).

## Repository layout

```
firmware/     PocketChess firmware (Rust, esp-hal / Embassy)
sim/          Host simulator and test suite
refs/         Vendored upstream engines: esp32-rust-chess and TinyPawn (with their licences)
weights/      TinyPawn david.bin weights
docs/         Photos and development notes
build.sh      Build the merged firmware image
flash.sh      Flash firmware and TinyPawn weights
```

## Credits and licences

PocketChess's own code is released under the MIT License, copyright (c) 2026 Mohammed Terry-Jack: see [LICENSE](LICENSE). The bundled third-party engines and libraries keep their own licences and copyright notices:

- [ESP32 Rust Chess](https://github.com/j3corre/esp32-rust-chess) by Jan Blaha, MIT License. It provides the chess rules (`chess-core`) and the NNUE search engine (`chess-engine`) used as AI 1. Its search and evaluation began as a Rust port of tinychess/Dog by Folkert van Heusden (MIT). Licence: [refs/esp32-rust-chess/LICENSE](refs/esp32-rust-chess/LICENSE), third-party notes: [refs/esp32-rust-chess/THIRD_PARTY.md](refs/esp32-rust-chess/THIRD_PARTY.md).
- [TinyPawn](https://github.com/Xtardy/tinypawn) by Xavier Tardy, MIT License, derived from the pawn model architecture and training code by Deven Joshi. It provides the *David* INT8 transformer used as AI 2 (`pawn_int8.c`, `dot22_s3.S`, `chess_pos.c`) and its weights `david.bin`. Licence: [refs/tinypawn/LICENSE](refs/tinypawn/LICENSE).
- `xtensa-lx-rt` (vendored under `firmware/vendor/`), MIT OR Apache-2.0.
- Elecrow CrowPanel 2.13" V1.2 reference code, for the JD79661 display register tables and refresh waveforms.
- The chess piece sprites and fonts are drawn for this project.
- Rust crates from crates.io (esp-hal, Embassy and others), each under its own licence, mostly MIT and/or Apache-2.0.

### MIT notice, ESP32 Rust Chess

```
MIT License

Copyright (c) 2026 Jan Blaha

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### MIT notice, TinyPawn

```
MIT License

Copyright (c) 2026 Xavier Tardy
Copyright (c) 2026 Deven Joshi (pawn: model architecture and training code this project is derived from)

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
