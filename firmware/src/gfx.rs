//! Minimalist Retro Monochrome Chess UI for 250x122 E-Paper Display
//! - Custom 5x7 & 10x14 bitmap font (no Unicode dependency)
//! - Custom 15x15 monochrome pixel-art chess pieces (White outlined, Black filled)
//! - Left 122x122: Full 8x8 chessboard (15x15 squares + 1px border)
//! - Right 126x122: Best move (large), eval, depth, time, engine status, controls

use chess_core::{Color, Move, PieceKind, Square, legal_moves, to_san};
use crate::epd::Epd;
use crate::game::{EngineKind, GameState, MenuChoice, SelectionStage, SetupMenuChoice, SideControl, TimePreset, UiScreen, kind_char, kind_name, sq_name};

// Classic 5x7 bitmap font (ASCII 32..=95: space through '_')
// Each glyph is 5 columns (LSB = top row, 7 bits used).
const FONT5X7: [[u8; 5]; 64] = [
    [0x00,0x00,0x00,0x00,0x00], // ' '
    [0x00,0x00,0x5F,0x00,0x00], // '!'
    [0x00,0x07,0x00,0x07,0x00], // '"'
    [0x14,0x7F,0x14,0x7F,0x14], // '#'
    [0x24,0x2A,0x7F,0x2A,0x12], // '$'
    [0x23,0x13,0x08,0x64,0x62], // '%'
    [0x36,0x49,0x55,0x22,0x50], // '&'
    [0x00,0x05,0x03,0x00,0x00], // '''
    [0x00,0x1C,0x22,0x41,0x00], // '('
    [0x00,0x41,0x22,0x1C,0x00], // ')'
    [0x14,0x08,0x3E,0x08,0x14], // '*'
    [0x08,0x08,0x3E,0x08,0x08], // '+'
    [0x00,0x50,0x30,0x00,0x00], // ','
    [0x08,0x08,0x08,0x08,0x08], // '-'
    [0x00,0x60,0x60,0x00,0x00], // '.'
    [0x20,0x10,0x08,0x04,0x02], // '/'
    [0x3E,0x51,0x49,0x45,0x3E], // '0'
    [0x00,0x42,0x7F,0x40,0x00], // '1'
    [0x42,0x61,0x51,0x49,0x46], // '2'
    [0x21,0x41,0x45,0x4B,0x31], // '3'
    [0x18,0x14,0x12,0x7F,0x10], // '4'
    [0x27,0x45,0x45,0x45,0x39], // '5'
    [0x3C,0x4A,0x49,0x49,0x30], // '6'
    [0x01,0x71,0x09,0x05,0x03], // '7'
    [0x36,0x49,0x49,0x49,0x36], // '8'
    [0x06,0x49,0x49,0x29,0x1E], // '9'
    [0x00,0x36,0x36,0x00,0x00], // ':'
    [0x00,0x56,0x36,0x00,0x00], // ';'
    [0x08,0x14,0x22,0x41,0x00], // '<'
    [0x14,0x14,0x14,0x14,0x14], // '='
    [0x00,0x41,0x22,0x14,0x08], // '>'
    [0x02,0x01,0x51,0x09,0x06], // '?'
    [0x32,0x49,0x79,0x41,0x3E], // '@'
    [0x7E,0x11,0x11,0x11,0x7E], // 'A'
    [0x7F,0x49,0x49,0x49,0x36], // 'B'
    [0x3E,0x41,0x41,0x41,0x22], // 'C'
    [0x7F,0x41,0x41,0x22,0x1C], // 'D'
    [0x7F,0x49,0x49,0x49,0x41], // 'E'
    [0x7F,0x09,0x09,0x09,0x01], // 'F'
    [0x3E,0x41,0x49,0x49,0x7A], // 'G'
    [0x7F,0x08,0x08,0x08,0x7F], // 'H'
    [0x00,0x41,0x7F,0x41,0x00], // 'I'
    [0x20,0x40,0x41,0x3F,0x01], // 'J'
    [0x7F,0x08,0x14,0x22,0x41], // 'K'
    [0x7F,0x40,0x40,0x40,0x40], // 'L'
    [0x7F,0x02,0x0C,0x02,0x7F], // 'M'
    [0x7F,0x04,0x08,0x10,0x7F], // 'N'
    [0x3E,0x41,0x41,0x41,0x3E], // 'O'
    [0x7F,0x09,0x09,0x09,0x06], // 'P'
    [0x3E,0x41,0x51,0x21,0x5E], // 'Q'
    [0x7F,0x09,0x19,0x29,0x46], // 'R'
    [0x46,0x49,0x49,0x49,0x31], // 'S'
    [0x01,0x01,0x7F,0x01,0x01], // 'T'
    [0x3F,0x40,0x40,0x40,0x3F], // 'U'
    [0x1F,0x20,0x40,0x20,0x1F], // 'V'
    [0x3F,0x40,0x38,0x40,0x3F], // 'W'
    [0x63,0x14,0x08,0x14,0x63], // 'X'
    [0x07,0x08,0x70,0x08,0x07], // 'Y'
    [0x61,0x51,0x49,0x45,0x43], // 'Z'
    [0x00,0x7F,0x41,0x41,0x00], // '['
    [0x02,0x04,0x08,0x10,0x20], // '\'
    [0x00,0x41,0x41,0x7F,0x00], // ']'
    [0x04,0x02,0x01,0x02,0x04], // '^'
    [0x40,0x40,0x40,0x40,0x40], // '_'
];

// Lowercase a..z (compact 5x7)
const FONT_LOWER: [[u8; 5]; 26] = [
    [0x20,0x54,0x54,0x54,0x78], // a
    [0x7F,0x48,0x44,0x44,0x38], // b
    [0x38,0x44,0x44,0x44,0x20], // c
    [0x38,0x44,0x44,0x48,0x7F], // d
    [0x38,0x54,0x54,0x54,0x18], // e
    [0x08,0x7E,0x09,0x01,0x02], // f
    [0x0C,0x52,0x52,0x52,0x3E], // g
    [0x7F,0x08,0x04,0x04,0x78], // h
    [0x00,0x44,0x7D,0x40,0x00], // i
    [0x20,0x40,0x44,0x3D,0x00], // j
    [0x7F,0x10,0x28,0x44,0x00], // k
    [0x00,0x41,0x7F,0x40,0x00], // l
    [0x7C,0x04,0x18,0x04,0x78], // m
    [0x7C,0x08,0x04,0x04,0x78], // n
    [0x38,0x44,0x44,0x44,0x38], // o
    [0x7C,0x14,0x14,0x14,0x08], // p
    [0x08,0x14,0x14,0x18,0x7C], // q
    [0x7C,0x08,0x04,0x04,0x08], // r
    [0x48,0x54,0x54,0x54,0x20], // s
    [0x04,0x3F,0x44,0x40,0x20], // t
    [0x3C,0x40,0x40,0x20,0x7C], // u
    [0x1C,0x20,0x40,0x20,0x1C], // v
    [0x3C,0x40,0x30,0x40,0x3C], // w
    [0x44,0x28,0x10,0x28,0x44], // x
    [0x0C,0x50,0x50,0x50,0x3C], // y
    [0x44,0x64,0x54,0x4C,0x44], // z
];

fn glyph(c: u8) -> [u8; 5] {
    if (32..=95).contains(&c) {
        FONT5X7[(c - 32) as usize]
    } else if (b'a'..=b'z').contains(&c) {
        FONT_LOWER[(c - b'a') as usize]
    } else {
        [0; 5]
    }
}

pub fn draw_rect(epd: &mut Epd, x: i32, y: i32, w: i32, h: i32, black: bool) {
    for dx in 0..w {
        epd.set_pixel(x + dx, y, black);
        epd.set_pixel(x + dx, y + h - 1, black);
    }
    for dy in 0..h {
        epd.set_pixel(x, y + dy, black);
        epd.set_pixel(x + w - 1, y + dy, black);
    }
}

pub fn fill_rect(epd: &mut Epd, x: i32, y: i32, w: i32, h: i32, black: bool) {
    for dy in 0..h {
        for dx in 0..w {
            epd.set_pixel(x + dx, y + dy, black);
        }
    }
}

pub fn draw_hline(epd: &mut Epd, x: i32, y: i32, w: i32, black: bool) {
    for dx in 0..w {
        epd.set_pixel(x + dx, y, black);
    }
}

pub fn draw_text(epd: &mut Epd, mut x: i32, y: i32, s: &str, scale: i32, black: bool) {
    for b in s.bytes() {
        let g = glyph(b);
        for (col, &bits) in g.iter().enumerate() {
            for row in 0..7 {
                if (bits & (1 << row)) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            epd.set_pixel(x + (col as i32) * scale + sx, y + row * scale + sy, black);
                        }
                    }
                }
            }
        }
        x += 6 * scale;
    }
}

// Custom 13x13 monochrome pixel-art chess piece sprites (drawn centered in 15x15 squares).
// Each row is a 13-bit mask (bit 12 = leftmost, bit 0 = rightmost).
// For White pieces: outline=BLACK, interior=WHITE (so crisp on both light and dark squares!).
// For Black pieces: silhouette=BLACK with 1px WHITE halo on dark squares.
struct PieceSprite {
    mask: [u16; 13],  // full silhouette
    inner: [u16; 13], // white interior for white pieces (and subtle detail for black pieces)
}

const PAWN_SPRITE: PieceSprite = PieceSprite {
    mask: [
        0b0000000000000,
        0b0000011100000,
        0b0000111110000,
        0b0000111110000,
        0b0000011100000,
        0b0000111110000,
        0b0000011100000,
        0b0000011100000,
        0b0000111110000,
        0b0001111111000,
        0b0011111111100,
        0b0011111111100,
        0b0000000000000,
    ],
    inner: [
        0b0000000000000,
        0b0000000000000,
        0b0000011100000,
        0b0000011100000,
        0b0000000000000,
        0b0000011100000,
        0b0000001000000,
        0b0000001000000,
        0b0000011100000,
        0b0000111110000,
        0b0001111111000,
        0b0000000000000,
        0b0000000000000,
    ],
};

const ROOK_SPRITE: PieceSprite = PieceSprite {
    mask: [
        0b0011011101100,
        0b0011011101100,
        0b0011111111100,
        0b0001111111000,
        0b0001111111000,
        0b0001111111000,
        0b0001111111000,
        0b0001111111000,
        0b0011111111100,
        0b0011111111100,
        0b0111111111110,
        0b0111111111110,
        0b0000000000000,
    ],
    inner: [
        0b0000000000000,
        0b0000001000000,
        0b0001111111000,
        0b0000111110000,
        0b0000111110000,
        0b0000111110000,
        0b0000111110000,
        0b0000111110000,
        0b0001111111000,
        0b0001111111000,
        0b0011111111100,
        0b0000000000000,
        0b0000000000000,
    ],
};

const KNIGHT_SPRITE: PieceSprite = PieceSprite {
    mask: [
        0b0000011000000,
        0b0000111110000,
        0b0001111111000,
        0b0011111111100,
        0b0111111111100,
        0b0111001111100,
        0b0000011111000,
        0b0000111110000,
        0b0001111111000,
        0b0011111111100,
        0b0111111111110,
        0b0111111111110,
        0b0000000000000,
    ],
    inner: [
        0b0000000000000,
        0b0000011000000,
        0b0000101110000,
        0b0001111110000,
        0b0011111111000,
        0b0000000111000,
        0b0000001110000,
        0b0000011100000,
        0b0000111110000,
        0b0001111111000,
        0b0011111111100,
        0b0000000000000,
        0b0000000000000,
    ],
};

const BISHOP_SPRITE: PieceSprite = PieceSprite {
    mask: [
        0b0000001000000,
        0b0000011100000,
        0b0000111110000,
        0b0001111111000,
        0b0001111111000,
        0b0001111111000,
        0b0000111110000,
        0b0000011100000,
        0b0000111110000,
        0b0001111111000,
        0b0111111111110,
        0b0111111111110,
        0b0000000000000,
    ],
    inner: [
        0b0000000000000,
        0b0000000000000,
        0b0000011100000,
        0b0000110110000,
        0b0000100010000,
        0b0000110110000,
        0b0000011100000,
        0b0000001000000,
        0b0000011100000,
        0b0000111110000,
        0b0011111111100,
        0b0000000000000,
        0b0000000000000,
    ],
};

const QUEEN_SPRITE: PieceSprite = PieceSprite {
    mask: [
        0b0100101010010,
        0b0100101010010,
        0b0110111110110,
        0b0011111111100,
        0b0011111111100,
        0b0001111111000,
        0b0001111111000,
        0b0001111111000,
        0b0011111111100,
        0b0011111111100,
        0b0111111111110,
        0b0111111111110,
        0b0000000000000,
    ],
    inner: [
        0b0000000000000,
        0b0000000000000,
        0b0000011100000,
        0b0001111111000,
        0b0001111111000,
        0b0000111110000,
        0b0000111110000,
        0b0000111110000,
        0b0001111111000,
        0b0001111111000,
        0b0011111111100,
        0b0000000000000,
        0b0000000000000,
    ],
};

const KING_SPRITE: PieceSprite = PieceSprite {
    mask: [
        0b0000001000000,
        0b0000011100000,
        0b0000001000000,
        0b0011101011100,
        0b0111111111110,
        0b0111111111110,
        0b0011111111100,
        0b0001111111000,
        0b0011111111100,
        0b0011111111100,
        0b0111111111110,
        0b0111111111110,
        0b0000000000000,
    ],
    inner: [
        0b0000000000000,
        0b0000000000000,
        0b0000000000000,
        0b0001000001000,
        0b0011101011100,
        0b0011111111100,
        0b0001111111000,
        0b0000111110000,
        0b0001111111000,
        0b0001111111000,
        0b0011111111100,
        0b0000000000000,
        0b0000000000000,
    ],
};

fn sprite_for(kind: PieceKind) -> &'static PieceSprite {
    match kind {
        PieceKind::Pawn => &PAWN_SPRITE,
        PieceKind::Rook => &ROOK_SPRITE,
        PieceKind::Knight => &KNIGHT_SPRITE,
        PieceKind::Bishop => &BISHOP_SPRITE,
        PieceKind::Queen => &QUEEN_SPRITE,
        PieceKind::King => &KING_SPRITE,
    }
}

fn draw_piece(epd: &mut Epd, x0: i32, y0: i32, kind: PieceKind, color: Color) {
    let sp = sprite_for(kind);
    // White halo around silhouette so pieces pop sharply on dithered dark squares
    for r in 0..13 {
        let m = sp.mask[r];
        if m == 0 {
            continue;
        }
        for c in 0..13 {
            if (m & (1 << (12 - c))) != 0 {
                let px = x0 + 1 + c as i32;
                let py = y0 + 1 + r as i32;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        if dx != 0 || dy != 0 {
                            epd.set_pixel(px + dx, py + dy, false);
                        }
                    }
                }
            }
        }
    }
    // Draw piece body
    for r in 0..13 {
        let m = sp.mask[r];
        let inn = sp.inner[r];
        for c in 0..13 {
            let bit = 1 << (12 - c);
            if (m & bit) != 0 {
                let px = x0 + 1 + c as i32;
                let py = y0 + 1 + r as i32;
                if color == Color::White {
                    // Outlined white piece: border black, interior white
                    let is_inner = (inn & bit) != 0;
                    epd.set_pixel(px, py, !is_inner);
                } else {
                    // Solid black piece
                    epd.set_pixel(px, py, true);
                }
            }
        }
    }
}

/// Minimalist commercial-style startup splash screen:
///   POCKETCHESS
///   Offline Chess Computer
pub fn render_startup(epd: &mut Epd) {
    epd.clear_fb();
    draw_rect(epd, 4, 4, 242, 114, true);
    draw_rect(epd, 6, 6, 238, 110, true);

    // Subtle chess-piece emblems flanking title
    draw_piece(epd, 22, 46, PieceKind::Knight, Color::Black);
    draw_piece(epd, 213, 46, PieceKind::King, Color::White);

    // "POCKETCHESS" at scale 2 (11 chars * 12px = 132px -> centered at x=59)
    draw_text(epd, 59, 40, "POCKETCHESS", 2, true);
    draw_hline(epd, 46, 60, 158, true);
    // "Offline Chess Computer" at scale 1 (22 chars * 6px = 132px -> centered at x=59)
    draw_text(epd, 59, 68, "Offline Chess Computer", 1, true);
    draw_text(epd, 74, 92, "HYBRID RUST + TINYPAWN", 1, true);
}

pub fn render_ui(epd: &mut Epd, state: &GameState) {
    epd.clear_fb();
    match state.screen {
        UiScreen::Game | UiScreen::Promote(_) => {
            render_board(epd, state);
            render_panel(epd, state);
            if let UiScreen::Promote(sel_idx) = state.screen {
                render_promote_overlay(epd, sel_idx);
            }
        }
        UiScreen::Menu => {
            render_menu(epd, state);
        }
        UiScreen::Setup => {
            render_setup_board(epd, state);
            render_setup_panel(epd, state);
        }
        UiScreen::SetupMenu => {
            render_setup_menu(epd, state);
        }
    }
}

fn draw_corner_brackets(epd: &mut Epd, x0: i32, y0: i32, sq: i32, len: i32, thick: i32) {
    for t in 0..thick {
        for d in 0..len {
            epd.set_pixel(x0 + d, y0 + t, true);
            epd.set_pixel(x0 + t, y0 + d, true);
            epd.set_pixel(x0 + sq - 1 - d, y0 + t, true);
            epd.set_pixel(x0 + sq - 1 - t, y0 + d, true);
            epd.set_pixel(x0 + d, y0 + sq - 1 - t, true);
            epd.set_pixel(x0 + t, y0 + sq - 1 - d, true);
            epd.set_pixel(x0 + sq - 1 - d, y0 + sq - 1 - t, true);
            epd.set_pixel(x0 + sq - 1 - t, y0 + sq - 1 - d, true);
        }
    }
}

fn draw_dither_sq(epd: &mut Epd, x0: i32, y0: i32, sq: i32) {
    for py in 0..sq {
        for px in 0..sq {
            if ((px + py * 2) & 3) == 0 && (py & 1) == 0 {
                epd.set_pixel(x0 + px, y0 + py, true);
            }
        }
    }
}

fn render_board(epd: &mut Epd, state: &GameState) {
    const SQ: i32 = 15;
    draw_rect(epd, 0, 0, 122, 122, true);

    let last_from = state.last_move.map(|m| m.from());
    let last_to = state.last_move.map(|m| m.to());

    for row in 0..8 {
        for col in 0..8 {
            let rank = if state.flipped { row } else { 7 - row };
            let file = if state.flipped { 7 - col } else { col };
            let sq = Square::from_coords(file as u8, rank as u8);
            let x0 = 1 + col * SQ;
            let y0 = 1 + row * SQ;
            let is_dark = (file + rank) % 2 == 0;

            if is_dark {
                draw_dither_sq(epd, x0, y0, SQ);
            }

            if last_from == Some(sq) || last_to == Some(sq) {
                draw_corner_brackets(epd, x0, y0, SQ, 3, 1);
            }

            if let Some(p) = state.pos.piece_at(sq) {
                draw_piece(epd, x0, y0, p.kind(), p.color());
            }

            // Stage 1 (PickKind): highlight ALL movable pieces of the currently focused type
            if state.is_kind_highlight(sq) {
                draw_rect(epd, x0, y0, SQ, SQ, true);
            }

            // Legal destination markers (live preview in PickKind(1pc), PickPiece, and PickDest)
            if state.is_legal_dest(sq) {
                if state.pos.piece_at(sq).is_some() {
                    draw_corner_brackets(epd, x0, y0, SQ, 4, 2);
                } else {
                    fill_rect(epd, x0 + 5, y0 + 5, 5, 5, false);
                    fill_rect(epd, x0 + 6, y0 + 6, 3, 3, true);
                }
            }

            // Selected source piece bold double border (in PickDest)
            if state.selected_sq == Some(sq) {
                draw_rect(epd, x0, y0, SQ, SQ, true);
                draw_rect(epd, x0 + 1, y0 + 1, SQ - 2, SQ - 2, true);
            }

            // Active bold cursor square highlight
            if state.cursor_sq() == Some(sq) {
                draw_rect(epd, x0, y0, SQ, SQ, true);
                draw_rect(epd, x0 + 1, y0 + 1, SQ - 2, SQ - 2, false);
                draw_rect(epd, x0 + 2, y0 + 2, SQ - 4, SQ - 4, true);
            }
        }
    }
}

fn draw_neighbor_strip(epd: &mut Epd, x: i32, y: i32, prev: Option<&str>, cur: &str, next: Option<&str>) {
    let mut cx = x;
    if let Some(p) = prev {
        let mut s = heapless::String::<8>::new();
        let _ = core::fmt::write(&mut s, format_args!("<{} ", p));
        draw_text(epd, cx, y + 1, &s, 1, true);
        cx += (s.len() as i32) * 6;
    }
    let cw = (cur.len() as i32) * 6 + 4;
    fill_rect(epd, cx, y, cw, 9, true);
    draw_text(epd, cx + 2, y + 1, cur, 1, false);
    cx += cw + 2;
    if let Some(n) = next {
        let mut s = heapless::String::<8>::new();
        let _ = core::fmt::write(&mut s, format_args!("{}>", n));
        if cx + (s.len() as i32) * 6 <= 250 {
            draw_text(epd, cx, y + 1, &s, 1, true);
        }
    }
}

fn render_panel(epd: &mut Epd, state: &GameState) {
    let x = 126;
    fill_rect(epd, 124, 0, 126, 13, true);
    let turn_s = if state.pos.side_to_move() == Color::White { "W" } else { "B" };
    let ctrl = state.current_control();
    let eng_tag = state.active_engine_for_turn().short_tag();

    let mut hdr = heapless::String::<24>::new();
    if state.is_both_full_ai() {
        let w_tag = state.white_engine.short_tag();
        let b_tag = state.black_engine.short_tag();
        let _ = core::fmt::write(&mut hdr, format_args!("{}v{} [{}]", w_tag, b_tag, turn_s));
    } else {
        match ctrl {
            SideControl::Player => {
                let _ = core::fmt::write(&mut hdr, format_args!("{}:PLYR  [{}]", turn_s, turn_s));
            }
            SideControl::PlayerAssist => {
                let _ = core::fmt::write(&mut hdr, format_args!("{}:P+{} [{}]", turn_s, eng_tag, turn_s));
            }
            SideControl::FullAi => {
                let _ = core::fmt::write(&mut hdr, format_args!("{}:{}   [{}]", turn_s, eng_tag, turn_s));
            }
        }
    }
    draw_text(epd, x + 1, 3, &hdr, 1, false);

    // Interactive Selection Zone (y = 15..53)
    if state.is_human_nav_active() {
        match state.stage {
            SelectionStage::PickKind => {
                // Horizontal piece-type pills: [P] N B R Q K
                for (i, &k) in state.available_kinds.iter().enumerate() {
                    let px = 126 + (i as i32) * 20;
                    let mut ch_s = heapless::String::<2>::new();
                    let _ = ch_s.push(kind_char(k));
                    if i == state.kind_cursor {
                        fill_rect(epd, px, 16, 18, 11, true);
                        draw_text(epd, px + 6, 18, &ch_s, 1, false);
                    } else {
                        draw_rect(epd, px, 16, 18, 11, true);
                        draw_text(epd, px + 6, 18, &ch_s, 1, true);
                    }
                }
                if let Some(k) = state.focused_kind() {
                    let name = kind_name(k);
                    draw_text(epd, x, 32, name, 2, true);
                    let count = state.filtered_pieces.len();
                    let mut cnt = heapless::String::<10>::new();
                    if count == 1 {
                        let sq_s = sq_name(state.filtered_pieces[0]);
                        let _ = core::fmt::write(&mut cnt, format_args!("({})", sq_s.as_str()));
                    } else {
                        let _ = core::fmt::write(&mut cnt, format_args!("({})", count));
                    }
                    let cx = x + (name.len() as i32) * 12 + 3;
                    if cx + (cnt.len() as i32) * 6 <= 250 {
                        draw_text(epd, cx, 36, &cnt, 1, true);
                    }
                }
            }
            SelectionStage::PickPiece => {
                let k_str = state.focused_kind().map(kind_name).unwrap_or("PIECE");
                let mut sub = heapless::String::<22>::new();
                let _ = core::fmt::write(
                    &mut sub,
                    format_args!("{} ({}/{})", k_str, state.piece_cursor + 1, state.filtered_pieces.len()),
                );
                draw_text(epd, x, 16, &sub, 1, true);
                if let Some(lbl) = state.focused_piece_label() {
                    draw_text(epd, x, 26, &lbl, 2, true);
                }
                let len = state.filtered_pieces.len();
                if len > 0 {
                    let cur_s = sq_name(state.filtered_pieces[state.piece_cursor]);
                    let prev_s = if len >= 2 {
                        Some(sq_name(state.filtered_pieces[(state.piece_cursor + len - 1) % len]))
                    } else { None };
                    let next_s = if len >= 3 {
                        Some(sq_name(state.filtered_pieces[(state.piece_cursor + 1) % len]))
                    } else { None };
                    draw_neighbor_strip(
                        epd,
                        x,
                        43,
                        prev_s.as_deref(),
                        cur_s.as_str(),
                        next_s.as_deref(),
                    );
                }
            }
            SelectionStage::PickDest => {
                let mut sub = heapless::String::<22>::new();
                let from_lbl = state.focused_piece_label();
                let _ = core::fmt::write(
                    &mut sub,
                    format_args!("MOVE {} ({}/{})", from_lbl.as_deref().unwrap_or("PC"), state.dest_cursor + 1, state.legal_dests.len().max(1)),
                );
                draw_text(epd, x, 16, &sub, 1, true);
                let big = if let Some(m) = state.focused_target_move() {
                    let san = to_san(&state.pos, m);
                    let mut b = heapless::String::<12>::new();
                    let _ = b.push_str(san.as_str());
                    b
                } else {
                    let mut b = heapless::String::<12>::new();
                    let _ = b.push_str("--");
                    b
                };
                draw_text(epd, x, 26, &big, 2, true);
                let len = state.legal_dests.len();
                if len > 0 {
                    let cur_s = sq_name(state.legal_dests[state.dest_cursor]);
                    let prev_s = if len >= 2 {
                        Some(sq_name(state.legal_dests[(state.dest_cursor + len - 1) % len]))
                    } else { None };
                    let next_s = if len >= 3 {
                        Some(sq_name(state.legal_dests[(state.dest_cursor + 1) % len]))
                    } else { None };
                    draw_neighbor_strip(
                        epd,
                        x,
                        43,
                        prev_s.as_deref(),
                        cur_s.as_str(),
                        next_s.as_deref(),
                    );
                }
            }
        }
    } else {
        // CPU turn or Game Over
        let mut sub = heapless::String::<20>::new();
        let _ = core::fmt::write(&mut sub, format_args!("{} BEST", eng_tag));
        draw_text(epd, x, 16, &sub, 1, true);
        let big = if let Some(m) = state.best_move {
            if m != Move::NULL && legal_moves(&state.pos).as_slice().contains(&m) {
                let san = to_san(&state.pos, m);
                let mut b = heapless::String::<12>::new();
                let _ = b.push_str(san.as_str());
                b
            } else {
                let mut b = heapless::String::<12>::new();
                let _ = b.push_str("...");
                b
            }
        } else {
            let mut b = heapless::String::<12>::new();
            let _ = b.push_str("...");
            b
        };
        draw_text(epd, x, 28, &big, 2, true);
    }

    draw_hline(epd, 124, 54, 126, true);

    // AI Assist Hint / Eval line (y = 57)
    let mut line1 = heapless::String::<24>::new();
    match ctrl {
        SideControl::PlayerAssist => {
            if let Some(m) = state.best_move {
                if m != Move::NULL && legal_moves(&state.pos).as_slice().contains(&m) {
                    let san = to_san(&state.pos, m);
                    if let Some(ev) = state.eval_display() {
                        let _ = core::fmt::write(&mut line1, format_args!("HINT:{} {}", san.as_str(), ev.as_str()));
                    } else {
                        let _ = core::fmt::write(&mut line1, format_args!("HINT:{}", san.as_str()));
                    }
                } else {
                    let _ = core::fmt::write(&mut line1, format_args!("HINT({}):...", eng_tag));
                }
            } else {
                let _ = core::fmt::write(&mut line1, format_args!("HINT({}):...", eng_tag));
            }
        }
        SideControl::Player => { let _ = line1.push_str("NO AI (LOCAL)"); }
        SideControl::FullAi => {
            match state.eval_display() {
                Some(ev) => {
                    if state.search_depth > 0 {
                        let _ = core::fmt::write(&mut line1, format_args!("EV:{} d{}", ev.as_str(), state.search_depth));
                    } else {
                        let _ = core::fmt::write(&mut line1, format_args!("EV:{}", ev.as_str()));
                    }
                }
                None => { let _ = line1.push_str("EV: --"); }
            }
        }
    }
    draw_text(epd, x, 57, &line1, 1, true);

    // Last move or setup tag (y = 68)
    let mut info_s = heapless::String::<22>::new();
    if let Some(lm) = state.last_move {
        let move_num = (state.moves.len() + 1) / 2;
        let _ = core::fmt::write(&mut info_s, format_args!("#{} LAST:{}", move_num, lm.uci().as_str()));
    } else if state.custom_start_fen.is_some() {
        let _ = info_s.push_str("CUSTOM PRACTICE");
    } else {
        let _ = info_s.push_str("#1 STARTPOS");
    }
    draw_text(epd, x, 68, &info_s, 1, true);

    // Status line (y = 79)
    let st_lbl = state.status_label();
    if state.pos.in_check() || state.is_game_over() {
        fill_rect(epd, 124, 78, 126, 10, true);
        draw_text(epd, x + 2, 79, st_lbl, 1, false);
    } else {
        draw_text(epd, x, 79, st_lbl, 1, true);
    }
    draw_hline(epd, 124, 91, 126, true);

    // Contextual 2-line button legend (y = 95 & 108)
    let (hint1, hint2) = if state.is_game_over() {
        ("BK:Undo  M:Menu", "New Game in Menu")
    } else if state.is_both_full_ai() {
        if state.duel_paused {
            ("OK:Play  BK:Undo", "M:Menu / Config")
        } else {
            ("OK:Pause M:Menu", "Watch AI Duel!")
        }
    } else if state.is_cpu_turn() {
        ("HLD OK:Force", "M:Menu / Config")
    } else {
        match state.stage {
            SelectionStage::PickKind => {
                if ctrl == SideControl::PlayerAssist {
                    ("OK:Choose HLD:Hint", "DN/UP:Type M:Menu")
                } else {
                    ("OK:Choose BK:Undo", "DN/UP:Type M:Menu")
                }
            }
            SelectionStage::PickPiece => ("OK:Pick  BK:Types", "UP:L DN:R M:Menu"),
            SelectionStage::PickDest => ("OK:Move  BK:Back", "DN/UP:Sq  M:Menu"),
        }
    };
    draw_text(epd, x, 95, hint1, 1, true);
    draw_text(epd, x, 108, hint2, 1, true);
}

// ==================== BOARD SETUP / PRACTICE UI ====================

fn render_setup_board(epd: &mut Epd, state: &GameState) {
    const SQ: i32 = 15;
    draw_rect(epd, 0, 0, 122, 122, true);
    let cur_sq = state.setup_cursor_sq();

    for row in 0..8 {
        for col in 0..8 {
            let rank = if state.flipped { row } else { 7 - row };
            let file = if state.flipped { 7 - col } else { col };
            let sq = Square::from_coords(file as u8, rank as u8);
            let x0 = 1 + col * SQ;
            let y0 = 1 + row * SQ;
            if (file + rank) % 2 == 0 {
                draw_dither_sq(epd, x0, y0, SQ);
            }
            if let Some(p) = state.setup_piece_at(sq) {
                draw_piece(epd, x0, y0, p.kind(), p.color());
            }
            if sq == cur_sq {
                draw_rect(epd, x0, y0, SQ, SQ, true);
                draw_rect(epd, x0 + 1, y0 + 1, SQ - 2, SQ - 2, false);
                draw_rect(epd, x0 + 2, y0 + 2, SQ - 4, SQ - 4, true);
            }
        }
    }
}

fn render_setup_panel(epd: &mut Epd, state: &GameState) {
    let x = 126;
    fill_rect(epd, 124, 0, 126, 13, true);
    draw_text(epd, x + 1, 3, "BOARD SETUP", 1, false);

    let cur_sq = state.setup_cursor_sq();
    let sq_s = sq_name(cur_sq);
    let mut hdr_sq = heapless::String::<12>::new();
    let _ = core::fmt::write(&mut hdr_sq, format_args!("SQ: {}", sq_s.as_str()));
    draw_text(epd, x, 18, &hdr_sq, 2, true);

    let mut pc_s = heapless::String::<20>::new();
    if let Some(p) = state.setup_piece_at(cur_sq) {
        let c = if p.color() == Color::White { "W" } else { "B" };
        let _ = core::fmt::write(&mut pc_s, format_args!("PIECE: {} {}", c, kind_name(p.kind())));
    } else {
        let _ = pc_s.push_str("PIECE: EMPTY");
    }
    draw_text(epd, x, 38, &pc_s, 1, true);

    let (wk, bk) = state.setup_king_counts();
    let mut k_s = heapless::String::<20>::new();
    let _ = core::fmt::write(&mut k_s, format_args!("KINGS: W:{} B:{}", wk, bk));
    if wk != 1 || bk != 1 {
        fill_rect(epd, 124, 50, 126, 11, true);
        draw_text(epd, x + 2, 52, &k_s, 1, false);
    } else {
        draw_text(epd, x, 52, &k_s, 1, true);
    }

    if let Some(err) = state.setup_err {
        fill_rect(epd, 124, 66, 126, 11, true);
        draw_text(epd, x + 2, 68, err, 1, false);
    } else if let Some(msg) = state.status_msg {
        draw_text(epd, x, 68, msg, 1, true);
    } else {
        draw_text(epd, x, 68, "M:Play or Preset", 1, true);
    }

    draw_hline(epd, 124, 88, 126, true);
    draw_text(epd, x, 93, "OK:Piece HLD:Clr", 1, true);
    draw_text(epd, x, 106, "DN/UP:Sq M:Actions", 1, true);
}

fn render_setup_menu(epd: &mut Epd, state: &GameState) {
    let total = SetupMenuChoice::ALL.len();
    fill_rect(epd, 0, 0, 250, 14, true);
    let mut hdr = heapless::String::<32>::new();
    let _ = core::fmt::write(&mut hdr, format_args!("SETUP / PRACTICE     {}/{}", state.setup_menu_idx + 1, total));
    draw_text(epd, 6, 3, &hdr, 1, false);

    const VISIBLE: usize = 7;
    let start = if state.setup_menu_idx >= VISIBLE { state.setup_menu_idx - VISIBLE + 1 } else { 0 };

    for row in 0..VISIBLE {
        let idx = start + row;
        if idx >= total { break; }
        let item = SetupMenuChoice::ALL[idx];
        let y = 17 + (row as i32) * 12;
        let label = match item {
            SetupMenuChoice::PlayWhite => "Play: White to Move",
            SetupMenuChoice::PlayBlack => "Play: Black to Move",
            SetupMenuChoice::PresetKqMate => "Preset: K+Q vs K Mate",
            SetupMenuChoice::PresetKrMate => "Preset: K+R vs K Mate",
            SetupMenuChoice::PresetPawnEndgame => "Preset: Pawn Endgame",
            SetupMenuChoice::PresetItalian => "Preset: Italian Midgame",
            SetupMenuChoice::PresetBackRank => "Preset: Back-Rank Tactic",
            SetupMenuChoice::ClearKingsOnly => "Clear Board (K+K only)",
            SetupMenuChoice::ResetStandard => "Reset to Standard Start",
            SetupMenuChoice::Cancel => "Cancel Setup",
        };
        if idx == state.setup_menu_idx {
            fill_rect(epd, 2, y - 1, 238, 11, true);
            draw_text(epd, 6, y + 1, ">", 1, false);
            draw_text(epd, 14, y + 1, label, 1, false);
        } else {
            draw_text(epd, 14, y + 1, label, 1, true);
        }
    }

    draw_rect(epd, 243, 17, 5, 84, true);
    let thumb_h = (82 * VISIBLE / total).max(10) as i32;
    let thumb_y = 18 + ((82 - thumb_h as usize) * state.setup_menu_idx / (total - 1)) as i32;
    fill_rect(epd, 244, thumb_y, 3, thumb_h, true);

    draw_hline(epd, 0, 105, 250, true);
    draw_text(epd, 6, 110, "UP/DN:Scroll  OK:Select  BK:Edit", 1, true);
}

fn render_promote_overlay(epd: &mut Epd, sel_idx: usize) {
    fill_rect(epd, 20, 34, 210, 54, false);
    draw_rect(epd, 20, 34, 210, 54, true);
    draw_rect(epd, 22, 36, 206, 50, true);
    draw_text(epd, 64, 42, "PROMOTE PAWN", 1, true);
    let labels = ["Q", "R", "B", "N"];
    for (i, &lbl) in labels.iter().enumerate() {
        let bx = 38 + (i as i32) * 44;
        let by = 56;
        if i == sel_idx {
            fill_rect(epd, bx, by, 34, 22, true);
            draw_text(epd, bx + 11, by + 4, lbl, 2, false);
        } else {
            draw_rect(epd, bx, by, 34, 22, true);
            draw_text(epd, bx + 11, by + 4, lbl, 2, true);
        }
    }
}

fn render_menu(epd: &mut Epd, state: &GameState) {
    let total = MenuChoice::ALL.len();
    fill_rect(epd, 0, 0, 250, 14, true);
    let mut hdr = heapless::String::<32>::new();
    let _ = core::fmt::write(&mut hdr, format_args!("POCKETCHESS MENU      {}/{}", state.menu_idx + 1, total));
    draw_text(epd, 6, 3, &hdr, 1, false);

    const VISIBLE: usize = 7;
    let start = if state.menu_idx >= VISIBLE {
        state.menu_idx - VISIBLE + 1
    } else {
        0
    };

    for row in 0..VISIBLE {
        let idx = start + row;
        if idx >= total { break; }
        let item = MenuChoice::ALL[idx];
        let y = 17 + (row as i32) * 12;
        let label = menu_label(state, item);
        if idx == state.menu_idx {
            fill_rect(epd, 2, y - 1, 238, 11, true);
            draw_text(epd, 6, y + 1, ">", 1, false);
            draw_text(epd, 14, y + 1, &label, 1, false);
        } else {
            draw_text(epd, 14, y + 1, &label, 1, true);
        }
    }

    draw_rect(epd, 243, 17, 5, 84, true);
    let thumb_h = (82 * VISIBLE / total).max(10) as i32;
    let thumb_y = 18 + ((82 - thumb_h as usize) * state.menu_idx / (total - 1)) as i32;
    fill_rect(epd, 244, thumb_y, 3, thumb_h, true);

    draw_hline(epd, 0, 105, 250, true);
    draw_text(epd, 6, 110, "UP/DN:Scroll  OK:Change  BK:Back", 1, true);
}

fn ctrl_label(c: SideControl) -> &'static str {
    match c {
        SideControl::Player => "Player (No AI)",
        SideControl::PlayerAssist => "Player + AI Assist",
        SideControl::FullAi => "Full AI",
    }
}

fn eng_label(e: EngineKind) -> &'static str {
    match e {
        EngineKind::Rust => "AI 1 (Rust NNUE)",
        EngineKind::TinyPawn => "AI 2 (TinyPawn)",
        EngineKind::Hybrid => "Hybrid (AI 1+2)",
    }
}

fn menu_label(state: &GameState, item: MenuChoice) -> heapless::String<38> {
    let mut s = heapless::String::new();
    match item {
        MenuChoice::WhiteControl => {
            let _ = core::fmt::write(&mut s, format_args!("White: {}", ctrl_label(state.white_control)));
        }
        MenuChoice::BlackControl => {
            let _ = core::fmt::write(&mut s, format_args!("Black: {}", ctrl_label(state.black_control)));
        }
        MenuChoice::WhiteEngine => {
            let _ = core::fmt::write(&mut s, format_args!("W AI: {}", eng_label(state.white_engine)));
        }
        MenuChoice::BlackEngine => {
            let _ = core::fmt::write(&mut s, format_args!("B AI: {}", eng_label(state.black_engine)));
        }
        MenuChoice::PlayAs => {
            let v = if state.play_as_black { "Black (Bottom)" } else { "White (Bottom)" };
            let _ = core::fmt::write(&mut s, format_args!("Play As: {}", v));
        }
        MenuChoice::PlayHint => {
            if let Some(m) = state.best_move {
                if m != Move::NULL && legal_moves(&state.pos).as_slice().contains(&m) {
                    let san = to_san(&state.pos, m);
                    let _ = core::fmt::write(&mut s, format_args!("Play Hint ({})", san.as_str()));
                    return s;
                }
            }
            let _ = s.push_str("Play Hint Move");
        }
        MenuChoice::NewGame => { let _ = s.push_str("New Game (Fresh Board)"); }
        MenuChoice::SetupBoard => { let _ = s.push_str("Setup Board / Practice"); }
        MenuChoice::Undo => { let _ = s.push_str("Undo Last Move"); }
        MenuChoice::ThinkTime => {
            let v = match state.time_preset {
                TimePreset::Instant => "Instant",
                TimePreset::Sec1 => "1s",
                TimePreset::Sec3 => "3s",
                TimePreset::Sec5 => "5s",
                TimePreset::Sec10 => "10s",
                TimePreset::Sec30 => "30s",
                TimePreset::Unlimited => "Unlimited",
            };
            let _ = core::fmt::write(&mut s, format_args!("Think Time: {}", v));
        }
        MenuChoice::Difficulty => {
            let _ = core::fmt::write(&mut s, format_args!("Difficulty: {}/8", state.difficulty));
        }
        MenuChoice::FlipBoard => {
            let v = if state.flipped { "Black Bottom" } else { "White Bottom" };
            let _ = core::fmt::write(&mut s, format_args!("Flip Board ({})", v));
        }
        MenuChoice::SaveGame => { let _ = s.push_str("Save Game to Flash"); }
        MenuChoice::Sleep => { let _ = s.push_str("Sleep (Save & Power Off)"); }
    }
    s
}
