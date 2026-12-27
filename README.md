# PocketChess — Standalone Hybrid E-Ink Chess Computer

**Target Hardware:** Elecrow CrowPanel 2.13" V1.2 E-Paper HMI Display (ESP32-S3, 240 MHz dual-core, 8 MB Octal PSRAM, 8 MB Quad Flash, JD79661 250x122 monochrome e-paper).  
**Connectivity:** 100% offline — Wi-Fi and Bluetooth are completely omitted from the firmware.

---

## Key Features

### 1. Natural & Intuitive Controls
- **3-Way Nav Switch (`UP`, `DOWN`, `OK`) + `MENU` + `BACK`:**
  - **Piece selection:** Only pieces with legal moves are selectable, ordered visually **left-to-right, front-to-back** from your current board orientation (automatically flips when you flip the board).
  - **Move selection:** Pressing `OK` locks the piece and shows crisp dots/rings on all legal destinations; `UP`/`DOWN` cycles destinations in visual order, `OK` plays the move, `BACK` cancels selection (or undoes your last move when no piece is selected).
  - **Instant partial refresh (DU LUT):** Every cursor step updates with minimal flicker, with automatic full GC refresh every 10 partials to keep the glass ghost-free.
  - **Long-press `OK` (>= 0.7 s):** Plays the live AI suggested move (in **AI Advisor** mode) or forces an early stop when the AI is thinking.

### 2. Four Game Modes (Two Ways to Use AI + AI Duel)
1. **Play vs AI** — Play as White or Black against the selected AI engine (`Hybrid`, `Rust NNUE`, or `TinyPawn`).
2. **AI Move Advisor** — Enter moves for either or both sides while the AI continuously calculates and displays the **best next move**, genuine **evaluation** (centipawns / mate-in-N / win%), and **search depth** on the right panel. Long-press `OK` (or use **Menu -> Play Suggested Move**) to execute the suggestion.
3. **Rust vs TinyPawn (AI Face-Off)** — Watch both AI architectures duel move-by-move on-device:
   - **RUST:** Alpha-beta search + NNUE (`esp32-rust-chess`, 7.17 MB PSRAM transposition table)
   - **TPWN:** INT8 Transformer (`TinyPawn` *David* 1M-param network, ESP32-S3 PIE SIMD from PSRAM)
   - Toggle sides (**RUST(W) vs TPWN(B)** or **TPWN(W) vs RUST(B)**) in the menu; the right panel shows which engine is to move along with its real eval/depth/win%.
4. **2-Player (Pass & Play)** — Pure local human-vs-human chess with full rules enforcement and undo.

### 3. Hybrid Dual-Engine Architecture
- **Core 0:** Embassy async UI, debounced GPIO input, JD79661 e-paper partial/full refresh, CRC32 flash persistence, and 10-minute idle deep-sleep.
- **Core 1:** Dedicated chess engine worker running **TinyPawn** (INT8 transformer with ESP32-S3 SIMD assembly `dot22_s3.S`) and **Rust Chess NNUE** (IRAM-resident SIMD accumulator + 611,669-entry PSRAM transposition table).
- **Hybrid Mode:** TinyPawn produces a strong neural move in ~0.66 s, then Rust Chess NNUE refines it with deep tactical alpha-beta search.
- **Flash Auto-Save (`0x400000`):** Games and settings persist across reboots with CRC32 integrity checks using `esp-storage`'s `multicore_auto_park()`.

---

## Verified Hardware & Pinout (CrowPanel 2.13" V1.2)

| Signal | GPIO | Notes |
| --- | --- | --- |
| Display Power Enable | `GPIO7` | Active HIGH |
| Display SPI SCK / MOSI | `GPIO12` / `GPIO11` | Software SPI to JD79661 |
| Display CS / DC / RES | `GPIO14` / `GPIO13` / `GPIO10` | Active-low CS & RES |
| Display BUSY | `GPIO9` | Active-LOW on V1.2 JD79661 |
| Nav Switch UP / DOWN / OK | `GPIO6` / `GPIO4` / `GPIO5` | Active-low with internal pull-up |
| MENU / BACK Buttons | `GPIO2` / `GPIO1` | Active-low with internal pull-up |
| Status LED | `GPIO19` | Blinks during AI search |
| Battery ADC | *Not wired on V1.2* | Battery % is intentionally omitted (never fabricated) |

### Display Orientation Math (JD79661 V1.2)
With Elecrow's V1.2 Panel Setting (`0x00 = 0xF7, 0x8A`), the native 122x250 portrait framebuffer maps to 250x122 landscape as:
- `xpoint = y` (`0..121`, top-to-bottom)
- `ypoint = x` (`0..249`, left-to-right)
- `addr = (xpoint >> 3) + ypoint * 16`, `mask = 0x80 >> (xpoint & 7)`

*(Elecrow's Arduino V1.2 sample uses `ypoint = 249 - x` and compensates with right-to-left character drawing; using `ypoint = x` directly ensures all text, board coordinates, and pieces render naturally left-to-right, right-side-up without mirroring.)*

---

## Real On-Chip Benchmarks (ESP32-S3 @ 240 MHz, 8 MB Octal PSRAM @ 80 MHz)

All measurements were taken live on the target CrowPanel 2.13" V1.2 over UART0 (`/dev/ttyUSB0`):

### Rust Chess NNUE (611,669-entry / 7,167 KB PSRAM TT)
| Position | Budget | Depth | Nodes | NPS | Best Move | Eval | Elapsed |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Startpos | 3 s | **9** | 71,168 | **23,706** | `e2e4` | +0.46 | 3,002 ms |
| Midgame Italian (`r1bq1rk1/... w - - 0 7`) | 1 s | **7** | 22,016 | **21,972** | `c3a4` | +0.43 | 1,002 ms |
| Midgame Italian | 3 s | **9** | 71,680 | **23,782** | `c3a4` | +0.34 | 3,014 ms |
| Midgame Italian | 5 s | **11** | 118,784 | **23,718** | `c3a4` | +0.58 | 5,008 ms |

### TinyPawn *David* INT8 Transformer (ESP32-S3 PIE SIMD from PSRAM)
| Position | Elapsed | Best Move | Win % | Weights / Workspace |
| --- | --- | --- | --- | --- |
| Startpos | **661 ms** | `d2d4` | 55% | 955,504 B PSRAM / 36,616 B |
| Midgame Italian | **662 ms** | `c3a4` | 53% | 955,504 B PSRAM / 36,616 B |

### Rust vs TinyPawn Face-Off (Live On-Chip 4-Ply Verification)
1. **Ply 1 (`RUST`):** `e2e4` — depth 9, +0.30, 1,002 ms
2. **Ply 2 (`TPWN`):** `c7c5` — 50% win, 662 ms
3. **Ply 3 (`RUST`):** `g1f3` — depth 6, +0.37, 1,010 ms
4. **Ply 4 (`TPWN`):** `b8c6` — 47% win, 661 ms

### On-Chip Self-Test Summary (7/7 Passed)
- **Search cancellation:** 5 s Rust search cancelled at 150 ms -> Core 1 aborted in ~10 ms (follow-up 662 ms TinyPawn completed in 672 ms total).
- **Rules & Undo:** Castling (`e1g1`), en passant (`e5d6`), pawn promotion (`e7e8q`), Scholar's Mate checkmate, stalemate, 3-fold repetition, and 2-ply undo all passed.
- **Flash Save/Load (`0x400000`):** Saved 3-ply `AiAdvisor` game with CRC32 (`0xd02e5780`), read back and verified exact position hash & mode, then reset clean.

---

## Memory & Flash Layout (8 MB Flash, 8 MB PSRAM)

| Partition | Offset | Size | Usage |
| --- | --- | --- | --- |
| `nvs` | `0x009000` | 24 KB | Reserved |
| `phy_init` | `0x00f000` | 4 KB | Reserved (unused, Wi-Fi/BT disabled) |
| `factory` | `0x010000` | 3,008 KB | PocketChess firmware (**411,232 B** used, 13.35%) |
| `tinypawn` | `0x300000` | 1,024 KB | TinyPawn `david.bin` (**955,504 B**, `TPW1` header) |
| `savegame` | `0x400000` | 64 KB | Persistent game + settings with CRC32 |

- **PSRAM (8,192 KB @ 80 MHz Octal):** 1,024 KB TinyPawn weights buffer + **7,167 KB** Rust Chess TT (611,669 entries).
- **Internal SRAM Heap:** 163,840 B total; 120,932 B free / 42,908 B used during active dual-engine operation.

---

## Build, Flash & Restore (on Dell GB10)

### Build Release Firmware
```bash
~/ai/pocketchess/build.sh
```
Produces `~/ai/pocketchess/release/pocketchess-app-merged.bin` (466 KB, SHA256 `2e7d7638bfc6a8964c8a57210bbfbe709017fee924916c03350bc7844d173cd5`).

### Flash Firmware + Weights
```bash
# App (bootloader + partition table + firmware) at 0x0:
~/ai/pocketchess/venv/bin/esptool --chip esp32s3 --port /dev/ttyUSB0 --baud 921600 write-flash \
  0x0 ~/ai/pocketchess/release/pocketchess-app-merged.bin

# TinyPawn weights at 0x300000 (only needed once; already flashed & verified):
~/ai/pocketchess/venv/bin/esptool --chip esp32s3 --port /dev/ttyUSB0 --baud 921600 write-flash \
  0x300000 ~/ai/pocketchess/weights/david.bin
```

### Restore Factory Elecrow Firmware
A complete verified 8 MB factory flash backup is stored at `~/ai/pocketchess/backup/original_flash.bin` (SHA256 `74e14af9e25dd9caa4b6a8b397673af0337cf7c550802ccafaefe4019d62aa53`):
```bash
~/ai/pocketchess/backup/restore_flash.sh
```

---

## Attribution & Licenses
- **esp32-rust-chess** (MIT License) — `chess-core` and `chess-engine` NNUE search engine.
- **TinyPawn** (MIT License) — *David* INT8 transformer (`pawn_int8.c`, `dot22_s3.S`, `david.bin`).
- **Elecrow CrowPanel 2.13" V1.2** — JD79661 reference register tables and LUTs.

---

## Phase 4 UX Overhaul & Host Simulator (`~/ai/pocketchess/sim/`)

Following real hardware testing on the 2.13" e-paper display, PocketChess was upgraded with a pixel-accurate host simulator and comprehensive UX overhaul:

### UX Improvements Implemented
- **Zero-Drop Input Queue + 120 ms Burst Coalescing (`src/epd.rs`, `src/main.rs`):** Button GPIOs are polled every ~2 ms *during* JD79661 e-paper partial refreshes (`refresh_partial_with`). `UP`/`DOWN` fire immediately on press (20 ms debounce) with 170 ms auto-repeat, and rapid dial flicks coalesce into a single crisp partial refresh.
- **Smart Cursor Defaults & Move Ordering (`src/game.rs`):** Cursor automatically defaults to the AI's suggested piece, `e2` on move 1, or capturing/central pieces; destinations put captures/checks/forward center moves first (playing `1. e2-e4` is now `OK`, `OK` — 2 clicks!).
- **1-Press Quick Undo & Duel Pause:** Pressing `BACK` with no piece selected immediately undoes the last turn; pressing `OK` during **Rust vs TinyPawn** pauses/resumes the AI duel.
- **Crisp 1-Bit E-Ink Readability (`src/gfx.rs`):** Lighter 12.5% dark-square dither, white-haloed legal-move dots, bold 2px capture corner brackets, live `PICK (6/10) Pe2` and `PLAY MOVE (1/6) Bxf7+` previews, contextual 2-line button legend, and a flattened Menu (`Mode`, `Play Suggested`, `New Game`, `Undo` on Page 1 with scrollbar).

### Measured BEFORE vs AFTER User-Test Metrics
| User Journey | BEFORE | AFTER |
| --- | --- | --- |
| Play `1. e2-e4` | 7 clicks, 7 refreshes, 2,660 ms | **2 clicks (`OK`, `OK`)**, 2–3 refreshes (~760–1,400 ms) |
| Play `1. g1-f3` | 5 clicks, 5 refreshes, 1,900 ms | **4 clicks**, 3 refreshes, 1,400 ms |
| Undo last move | 9 clicks (menu), 8 refreshes, 3,040 ms | **1 click (`BACK`)**, 1 refresh, **380 ms** |
| Switch to Rust vs TinyPawn Duel | 13 clicks, 13 refreshes, 4,940 ms | **4 clicks**, 4 refreshes, **1,520 ms** |
| Rapid 5-click dial flick burst (350 ms) | 1/5 steps (**4 dropped!**), 1,900 ms | **5/5 steps (0 dropped!)**, 1 refresh, **510 ms** |

### Running the Host Simulator
```bash
cd ~/ai/pocketchess/sim && cargo run --release -- after
```
Updated Release Binary SHA256 (`~/ai/pocketchess/release/pocketchess-app-merged.bin`, 475 KB): `c88a52d6cb3784e1e4c16fcfa0547cb531049e167aaa9d34ff523ae896b9d22c`.

---

## Phase 5 — Flexible Per-Side Player / AI Assist / Full AI + AI 1 / AI 2 Configuration

Both **White** and **Black** can now be configured independently to any combination of:
- **`Player (No AI)`** — Human only, zero AI search on that side's turn.
- **`Player + AI Assist`** — Human controls the pieces while the side's configured AI streams a live `HINT` + eval on the right panel; you can freely ignore it and make any move, or **long-press `OK`** (or pick `Menu -> Play Hint`) to play it.
- **`Full AI`** — Plays automatically with that side's configured engine (`OK` pauses/resumes when both sides are Full AI).

### Per-Side Engines & Defaults
- **White Engine (`W AI`):** Default **`AI 1 (Rust NNUE)`** — configurable to `AI 1 (Rust NNUE)`, `AI 2 (TinyPawn)`, or `Hybrid (AI 1+2)`.
- **Black Engine (`B AI`):** Default **`AI 2 (TinyPawn)`** — configurable to `AI 1 (Rust NNUE)`, `AI 2 (TinyPawn)`, or `Hybrid (AI 1+2)`.
- **Default Matchup:** `White: Player + AI Assist (AI 1)` vs `Black: Full AI (AI 2)`.
- **`Play As: White / Black`:** Flips the board and swaps human/AI roles automatically when playing human vs AI.
- **Flash Save Schema (`PCH2`, `0x400000`):** Persists per-side roles, per-side engines, `Play As`, board orientation, think time, difficulty, and moves with CRC32.

Final Release Binary SHA256 (`~/ai/pocketchess/release/pocketchess-app-merged.bin`, 477 KB): `4d522d8a565d7a6a7992600d053a10eca858d1aa8a5dd1c0f84a04b8c3bd58e8`.

---

## Phase 6 — Piece-Type Quick-Jump & Setup Board / Targeted Practice

### Piece-Type Quick-Jump (`P / N / B / R / Q / K -> piece -> destination`)
- **Stage 1 (`PickKind`):** Horizontal pill strip (`[P] N B R Q K`) showing only piece types that have legal moves, highlighting all movable pieces of that type on the board.
- **Auto-Skip:** If only **1** piece of the focused type can move (e.g. Queen, King, lone Bishop), pressing `OK` skips `PickPiece` and jumps straight to `PickDest`.
- **Stage 2 (`PickPiece`):** Strictly left-to-right visual ordering (`UP` = left, `DOWN` = right) with a live neighbor carousel (`<d2 [e2] f2>`) and live legal destination dots on the board.
- **Stage 3 (`PickDest`):** Smart-ordered destinations (hint / captures / checks / forward-center first) with large SAN preview (`Bxf7+`) and neighbor strip (`<b3 [f7] e6>`).
- **Full `BACK` Cascade:** `PickDest -> PickPiece -> PickKind -> Quick Undo`.

### Setup Board / Targeted Practice (`Menu -> Setup Board / Practice`)
- Roll `UP`/`DOWN` to move across squares, press `OK` to cycle pieces (`Empty -> WP..WK -> BP..BK`), **long-press `OK`** to clear a square immediately.
- Press `MENU` inside Setup for **Play: White to Move**, **Play: Black to Move**, 5 practice presets (**K+Q vs K Mate**, **K+R vs K Mate**, **Pawn Endgame**, **Italian Midgame**, **Back-Rank Tactic**), **Clear Board (K+K only)**, and **Reset to Standard Start**.
- Custom starting positions persist across Undo and power cycles in the **`PCH3`** CRC32 flash save format at `0x400000`.

Final Release Binary SHA256 (`~/ai/pocketchess/release/pocketchess-app-merged.bin`, 525056 bytes): `a5b43f797c764dcc47288c5384d6aef26445cf7f0f13663296777196ad4bcf80`.

---

## Phase 7 — E-paper residue / ghosting on screen changes

Root causes:
- Elecrow V1.2 JD79661 `lut_GC()` / `lut_DU()` alternate which waveform is written to registers 0x22 and 0x23 on successive refreshes (`lut_flag`). PocketChess always wrote R22 to 0x22 and R23 to 0x23, so drive polarity was not rotated and black-to-white pixels could leave residue.
- Every UI update, including Game/Menu/Setup layout changes, used the fast DU partial refresh, and a full GC refresh only ran after 10 partials.

Fix:
- Alternate R22/R23 exactly as the V1.2 reference, and reset the flag on panel init.
- Full GC refresh on any `UiScreen` change, New Game, Flip Board, Play As, setup preset load, and clear/reset of the setup board.
- Full GC refresh after every 5 partial refreshes.
- Button polling stays active during full refresh.

Release SHA256: `8b82450d4307441d890521b644c8e73401220efba912e56bd600ae43895cf7c3` (526736 bytes).
---

## Phase 8 — Adversarial End-to-End Testing, Code Audit & Polish

- **Bug fixes caught by audit:**
  - Cleared stale `best_move` after CPU plays a move so `to_san` never formats the previous turn's move on the next turn.
  - AI Assist completion now turns off the status LED, sets engine status `Ready`, and triggers an immediate final UI refresh.
  - Guarded CPU move application and `gfx::to_san` against `Move::NULL` or non-legal moves.
  - Entering Board Setup cancels any active Core 1 search and turns off the LED.
  - Setup Board now infers `KQkq` castling rights when Kings and Rooks sit on their home squares.
  - Ultra-long games (>256 plies) rebase `start_pos` automatically so `Undo` and `PCH3` saves never desync.
- **Panic safety & cleanliness:** Removed `.expect()` from `storage.rs` (`with_flash` returns `Option`), extracted pure `encode_saved` / `decode_saved` for `PCH3`, removed unused `epd.rs` methods (**0 Rust compiler warnings** on ESP32-S3 and host simulator), and consolidated `sim/src/` modules.
- **Adversarial test suite (`cd sim && cargo test --release`):** 10/10 tests passed (promotion Q/R/B/N + capture-mate + undo, castling + setup inference, normal & pinned en passant + undo, checkmate/stalemate/50-move/3-fold/material + recovery, flipped visual ordering, all 81 SideControl x EngineKind combos, all 5 Setup presets + invalid-position rejection, >256-ply rebase, `PCH3` corruption suite, and a 10,000-step random input fuzz test across all screens).
- **Release Binary:** `pocketchess-app-merged.bin` (527712 bytes, SHA256 `eef860e46ed72f098a58de77a3a45123eb71b2aa1b01cd7a4394211242535b82`).
