//! Automated on-chip benchmark and verification suite (enabled only with feature selftest).

use chess_core::{GameStatus, Move, PieceKind, Position, Square, game_status, legal_moves};
use embassy_time::{Duration, Instant, Timer};
use log::info;

use crate::engine_worker::{BENCH_REQUEST, cancel_search, submit_job, take_update};
use crate::game::{EngineKind, GameState, SideControl, TimePreset};
use crate::storage;

fn find_move(pos: &Position, uci: &str) -> Option<Move> {
    let list = legal_moves(pos);
    for &m in list.as_slice() {
        if m.uci().as_str() == uci {
            return Some(m);
        }
    }
    None
}

fn sq(file: u8, rank: u8) -> Square {
    Square::from_coords(file, rank)
}

async fn wait_job(seq: u32, max_ms: u64) -> Option<crate::engine_worker::EngineUpdate> {
    let t0 = Instant::now().as_millis();
    let mut last = None;
    loop {
        if let Some(u) = take_update() {
            if u.seq == seq {
                let done = u.finished;
                last = Some(u);
                if done {
                    return last;
                }
            }
        }
        if Instant::now().as_millis().saturating_sub(t0) >= max_ms {
            return last;
        }
        Timer::after(Duration::from_millis(10)).await;
    }
}

pub async fn run() {
    info!("========================================");
    info!("POCKETCHESS ON-CHIP SELFTEST & BENCHMARK");
    info!("========================================");
    info!(
        "MEM: heap_free={} bytes, heap_used={} bytes",
        esp_alloc::HEAP.free(),
        esp_alloc::HEAP.used()
    );

    // 1. Trigger Core 1 on-chip benchmark (Rust NNUE 1s/3s/5s + TinyPawn S3 SIMD)
    info!("--- [1/7] CORE 1 ENGINE BENCHMARK (Rust NNUE + TinyPawn S3 SIMD) ---");
    BENCH_REQUEST.store(true, core::sync::atomic::Ordering::Release);
    while BENCH_REQUEST.load(core::sync::atomic::Ordering::Acquire) {
        Timer::after(Duration::from_millis(50)).await;
    }
    let start_pos = Position::start();
    let hist = [start_pos.hash()];
    let seq = submit_job(start_pos.clone(), &hist, EngineKind::TinyPawn, TimePreset::Instant, 5, false);
    if let Some(u) = wait_job(seq, 45_000).await {
        info!(
            "BENCH_SENTINEL: TinyPawn startpos move={} win={:?}% elapsed={}ms",
            u.best_move.uci().as_str(),
            u.tp_win_pct,
            u.elapsed_ms
        );
    }

    // 1b. Rust NNUE 1s / 3s / 5s on midgame tactical FEN + TinyPawn on midgame FEN
    let mid_fen = "r1bq1rk1/ppp2ppp/2np1n2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQ1RK1 w - - 0 7";
    let mid_pos = Position::from_fen(mid_fen).unwrap();
    let mid_hist = [mid_pos.hash()];
    for (label, preset, wait_cap) in [
        ("1s", TimePreset::Sec1, 2_500u64),
        ("3s", TimePreset::Sec3, 4_500u64),
        ("5s", TimePreset::Sec5, 6_500u64),
    ] {
        let s = submit_job(mid_pos.clone(), &mid_hist, EngineKind::Rust, preset, 5, false);
        if let Some(u) = wait_job(s, wait_cap).await {
            let nps = if u.elapsed_ms > 0 { u.nodes * 1000 / u.elapsed_ms } else { 0 };
            info!(
                "BENCH_MID_RUST_{}: move={} depth={} nodes={} nps={} eval={:?}cp elapsed={}ms",
                label, u.best_move.uci().as_str(), u.depth, u.nodes, nps, u.eval_cp, u.elapsed_ms
            );
        }
    }
    let s_tp_mid = submit_job(mid_pos.clone(), &mid_hist, EngineKind::TinyPawn, TimePreset::Instant, 5, false);
    if let Some(u) = wait_job(s_tp_mid, 2_500).await {
        info!(
            "BENCH_MID_TPWN: move={} win={:?}% elapsed={}ms",
            u.best_move.uci().as_str(), u.tp_win_pct, u.elapsed_ms
        );
    }

    // 2. Hybrid mode test (TinyPawn instant -> Rust NNUE refinement)
    info!("--- [2/7] HYBRID MODE (TinyPawn instant + Rust NNUE refinement) ---");
    let seq_h = submit_job(start_pos.clone(), &hist, EngineKind::Hybrid, TimePreset::Sec1, 5, false);
    let mut saw_tp = false;
    let mut saw_rust = false;
    let t0 = Instant::now().as_millis();
    while Instant::now().as_millis().saturating_sub(t0) < 3_500 {
        if let Some(u) = take_update() {
            if u.seq == seq_h {
                if u.tp_win_pct.is_some() && !saw_tp {
                    saw_tp = true;
                    info!("HYBRID_STAGE1_TP: move={} win={:?}% elapsed={}ms", u.best_move.uci().as_str(), u.tp_win_pct, u.elapsed_ms);
                }
                if u.eval_cp.is_some() && u.finished {
                    saw_rust = true;
                    info!("HYBRID_STAGE2_RUST: move={} depth={} eval={:?}cp nodes={} elapsed={}ms", u.best_move.uci().as_str(), u.depth, u.eval_cp, u.nodes, u.elapsed_ms);
                    break;
                }
            }
        }
        Timer::after(Duration::from_millis(10)).await;
    }
    info!("HYBRID_PASS: tp={} rust={}", saw_tp, saw_rust);

    // 3. AI Move Advisor mode test
    info!("--- [3/7] AI MOVE ADVISOR MODE ---");
    let mut adv = GameState::new();
    adv.white_control = SideControl::PlayerAssist;
    adv.white_engine = EngineKind::Rust;
    adv.time_preset = TimePreset::Sec1;
    let is_cpu = adv.is_cpu_turn();
    let seq_a = submit_job(adv.pos.clone(), &adv.hashes, EngineKind::Rust, TimePreset::Sec1, 5, false);
    if let Some(u) = wait_job(seq_a, 3_000).await {
        // hint received
        adv.eval_cp = u.eval_cp;
        // depth received
        adv.apply_move(u.best_move);
        info!(
            "ADVISOR_PASS: is_cpu_turn={} suggested={} depth={} eval={:?}cp ply={}",
            is_cpu, u.best_move.uci().as_str(), u.depth, u.eval_cp, adv.moves.len()
        );
    }

    // 4. Rust vs TinyPawn Face-Off (4 real plies)
    info!("--- [4/7] RUST VS TINYPAWN FACE-OFF (4 PLIES) ---");
    let mut duel = GameState::new();
    duel.white_control = SideControl::FullAi;
    duel.black_control = SideControl::FullAi;
    duel.white_engine = EngineKind::Rust;
    duel.black_engine = EngineKind::TinyPawn;
    duel.time_preset = TimePreset::Sec1;
    let mut duel_ok = true;
    for ply in 1..=4 {
        let eng = duel.active_engine_for_turn();
        let tag = match eng {
            EngineKind::Rust => "RUST",
            EngineKind::TinyPawn => "TPWN",
            EngineKind::Hybrid => "HYBR",
        };
        let s = submit_job(duel.pos.clone(), &duel.hashes, eng, TimePreset::Sec1, 5, false);
        if let Some(u) = wait_job(s, 3_500).await {
            let before = duel.moves.len();
            duel.apply_move(u.best_move);
            let applied = duel.moves.len() == before + 1;
            duel_ok &= applied;
            info!(
                "DUEL ply={} engine={} move={} depth={} eval={:?} win={:?}% elapsed={}ms applied={}",
                ply, tag, u.best_move.uci().as_str(), u.depth, u.eval_cp, u.tp_win_pct, u.elapsed_ms, applied
            );
        } else {
            duel_ok = false;
            info!("DUEL ply={} TIMEOUT", ply);
        }
    }
    info!("DUEL_PASS: ok={} final_ply={}", duel_ok, duel.moves.len());

    // 5. Search cancellation test
    info!("--- [5/7] SEARCH CANCELLATION ---");
    let seq_c = submit_job(start_pos.clone(), &hist, EngineKind::Rust, TimePreset::Sec5, 5, false);
    Timer::after(Duration::from_millis(150)).await;
    let tc0 = Instant::now().as_millis();
    cancel_search();
    let seq_after = submit_job(start_pos.clone(), &hist, EngineKind::TinyPawn, TimePreset::Instant, 5, false);
    let after_res = wait_job(seq_after, 2_000).await;
    let cancel_ms = Instant::now().as_millis().saturating_sub(tc0);
    info!(
        "CANCEL_PASS: cancelled_seq={} followup_ok={} total_recovery_ms={}",
        seq_c,
        after_res.is_some(),
        cancel_ms
    );

    // 6. Chess rules & Undo verification
    info!("--- [6/7] CHESS RULES & UNDO ---");
    let mut castle_pos = Position::from_fen("r3k2r/pppppppp/8/8/8/8/PPPPPPPP/R3K2R w KQkq - 0 1").unwrap();
    let cm = find_move(&castle_pos, "e1g1").unwrap();
    castle_pos = castle_pos.make_move(cm);
    let castle_ok = castle_pos.piece_at(sq(6, 0)).map(|p| p.kind()) == Some(PieceKind::King)
        && castle_pos.piece_at(sq(5, 0)).map(|p| p.kind()) == Some(PieceKind::Rook);

    let mut ep_pos = Position::from_fen("rnbqkbnr/ppp1pppp/8/3pP3/8/8/PPPP1PPP/RNBQKBNR w KQkq d6 0 3").unwrap();
    let epm = find_move(&ep_pos, "e5d6").unwrap();
    ep_pos = ep_pos.make_move(epm);
    let ep_ok = ep_pos.piece_at(sq(3, 5)).map(|p| p.kind()) == Some(PieceKind::Pawn)
        && ep_pos.piece_at(sq(3, 4)).is_none();

    let mut pr_pos = Position::from_fen("8/4P3/8/8/8/8/k7/4K3 w - - 0 1").unwrap();
    let prm = find_move(&pr_pos, "e7e8q").unwrap();
    pr_pos = pr_pos.make_move(prm);
    let promo_ok = pr_pos.piece_at(sq(4, 7)).map(|p| p.kind()) == Some(PieceKind::Queen);

    let mut mate_pos = Position::from_fen("r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4").unwrap();
    let mm = find_move(&mate_pos, "h5f7").unwrap();
    mate_pos = mate_pos.make_move(mm);
    let mate_ok = matches!(game_status(&mate_pos, &[mate_pos.hash()]), GameStatus::Checkmate { winner: _ });

    let stale_pos = Position::from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1").unwrap();
    let stale_ok = matches!(game_status(&stale_pos, &[stale_pos.hash()]), GameStatus::Stalemate);

    let mut rep_game = GameState::new();
    for uci in ["g1f3", "g8f6", "f3g1", "f6g8", "g1f3", "g8f6", "f3g1", "f6g8"] {
        let m = find_move(&rep_game.pos, uci).unwrap();
        rep_game.apply_move(m);
    }
    let rep_ok = rep_game.hashes.iter().filter(|&&h| h == rep_game.pos.hash()).count() >= 3;
    let ply_before_undo = rep_game.moves.len();
    rep_game.undo_move();
    let undo_ok = rep_game.moves.len() + 2 == ply_before_undo;

    info!(
        "RULES_PASS: castle={} ep={} promo={} checkmate={} stalemate={} repetition={} undo={}",
        castle_ok, ep_ok, promo_ok, mate_ok, stale_ok, rep_ok, undo_ok
    );

    // 7. Flash savegame persistence (0x400000 CRC32)
    info!("--- [7/7] FLASH SAVEGAME PERSISTENCE (0x400000 CRC32) ---");
    let mut gsave = GameState::new();
    gsave.white_control = SideControl::PlayerAssist;
    gsave.black_control = SideControl::FullAi;
    gsave.white_engine = EngineKind::Rust;
    gsave.black_engine = EngineKind::TinyPawn;
    for uci in ["e2e4", "e7e5", "g1f3"] {
        let m = find_move(&gsave.pos, uci).unwrap();
        gsave.apply_move(m);
    }
    let snap = gsave.to_saved();
    let wrote = storage::save_game(&snap);
    let loaded_opt = storage::load_game();
    let mut flash_ok = false;
    if let Some(loaded) = loaded_opt {
        let mut grest = GameState::new();
        grest.restore(&loaded);
        flash_ok = wrote
            && grest.moves.len() == 3
            && grest.white_control == SideControl::PlayerAssist && grest.black_control == SideControl::FullAi && grest.white_engine == EngineKind::Rust && grest.black_engine == EngineKind::TinyPawn
            && grest.pos.hash() == gsave.pos.hash();
    }
    // Also verify custom Setup Board FEN persistence + undo to custom startpos (PCH3)
    let mut gcustom = GameState::new();
    let custom_started = gcustom.start_from_fen(crate::game::FEN_KR_MATE);
    let custom_hash = gcustom.pos.hash();
    let m_kr = find_move(&gcustom.pos, "d2a2").unwrap();
    gcustom.apply_move(m_kr);
    let cwrote = storage::save_game(&gcustom.to_saved());
    if let Some(cloaded) = storage::load_game() {
        let mut crest = GameState::new();
        crest.restore(&cloaded);
        let match_after = crest.pos.hash() == gcustom.pos.hash() && crest.moves.len() == 1;
        crest.black_control = SideControl::Player;
        crest.undo_move();
        let undo_custom_ok = crest.pos.hash() == custom_hash && crest.moves.is_empty();
        flash_ok = flash_ok && custom_started && cwrote && match_after && undo_custom_ok;
    } else {
        flash_ok = false;
    }
    let fresh = GameState::new().to_saved();
    let reset_ok = storage::save_game(&fresh);
    info!("FLASH_PASS: wrote={} verified={} reset_clean={}", wrote, flash_ok, reset_ok);
    info!("========================================");
    info!("SELFTEST COMPLETE");
    info!("========================================");
}
