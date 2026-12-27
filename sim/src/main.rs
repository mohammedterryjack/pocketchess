use chess_core::{Color, Move, Piece, PieceKind, Position, Square, legal_moves};

pub mod storage {
    pub const MAX_SAVED_MOVES: usize = 256;
    pub const MAX_FEN_BYTES: usize = 96;
    #[derive(Clone, Copy, Debug)]
    pub struct SavedState {
        pub white_control: u8,
        pub black_control: u8,
        pub white_engine: u8,
        pub black_engine: u8,
        pub play_as_black: u8,
        pub time_preset: u8,
        pub difficulty: u8,
        pub flipped: u8,
        pub start_fen_len: u8,
        pub start_fen: [u8; MAX_FEN_BYTES],
        pub move_count: u16,
        pub moves_raw: [u16; MAX_SAVED_MOVES],
    }
}

pub mod epd {
    pub const WIDTH: usize = 250;
    pub const HEIGHT: usize = 122;
    pub struct Epd { pub fb: [[bool; WIDTH]; HEIGHT] }
    impl Epd {
        pub fn new() -> Self { Self { fb: [[false; WIDTH]; HEIGHT] } }
        pub fn clear_fb(&mut self) { self.fb = [[false; WIDTH]; HEIGHT]; }
        pub fn set_pixel(&mut self, x: i32, y: i32, black: bool) {
            if x >= 0 && x < WIDTH as i32 && y >= 0 && y < HEIGHT as i32 {
                self.fb[y as usize][x as usize] = black;
            }
        }
        pub fn save_ppm(&self, path: &str, scale: usize) {
            let w = WIDTH * scale;
            let h = HEIGHT * scale;
            let mut out = format!("P6\n{} {}\n255\n", w, h).into_bytes();
            for y in 0..HEIGHT {
                for _ in 0..scale {
                    for x in 0..WIDTH {
                        let px = if self.fb[y][x] { [20u8, 22, 24] } else { [244u8, 243, 236] };
                        for _ in 0..scale { out.extend_from_slice(&px); }
                    }
                }
            }
            std::fs::write(path, out).expect("write ppm");
        }
    }
}

#[path = "../../firmware/src/game.rs"]
pub mod game;
#[path = "../../firmware/src/gfx.rs"]
pub mod gfx;

use epd::Epd;
use game::{FEN_ITALIAN, FEN_KR_MATE, GameState, SelectionStage, SideControl, UiScreen};

fn find_move(pos: &Position, uci: &str) -> Move {
    legal_moves(pos).as_slice().iter().copied().find(|m| m.uci().as_str() == uci).expect(uci)
}

fn main() {
    let out_dir = "../ux-review";
    std::fs::create_dir_all(out_dir).unwrap();
    let mut epd = Epd::new();

    // ===== TEST 1: 1. e2-e4 via Piece-Type Quick-Jump (OK -> OK -> OK = 3 taps, 0 rolls!) =====
    let mut s1 = GameState::new();
    assert_eq!(s1.stage, SelectionStage::PickKind);
    assert_eq!(s1.focused_kind(), Some(PieceKind::Pawn));
    s1.best_move = Some(find_move(&s1.pos, "e2e4"));
    s1.eval_cp = Some(37);
    gfx::render_ui(&mut epd, &s1);
    epd.save_ppm(&format!("{}/v3_pick_kind.ppm", out_dir), 3);
    s1.on_press(); // PickKind(P) -> PickPiece(e2 default)
    assert_eq!(s1.stage, SelectionStage::PickPiece);
    assert_eq!(s1.focused_piece_sq(), Some(Square::from_coords(4, 1)));
    gfx::render_ui(&mut epd, &s1);
    epd.save_ppm(&format!("{}/v3_pick_piece.ppm", out_dir), 3);
    s1.on_press(); // PickPiece(e2) -> PickDest(e4 default)
    assert_eq!(s1.stage, SelectionStage::PickDest);
    assert_eq!(s1.focused_target_move().unwrap().uci().as_str(), "e2e4");
    s1.on_press(); // Plays e2e4!
    assert_eq!(s1.last_move.unwrap().uci().as_str(), "e2e4");
    println!("[PASS 1/8] 1. e2-e4: OK -> OK -> OK (3 taps, 0 dial rolls!)");

    // ===== TEST 2: 1. Nf3 via Piece-Type Quick-Jump (DOWN -> OK -> OK -> OK = 4 clicks!) =====
    let mut s2 = GameState::new();
    s2.on_down(); // P -> N
    assert_eq!(s2.focused_kind(), Some(PieceKind::Knight));
    s2.on_press(); // PickPiece (g1 default)
    assert_eq!(s2.stage, SelectionStage::PickPiece);
    assert_eq!(s2.focused_piece_sq(), Some(Square::from_coords(6, 0)));
    s2.on_press(); // PickDest (g1f3 default)
    assert_eq!(s2.stage, SelectionStage::PickDest);
    assert_eq!(s2.focused_target_move().unwrap().uci().as_str(), "g1f3");
    s2.on_press(); // Plays Nf3!
    assert_eq!(s2.last_move.unwrap().uci().as_str(), "g1f3");
    println!("[PASS 2/8] 1. Nf3: DOWN -> OK -> OK -> OK (4 clicks, skips all 8 pawns!)");

    // ===== TEST 3: Lone Piece Auto-Skip (Italian Midgame: Bc4 Bxf7+ -> PickKind -> straight to PickDest!) =====
    let mut s3 = GameState::new();
    assert!(s3.start_from_fen(FEN_ITALIAN));
    // Select Bishop (2 bishops can move, let's test Queen which is a LONE piece -> auto-skips PickPiece!)
    while s3.focused_kind() != Some(PieceKind::Queen) { s3.on_down(); }
    assert_eq!(s3.filtered_pieces.len(), 1);
    s3.on_press(); // Auto-skips PickPiece straight to PickDest!
    assert_eq!(s3.stage, SelectionStage::PickDest);
    s3.on_back(); // Back from lone-piece PickDest returns straight to PickKind!
    assert_eq!(s3.stage, SelectionStage::PickKind);
    // Also render v3_pick_dest.png on Bxf7+ tactical capture!
    while s3.focused_kind() != Some(PieceKind::Bishop) { s3.on_down(); }
    s3.best_move = Some(find_move(&s3.pos, "c4f7"));
    s3.eval_cp = Some(145);
    s3.on_press(); // PickPiece (c4/c1)
    while s3.focused_piece_sq() != Some(Square::from_coords(2, 3)) { s3.on_down(); }
    s3.on_press(); // PickDest (Bxf7+ is sorted first!)
    assert_eq!(s3.focused_target_move().unwrap().uci().as_str(), "c4f7");
    gfx::render_ui(&mut epd, &s3);
    epd.save_ppm(&format!("{}/v3_pick_dest.ppm", out_dir), 3);
    println!("[PASS 3/8] Lone-Piece Auto-Skip (Queen -> PickDest -> Back -> PickKind) + Bxf7+ PickDest");

    // ===== TEST 4: Full BACK Cascade (PickDest -> PickPiece -> PickKind -> Quick Undo) =====
    let mut s4 = GameState::new();
    s4.black_control = SideControl::Player;
    s4.apply_move(find_move(&s4.pos, "e2e4"));
    s4.on_press(); // PickKind(P) -> PickPiece
    assert_eq!(s4.stage, SelectionStage::PickPiece);
    s4.on_press(); // PickPiece -> PickDest
    assert_eq!(s4.stage, SelectionStage::PickDest);
    s4.on_back(); // PickDest -> PickPiece
    assert_eq!(s4.stage, SelectionStage::PickPiece);
    s4.on_back(); // PickPiece -> PickKind
    assert_eq!(s4.stage, SelectionStage::PickKind);
    s4.on_back(); // PickKind -> Quick Undo!
    assert!(s4.moves.is_empty());
    println!("[PASS 4/8] Full BACK Cascade (PickDest -> PickPiece -> PickKind -> Quick Undo)");

    // ===== TEST 5: AI Assist Ignore vs Accept + No-AI + 2-Player + Full AI Duel + Play As Black =====
    let mut s5 = GameState::new();
    s5.best_move = Some(find_move(&s5.pos, "e2e4"));
    assert!(s5.play_suggested_move()); // Accept hint
    assert_eq!(s5.last_move.unwrap().uci().as_str(), "e2e4");
    let mut s5b = GameState::new();
    s5b.white_control = SideControl::Player;
    assert!(!s5b.needs_ai_assist() && !s5b.is_cpu_turn());
    let mut s5c = GameState::new();
    s5c.white_control = SideControl::FullAi;
    s5c.black_control = SideControl::FullAi;
    assert!(s5c.is_both_full_ai() && s5c.is_cpu_turn());
    s5c.on_press(); assert!(s5c.duel_paused && !s5c.is_cpu_turn());
    s5c.on_press(); assert!(!s5c.duel_paused && s5c.is_cpu_turn());
    let mut s5d = GameState::new();
    s5d.toggle_play_as();
    assert!(s5d.play_as_black && s5d.flipped && s5d.is_cpu_turn());
    println!("[PASS 5/8] All Per-Side Combinations (Assist, No AI, Duel Pause/Resume, Play As Black)");

    // ===== TEST 6: Setup Board Preset (K+R vs K Mate) + Edit Square + Start White/Black =====
    let mut s6 = GameState::new();
    s6.enter_setup();
    assert_eq!(s6.screen, UiScreen::Setup);
    s6.load_setup_from_fen(FEN_KR_MATE);
    // Move cursor to e4 (vis_row=4, vis_col=4 -> idx 36) and cycle to place White Pawn
    s6.setup_cursor = 36;
    assert_eq!(s6.setup_cursor_sq(), Square::from_coords(4, 3));
    s6.on_press(); // Empty -> White Pawn
    assert_eq!(s6.setup_piece_at(Square::from_coords(4, 3)), Some(Piece::new(Color::White, PieceKind::Pawn)));
    gfx::render_ui(&mut epd, &s6);
    epd.save_ppm(&format!("{}/v3_setup_board.ppm", out_dir), 3);
    // Clear square via Long-OK
    s6.setup_clear_square();
    assert_eq!(s6.setup_piece_at(Square::from_coords(4, 3)), None);
    // Start with White to move
    assert!(s6.try_start_from_setup(Color::White));
    assert_eq!(s6.screen, UiScreen::Game);
    assert_eq!(s6.pos.side_to_move(), Color::White);
    println!("[PASS 6/8] Setup Board Preset (K+R Mate), Edit/Clear Square, Validation & Start");

    // ===== TEST 7: Play Move & Undo Back to Custom Setup Position =====
    s6.black_control = SideControl::Player;
    let custom_hash = s6.pos.hash();
    s6.apply_move(find_move(&s6.pos, "d2a2"));
    assert_ne!(s6.pos.hash(), custom_hash);
    s6.undo_move();
    assert_eq!(s6.pos.hash(), custom_hash);
    assert!(s6.moves.is_empty());
    println!("[PASS 7/8] Undo Returns Cleanly to Custom Setup Position");

    // ===== TEST 8: PCH3 Save & Restore Roundtrip with Custom Setup FEN =====
    s6.apply_move(find_move(&s6.pos, "d2a2"));
    let saved = s6.to_saved();
    assert!(saved.start_fen_len > 0);
    let mut s8 = GameState::new();
    s8.restore(&saved);
    assert_eq!(s8.pos.hash(), s6.pos.hash());
    assert_eq!(s8.moves.len(), 1);
    s8.undo_move();
    assert_eq!(s8.pos.hash(), custom_hash);
    println!("[PASS 8/8] PCH3 Save/Restore Roundtrip with Custom Setup FEN + Undo");
    println!("ALL 8/8 PHASE 6 SIMULATOR TESTS PASSED!");
}
