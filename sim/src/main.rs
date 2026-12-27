use chess_core::{Color, Move, Piece, PieceKind, Position, Square, legal_moves};

pub mod epd;
pub mod storage;

#[path = "../../firmware/src/game.rs"]
pub mod game;
#[path = "../../firmware/src/gfx.rs"]
pub mod gfx;

use epd::Epd;
use game::{SideControl, FEN_ITALIAN, FEN_KR_MATE, GameState, SelectionStage, UiScreen};

fn find_move(pos: &Position, uci: &str) -> Move {
    legal_moves(pos)
        .as_slice()
        .iter()
        .copied()
        .find(|m| m.uci().as_str() == uci)
        .unwrap_or_else(|| panic!("move not legal: {}", uci))
}

fn main() {
    let out_dir = "../ux-review";
    std::fs::create_dir_all(out_dir).expect("create ux-review dir");
    let mut epd = Epd::new();

    // Quick visual render sanity check
    let mut s1 = GameState::new();
    s1.best_move = Some(find_move(&s1.pos, "e2e4"));
    s1.eval_cp = Some(37);
    gfx::render_ui(&mut epd, &s1);
    epd.save_ppm(&format!("{}/v3_pick_kind.ppm", out_dir), 3);
    s1.on_press();
    gfx::render_ui(&mut epd, &s1);
    epd.save_ppm(&format!("{}/v3_pick_piece.ppm", out_dir), 3);

    let mut s3 = GameState::new();
    assert!(s3.start_from_fen(FEN_ITALIAN));
    while s3.focused_kind() != Some(PieceKind::Bishop) { s3.on_down(); }
    s3.best_move = Some(find_move(&s3.pos, "c4f7"));
    s3.eval_cp = Some(145);
    s3.on_press();
    while s3.focused_piece_sq() != Some(Square::from_coords(2, 3)) { s3.on_down(); }
    s3.on_press();
    gfx::render_ui(&mut epd, &s3);
    epd.save_ppm(&format!("{}/v3_pick_dest.ppm", out_dir), 3);

    let mut s6 = GameState::new();
    s6.enter_setup();
    s6.load_setup_from_fen(FEN_KR_MATE);
    s6.setup_cursor = 36;
    s6.on_press();
    gfx::render_ui(&mut epd, &s6);
    epd.save_ppm(&format!("{}/v3_setup_board.ppm", out_dir), 3);

    assert_eq!(s1.stage, SelectionStage::PickPiece);
    assert_eq!(s6.screen, UiScreen::Setup);
    assert_eq!(s6.setup_piece_at(Square::from_coords(4, 3)), Some(Piece::new(Color::White, PieceKind::Pawn)));
    println!("PocketChess simulator render pass OK (run 'cargo test' for full adversarial suite).");
}

#[cfg(test)]
mod tests {
    use super::*;
    use chess_core::GameStatus;
    use game::{SideControl, 
        EngineKind, FEN_BACK_RANK, FEN_KINGS_ONLY, FEN_KQ_MATE, FEN_PAWN_ENDGAME, MenuChoice,
        SetupMenuChoice,
    };
    use storage::{MAX_FEN_BYTES, MAX_SAVED_MOVES, RECORD_BYTES, decode_saved, encode_saved};

    // ==================== 1. CHESS RULES & EDGE CASES ====================

    #[test]
    fn test_promotion_all_four_types_capture_checkmate_and_undo() {
        // White pawn on e7 can promote to Q/R/B/N via UI overlay, plus capture-promote on d8 delivering checkmate
        for (promo_idx, expected_kind) in [
            (0usize, PieceKind::Queen),
            (1, PieceKind::Rook),
            (2, PieceKind::Bishop),
            (3, PieceKind::Knight),
        ] {
            let mut g = GameState::new();
            g.white_control = SideControl::Player;
            g.black_control = SideControl::Player;
            assert!(g.start_from_fen("3n4/4P3/8/8/8/8/k7/4K3 w - - 0 1"));
            // Pick Pawn -> lone pawn auto-skips to PickDest
            while g.focused_kind() != Some(PieceKind::Pawn) { g.on_down(); }
            g.on_press();
            assert_eq!(g.stage, SelectionStage::PickDest);
            // Pick d8 (capture-promotion!)
            while g.legal_dests[g.dest_cursor] != Square::from_coords(3, 7) { g.on_down(); }
            g.on_press();
            assert_eq!(g.screen, UiScreen::Promote(0));
            for _ in 0..promo_idx { g.on_down(); }
            assert_eq!(g.screen, UiScreen::Promote(promo_idx));
            let mut epd = Epd::new();
            gfx::render_ui(&mut epd, &g);
            assert!(epd.black_pixel_count() > 200);
            g.on_press(); // confirms promotion!
            assert_eq!(g.screen, UiScreen::Game);
            assert_eq!(g.pos.piece_at(Square::from_coords(3, 7)), Some(Piece::new(Color::White, expected_kind)));
            // Undo restores pawn on e7 & black knight on d8
            g.undo_move();
            assert_eq!(g.pos.piece_at(Square::from_coords(4, 6)), Some(Piece::new(Color::White, PieceKind::Pawn)));
            assert_eq!(g.pos.piece_at(Square::from_coords(3, 7)), Some(Piece::new(Color::Black, PieceKind::Knight)));
        }

        // Promotion delivering checkmate (White e7-e8=Q# vs Black King on h8 boxed by pawns)
        let mut gm = GameState::new();
        gm.white_control = SideControl::Player;
        gm.black_control = SideControl::Player;
        assert!(gm.start_from_fen("7k/4P1pp/8/8/8/8/8/4K3 w - - 0 1"));
        gm.apply_move(find_move(&gm.pos, "e7e8q"));
        assert_eq!(gm.game_status_now(), GameStatus::Checkmate { winner: Color::White });
        assert!(gm.is_game_over());
    }

    #[test]
    fn test_castling_all_sides_blocked_through_check_and_setup_inference() {
        // White & Black both sides legal
        let mut g = GameState::new();
        g.white_control = SideControl::Player;
        g.black_control = SideControl::Player;
        assert!(g.start_from_fen("r3k2r/pppppppp/8/8/8/8/PPPPPPPP/R3K2R w KQkq - 0 1"));
        assert!(legal_moves(&g.pos).as_slice().iter().any(|m| m.uci().as_str() == "e1g1"));
        assert!(legal_moves(&g.pos).as_slice().iter().any(|m| m.uci().as_str() == "e1c1"));
        g.apply_move(find_move(&g.pos, "e1g1"));
        assert_eq!(g.pos.piece_at(Square::from_coords(6, 0)), Some(Piece::new(Color::White, PieceKind::King)));
        assert_eq!(g.pos.piece_at(Square::from_coords(5, 0)), Some(Piece::new(Color::White, PieceKind::Rook)));
        // Black queenside
        g.apply_move(find_move(&g.pos, "e8c8"));
        assert_eq!(g.pos.piece_at(Square::from_coords(2, 7)), Some(Piece::new(Color::Black, PieceKind::King)));
        assert_eq!(g.pos.piece_at(Square::from_coords(3, 7)), Some(Piece::new(Color::Black, PieceKind::Rook)));

        // Through check blocked (Black rook on f8 attacks f1)
        let mut gc = GameState::new();
        assert!(gc.start_from_fen("1k3r2/8/8/8/8/8/8/R3K2R w KQ - 0 1"), "err={:?}", Position::from_fen("1k3r2/8/8/8/8/8/8/R3K2R w KQ - 0 1").err());
        assert!(!legal_moves(&gc.pos).as_slice().iter().any(|m| m.uci().as_str() == "e1g1"));
        assert!(legal_moves(&gc.pos).as_slice().iter().any(|m| m.uci().as_str() == "e1c1"));

        // Setup Board infers KQkq when Kings & Rooks are on home squares!
        let mut gs = GameState::new();
        gs.enter_setup();
        gs.load_setup_from_fen("r3k2r/8/8/8/8/8/8/R3K2R w - - 0 1");
        assert!(gs.try_start_from_setup(Color::White));
        assert!(legal_moves(&gs.pos).as_slice().iter().any(|m| m.uci().as_str() == "e1g1"));
        assert!(legal_moves(&gs.pos).as_slice().iter().any(|m| m.uci().as_str() == "e1c1"));
    }

    #[test]
    fn test_en_passant_normal_pinned_and_undo() {
        let mut g = GameState::new();
        g.white_control = SideControl::Player;
        g.black_control = SideControl::Player;
        assert!(g.start_from_fen("rnbqkbnr/ppp1pppp/8/3pP3/8/8/PPPP1PPP/RNBQKBNR w KQkq d6 0 3"));
        let ep = find_move(&g.pos, "e5d6");
        g.apply_move(ep);
        assert_eq!(g.pos.piece_at(Square::from_coords(3, 4)), None); // d5 pawn captured!
        assert_eq!(g.pos.piece_at(Square::from_coords(3, 5)), Some(Piece::new(Color::White, PieceKind::Pawn)));
        g.undo_move();
        assert_eq!(g.pos.piece_at(Square::from_coords(3, 4)), Some(Piece::new(Color::Black, PieceKind::Pawn)));

        // Horizontal-pin en passant MUST be illegal (White King a5, Black Rook h5, pawns d5/e5)
        let mut gp = GameState::new();
        assert!(gp.start_from_fen("4k3/8/8/K2pP2r/8/8/8/8 w - d6 0 1"));
        assert!(!legal_moves(&gp.pos).as_slice().iter().any(|m| m.uci().as_str() == "e5d6"));
    }

    #[test]
    fn test_terminal_states_and_post_game_recovery() {
        // Stalemate
        let mut gs = GameState::new();
        assert!(gs.start_from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1"));
        assert_eq!(gs.game_status_now(), GameStatus::Stalemate);
        assert!(gs.is_game_over());
        assert_eq!(gs.status_label(), "STALEMATE");
        // Buttons in stalemate don't panic
        gs.on_up(); gs.on_down(); gs.on_press(); gs.on_back();
        let mut epd = Epd::new();
        gfx::render_ui(&mut epd, &gs);

        // Insufficient material (K vs K)
        let mut gi = GameState::new();
        assert!(gi.start_from_fen(FEN_KINGS_ONLY));
        assert_eq!(gi.game_status_now(), GameStatus::InsufficientMaterial);

        // Threefold repetition + recovery via Quick Undo & New Game
        let mut gr = GameState::new();
        gr.white_control = SideControl::Player;
        gr.black_control = SideControl::Player;
        for uci in ["g1f3", "g8f6", "f3g1", "f6g8", "g1f3", "g8f6", "f3g1", "f6g8"] {
            let m = find_move(&gr.pos, uci);
            gr.apply_move(m);
        }
        assert_eq!(gr.game_status_now(), GameStatus::Repetition);
        assert!(gr.is_game_over());
        gr.on_back(); // Quick Undo recovers out of draw!
        assert!(!gr.is_game_over());
        gr.reset_game();
        assert!(gr.moves.is_empty());

        // 50-move draw
        let mut g50 = GameState::new();
        assert!(g50.start_from_fen("4k3/8/8/8/8/8/3R4/4K3 w - - 100 60"));
        assert_eq!(g50.game_status_now(), GameStatus::FiftyMoves);
    }

    // ==================== 2. UI & NAVIGATION STRESS TESTS ====================

    #[test]
    fn test_quick_jump_flipped_visual_left_right_ordering() {
        // White bottom: pawns a2..h2 should be ordered a2 -> h2
        let mut gw = GameState::new();
        gw.on_press(); // PickPiece(Pawn)
        assert_eq!(gw.stage, SelectionStage::PickPiece);
        let files_w: Vec<u8> = gw.filtered_pieces.iter().map(|s| s.file()).collect();
        assert_eq!(files_w, vec![0, 1, 2, 3, 4, 5, 6, 7]);

        // Play As Black (flipped = true): Black pawns on screen left-to-right are h7..a7 (files 7..0)!
        let mut gb = GameState::new();
        gb.toggle_play_as();
        assert!(gb.flipped && gb.play_as_black);
        gb.apply_move(find_move(&gb.pos, "e2e4"));
        gb.on_press(); // PickPiece(Black Pawns)
        assert_eq!(gb.stage, SelectionStage::PickPiece);
        let files_b: Vec<u8> = gb.filtered_pieces.iter().map(|s| s.file()).collect();
        assert_eq!(files_b, vec![7, 6, 5, 4, 3, 2, 1, 0]);
        // Wrapping UP/DOWN doesn't panic
        for _ in 0..20 { gb.on_up(); }
        for _ in 0..20 { gb.on_down(); }
    }

    #[test]
    fn test_all_side_control_and_engine_combinations() {
        let ctrls = [SideControl::Player, SideControl::PlayerAssist, SideControl::FullAi];
        let engs = [EngineKind::Rust, EngineKind::TinyPawn, EngineKind::Hybrid];
        let mut epd = Epd::new();
        for &wc in &ctrls {
            for &bc in &ctrls {
                for &we in &engs {
                    for &be in &engs {
                        let mut g = GameState::new();
                        g.white_control = wc;
                        g.black_control = bc;
                        g.white_engine = we;
                        g.black_engine = be;
                        assert_eq!(g.active_engine_for_turn(), we);
                        assert_eq!(g.is_cpu_turn(), wc == SideControl::FullAi);
                        assert_eq!(g.needs_ai_assist(), wc == SideControl::PlayerAssist);
                        gfx::render_ui(&mut epd, &g);
                        assert!(epd.black_pixel_count() > 200);
                    }
                }
            }
        }
    }

    #[test]
    fn test_setup_board_presets_and_invalid_position_rejection() {
        let mut g = GameState::new();
        g.enter_setup();

        // All 5 presets + standard start must load & start cleanly
        for fen in [FEN_KQ_MATE, FEN_KR_MATE, FEN_PAWN_ENDGAME, FEN_ITALIAN, FEN_BACK_RANK] {
            g.enter_setup();
            g.load_setup_from_fen(fen);
            assert!(g.try_start_from_setup(Color::White), "preset failed: {}", fen);
            assert_eq!(g.screen, UiScreen::Game);
        }

        // Invalid: missing White King
        g.enter_setup();
        g.load_setup_from_fen(FEN_KINGS_ONLY);
        g.setup_set_piece(Square::from_coords(4, 0), None);
        assert!(!g.try_start_from_setup(Color::White));
        assert_eq!(g.setup_err, Some("NEED 1W + 1B KING"));

        // Invalid: two White Kings
        g.load_setup_from_fen(FEN_KINGS_ONLY);
        g.setup_set_piece(Square::from_coords(0, 0), Some(Piece::new(Color::White, PieceKind::King)));
        assert!(!g.try_start_from_setup(Color::White));
        assert_eq!(g.setup_err, Some("NEED 1W + 1B KING"));

        // Invalid: pawn on rank 1 or rank 8
        g.load_setup_from_fen(FEN_KINGS_ONLY);
        g.setup_set_piece(Square::from_coords(0, 7), Some(Piece::new(Color::White, PieceKind::Pawn)));
        assert!(!g.try_start_from_setup(Color::White));
        assert_eq!(g.setup_err, Some("NO PAWN R1/R8"));

        // Invalid: opponent King already in check (White Rook on e2 attacking Black King on e8 with White to move!)
        g.load_setup_from_fen(FEN_KINGS_ONLY);
        g.setup_set_piece(Square::from_coords(4, 1), Some(Piece::new(Color::White, PieceKind::Rook)));
        assert!(!g.try_start_from_setup(Color::White));
        assert!(matches!(g.setup_err, Some("OPP KING IN CHK!") | Some("INVALID POSITION")));

        // Invalid: adjacent Kings
        g.load_setup_from_fen(FEN_KINGS_ONLY);
        g.setup_set_piece(Square::from_coords(4, 7), None);
        g.setup_set_piece(Square::from_coords(4, 1), Some(Piece::new(Color::Black, PieceKind::King)));
        assert!(!g.try_start_from_setup(Color::White));
        assert!(matches!(g.setup_err, Some("OPP KING IN CHK!") | Some("INVALID POSITION")));

        // Valid custom start + undo stops cleanly at custom start (never goes past it)
        g.load_setup_from_fen(FEN_KR_MATE);
        assert!(g.try_start_from_setup(Color::White));
        g.black_control = SideControl::Player;
        let start_hash = g.pos.hash();
        g.apply_move(find_move(&g.pos, "d2a2"));
        g.undo_move();
        assert_eq!(g.pos.hash(), start_hash);
        g.undo_move(); // extra undo at ply 0 is a no-op!
        assert_eq!(g.pos.hash(), start_hash);
    }

    #[test]
    fn test_ultra_long_game_over_256_plies_rebase_safety() {
        let mut g = GameState::new();
        g.white_control = SideControl::Player;
        g.black_control = SideControl::Player;
        // Shuffle knights back and forth for 265 plies (ignoring draw check, exercising apply_move rebase)
        let seq = ["g1f3", "g8f6", "f3g1", "f6g8"];
        for i in 0..264 {
            let m = find_move(&g.pos, seq[i % 4]);
            g.apply_move(m);
        }
        assert!(g.moves.len() <= MAX_SAVED_MOVES);
        let h_before = g.pos.hash();
        let m_extra = find_move(&g.pos, "e2e4");
        g.apply_move(m_extra);
        g.undo_move();
        assert_eq!(g.pos.hash(), h_before);
    }

    // ==================== 3. PCH3 SAVE/LOAD ROBUSTNESS ====================

    #[test]
    fn test_pch3_binary_roundtrip_and_corruption_handling() {
        let mut g = GameState::new();
        g.white_control = SideControl::PlayerAssist;
        g.black_control = SideControl::Player;
        g.white_engine = EngineKind::Hybrid;
        g.black_engine = EngineKind::Rust;
        g.toggle_play_as();
        assert!(g.start_from_fen(FEN_ITALIAN));
        g.apply_move(find_move(&g.pos, "c4f7"));
        g.apply_move(find_move(&g.pos, "g8f7"));

        let saved = g.to_saved();
        let (buf, _crc) = encode_saved(&saved);
        let decoded = decode_saved(&buf).expect("valid PCH3 buffer must decode");
        assert_eq!(decoded, saved);

        let mut g2 = GameState::new();
        g2.restore(&decoded);
        assert_eq!(g2.pos.hash(), g.pos.hash());
        assert_eq!(g2.moves.len(), 2);
        assert_eq!(g2.white_engine, EngineKind::Hybrid);
        assert_eq!(g2.black_engine, EngineKind::Rust);
        assert!(g2.play_as_black && g2.flipped);

        // 1. Truncated buffers
        assert!(decode_saved(&[]).is_none());
        assert!(decode_saved(&buf[..10]).is_none());
        assert!(decode_saved(&buf[..RECORD_BYTES - 1]).is_none());

        // 2. Corrupt magic
        let mut bad_magic = buf;
        bad_magic[0] ^= 0xFF;
        assert!(decode_saved(&bad_magic).is_none());

        // 3. Single-bit CRC corruption
        let mut bad_crc = buf;
        bad_crc[42] ^= 0x01;
        assert!(decode_saved(&bad_crc).is_none());

        // 4. Out-of-range move_count with valid CRC
        let mut bad_mc = buf;
        bad_mc[12..14].copy_from_slice(&((MAX_SAVED_MOVES as u16) + 1).to_le_bytes());
        let c = storage::crc32(&bad_mc[..RECORD_BYTES - 4]);
        bad_mc[RECORD_BYTES - 4..].copy_from_slice(&c.to_le_bytes());
        assert!(decode_saved(&bad_mc).is_none());

        // 5. Out-of-range start_fen_len with valid CRC
        let mut bad_fl = buf;
        bad_fl[14] = (MAX_FEN_BYTES as u8) + 1;
        let c2 = storage::crc32(&bad_fl[..RECORD_BYTES - 4]);
        bad_fl[RECORD_BYTES - 4..].copy_from_slice(&c2.to_le_bytes());
        assert!(decode_saved(&bad_fl).is_none());

        // 6. Invalid UTF-8 FEN with valid CRC
        let mut bad_utf8 = buf;
        bad_utf8[14] = 4;
        bad_utf8[20..24].copy_from_slice(&[0xFF, 0xFE, 0xFD, 0xFC]);
        let c3 = storage::crc32(&bad_utf8[..RECORD_BYTES - 4]);
        bad_utf8[RECORD_BYTES - 4..].copy_from_slice(&c3.to_le_bytes());
        assert!(decode_saved(&bad_utf8).is_none());

        // 7. Invalid chess FEN in SavedState -> restore falls back cleanly to Position::start() without panic
        let mut bad_chess_fen = saved;
        let bogus = b"not a real fen";
        bad_chess_fen.start_fen_len = bogus.len() as u8;
        bad_chess_fen.start_fen[..bogus.len()].copy_from_slice(bogus);
        let mut g3 = GameState::new();
        g3.restore(&bad_chess_fen);
        assert_eq!(g3.pos.hash(), Position::start().hash());
    }

    // ==================== 4. 10,000-STEP ADVERSARIAL FUZZ TEST ====================

    #[test]
    fn test_10000_step_random_input_fuzz_all_screens_zero_panics() {
        let mut g = GameState::new();
        let mut epd = Epd::new();
        let mut seed: u64 = 0xDEAD_BEEF_CAFE_1234;
        let mut next_u32 = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 16) as u32
        };

        let mut saw_menu = false;
        let mut saw_setup = false;
        let mut saw_setup_menu = false;
        let mut saw_game = false;

        for step in 0..10_000usize {
            match g.screen {
                UiScreen::Menu => saw_menu = true,
                UiScreen::Setup => saw_setup = true,
                UiScreen::SetupMenu => saw_setup_menu = true,
                UiScreen::Game | UiScreen::Promote(_) => saw_game = true,
            }

            // Periodically inject either a legal best_move or a deliberately stale/illegal best_move!
            if step % 37 == 0 {
                let lm = legal_moves(&g.pos);
                if !lm.is_empty() {
                    g.best_move = Some(lm.as_slice()[(next_u32() as usize) % lm.len()]);
                    g.eval_cp = Some((next_u32() as i32 % 400) - 200);
                }
            } else if step % 97 == 0 {
                // Deliberately stale Move::NULL to test gfx/game guards
                g.best_move = Some(Move::NULL);
            }

            // Simulate CPU move if it's CPU turn
            if g.is_cpu_turn() && step % 5 == 0 {
                let lm = legal_moves(&g.pos);
                if !lm.is_empty() {
                    let mv = lm.as_slice()[(next_u32() as usize) % lm.len()];
                    g.apply_move(mv);
                }
            }

            match next_u32() % 10 {
                0 | 1 => g.on_up(),
                2 | 3 => g.on_down(),
                4 | 5 => g.on_press(),
                6 => g.on_back(),
                7 => g.on_menu(),
                8 => {
                    if g.screen == UiScreen::Setup {
                        g.setup_clear_square();
                    } else {
                        let _ = g.play_suggested_move();
                    }
                }
                _ => {
                    // Clear sleep request so fuzzing stays active
                    g.request_sleep = false;
                }
            }

            // Render framebuffer on every 4th step (2,500 full renders!)
            if step % 4 == 0 {
                gfx::render_ui(&mut epd, &g);
                assert!(epd.black_pixel_count() > 50, "blank screen at step {}", step);
            }

            // Cursor invariants
            assert!(g.menu_idx < MenuChoice::ALL.len());
            assert!(g.setup_menu_idx < SetupMenuChoice::ALL.len());
            assert!(g.setup_cursor < 64);
        }

        assert!(saw_game && saw_menu && saw_setup && saw_setup_menu);
    }
}

