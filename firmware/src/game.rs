//! PocketChess game state:
//! - Flexible per-side Player / AI Assist / Full AI + AI 1 / AI 2 configuration.
//! - Piece-Type Quick-Jump (P/N/B/R/Q/K -> piece -> destination) with auto-skip & live board preview.
//! - Board Setup & Targeted Practice editor with custom start position persistence & undo.

use chess_core::{
    Color, GameStatus, Move, Piece, PieceKind, Position, Square, game_status, legal_moves,
};
use chess_engine::mate_in;
use heapless::Vec;
use crate::storage::{MAX_FEN_BYTES, MAX_SAVED_MOVES, SavedState};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum SideControl {
    Player = 0,
    PlayerAssist = 1,
    FullAi = 2,
}

impl SideControl {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Player,
            2 => Self::FullAi,
            _ => Self::PlayerAssist,
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Player => Self::PlayerAssist,
            Self::PlayerAssist => Self::FullAi,
            Self::FullAi => Self::Player,
        }
    }
    pub fn is_human(self) -> bool {
        !matches!(self, Self::FullAi)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum EngineKind {
    Hybrid = 0,
    Rust = 1,
    TinyPawn = 2,
}

impl EngineKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Rust,
            2 => Self::TinyPawn,
            _ => Self::Hybrid,
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Rust => Self::TinyPawn,
            Self::TinyPawn => Self::Hybrid,
            Self::Hybrid => Self::Rust,
        }
    }
    pub fn short_tag(self) -> &'static str {
        match self {
            Self::Rust => "AI1",
            Self::TinyPawn => "AI2",
            Self::Hybrid => "HYB",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum TimePreset {
    Instant = 0,
    Sec1 = 1,
    Sec3 = 2,
    Sec5 = 3,
    Sec10 = 4,
    Sec30 = 5,
    Unlimited = 6,
}

impl TimePreset {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Instant,
            1 => Self::Sec1,
            2 => Self::Sec3,
            3 => Self::Sec5,
            4 => Self::Sec10,
            5 => Self::Sec30,
            6 => Self::Unlimited,
            _ => Self::Sec3,
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Instant => Self::Sec1,
            Self::Sec1 => Self::Sec3,
            Self::Sec3 => Self::Sec5,
            Self::Sec5 => Self::Sec10,
            Self::Sec10 => Self::Sec30,
            Self::Sec30 => Self::Unlimited,
            Self::Unlimited => Self::Instant,
        }
    }
    pub fn ms(self) -> Option<u64> {
        match self {
            Self::Instant => Some(150),
            Self::Sec1 => Some(1_000),
            Self::Sec3 => Some(3_000),
            Self::Sec5 => Some(5_000),
            Self::Sec10 => Some(10_000),
            Self::Sec30 => Some(30_000),
            Self::Unlimited => None,
        }
    }
}

/// 3-stage (auto-2-stage) Piece-Type Quick-Jump navigation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SelectionStage {
    PickKind,
    PickPiece,
    PickDest,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuChoice {
    WhiteControl,
    BlackControl,
    WhiteEngine,
    BlackEngine,
    PlayAs,
    PlayHint,
    NewGame,
    SetupBoard,
    Undo,
    ThinkTime,
    Difficulty,
    FlipBoard,
    SaveGame,
    Sleep,
}

impl MenuChoice {
    pub const ALL: [MenuChoice; 14] = [
        Self::WhiteControl,
        Self::BlackControl,
        Self::WhiteEngine,
        Self::BlackEngine,
        Self::PlayAs,
        Self::PlayHint,
        Self::NewGame,
        Self::SetupBoard,
        Self::Undo,
        Self::ThinkTime,
        Self::Difficulty,
        Self::FlipBoard,
        Self::SaveGame,
        Self::Sleep,
    ];
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SetupMenuChoice {
    PlayWhite,
    PlayBlack,
    PresetKqMate,
    PresetKrMate,
    PresetPawnEndgame,
    PresetItalian,
    PresetBackRank,
    ClearKingsOnly,
    ResetStandard,
    Cancel,
}

impl SetupMenuChoice {
    pub const ALL: [SetupMenuChoice; 10] = [
        Self::PlayWhite,
        Self::PlayBlack,
        Self::PresetKqMate,
        Self::PresetKrMate,
        Self::PresetPawnEndgame,
        Self::PresetItalian,
        Self::PresetBackRank,
        Self::ClearKingsOnly,
        Self::ResetStandard,
        Self::Cancel,
    ];
}

pub const FEN_KQ_MATE: &str = "4k3/8/8/8/8/8/3Q4/4K3 w - - 0 1";
pub const FEN_KR_MATE: &str = "4k3/8/8/8/8/8/3R4/4K3 w - - 0 1";
pub const FEN_PAWN_ENDGAME: &str = "8/5pk1/8/8/4P3/8/5K2/8 w - - 0 1";
pub const FEN_ITALIAN: &str = "r1bq1rk1/ppp2ppp/2np1n2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQ1RK1 w - - 0 7";
pub const FEN_BACK_RANK: &str = "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1";
pub const FEN_KINGS_ONLY: &str = "4k3/8/8/8/8/8/8/4K3 w - - 0 1";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UiScreen {
    Game,
    Menu,
    Promote(usize),
    Setup,
    SetupMenu,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EngineStatus {
    Ready,
    Thinking,
    Assisting,
}

const KIND_ORDER: [PieceKind; 6] = [
    PieceKind::Pawn,
    PieceKind::Knight,
    PieceKind::Bishop,
    PieceKind::Rook,
    PieceKind::Queen,
    PieceKind::King,
];

pub fn kind_char(k: PieceKind) -> char {
    match k {
        PieceKind::Pawn => 'P',
        PieceKind::Knight => 'N',
        PieceKind::Bishop => 'B',
        PieceKind::Rook => 'R',
        PieceKind::Queen => 'Q',
        PieceKind::King => 'K',
    }
}

pub fn kind_name(k: PieceKind) -> &'static str {
    match k {
        PieceKind::Pawn => "PAWN",
        PieceKind::Knight => "KNIGHT",
        PieceKind::Bishop => "BISHOP",
        PieceKind::Rook => "ROOK",
        PieceKind::Queen => "QUEEN",
        PieceKind::King => "KING",
    }
}

pub fn sq_name(sq: Square) -> heapless::String<4> {
    let mut s = heapless::String::new();
    let _ = s.push((b'a' + sq.file()) as char);
    let _ = s.push((b'1' + sq.rank()) as char);
    s
}

const SETUP_CYCLE: [Option<Piece>; 13] = [
    None,
    Some(Piece::new(Color::White, PieceKind::Pawn)),
    Some(Piece::new(Color::White, PieceKind::Knight)),
    Some(Piece::new(Color::White, PieceKind::Bishop)),
    Some(Piece::new(Color::White, PieceKind::Rook)),
    Some(Piece::new(Color::White, PieceKind::Queen)),
    Some(Piece::new(Color::White, PieceKind::King)),
    Some(Piece::new(Color::Black, PieceKind::Pawn)),
    Some(Piece::new(Color::Black, PieceKind::Knight)),
    Some(Piece::new(Color::Black, PieceKind::Bishop)),
    Some(Piece::new(Color::Black, PieceKind::Rook)),
    Some(Piece::new(Color::Black, PieceKind::Queen)),
    Some(Piece::new(Color::Black, PieceKind::King)),
];

pub struct GameState {
    pub start_pos: Position,
    pub custom_start_fen: Option<heapless::String<MAX_FEN_BYTES>>,
    pub pos: Position,
    pub moves: Vec<Move, MAX_SAVED_MOVES>,
    pub hashes: Vec<u64, { MAX_SAVED_MOVES + 1 }>,
    pub last_move: Option<Move>,

    pub white_control: SideControl,
    pub black_control: SideControl,
    pub white_engine: EngineKind,
    pub black_engine: EngineKind,
    pub play_as_black: bool,
    pub time_preset: TimePreset,
    pub difficulty: u8,
    pub flipped: bool,

    pub screen: UiScreen,
    pub menu_idx: usize,
    pub stage: SelectionStage,
    pub available_kinds: Vec<PieceKind, 6>,
    pub kind_cursor: usize,
    pub filtered_pieces: Vec<Square, 16>,
    pub piece_cursor: usize,
    pub selected_sq: Option<Square>,
    pub legal_dests: Vec<Square, 32>,
    pub dest_cursor: usize,
    pub pending_promo: Option<(Square, Square)>,

    pub setup_board: [Option<Piece>; 64],
    pub setup_cursor: usize,
    pub setup_menu_idx: usize,
    pub setup_err: Option<&'static str>,

    pub engine_status: EngineStatus,
    pub best_move: Option<Move>,
    pub eval_cp: Option<i32>,
    pub tp_win_pct: Option<u8>,
    pub is_tp_only_result: bool,
    pub search_depth: u8,
    pub think_ms: u64,
    pub status_msg: Option<&'static str>,

    pub request_save: bool,
    pub request_sleep: bool,
    pub position_changed: bool,
    pub duel_paused: bool,
    pub dirty: bool,
    /// Request a full GC refresh for layout jumps that stay on the same UiScreen.
    pub needs_full_refresh: bool,
}

impl GameState {
    pub fn new() -> Self {
        let start_pos = Position::start();
        let pos = start_pos.clone();
        let mut hashes = Vec::new();
        let _ = hashes.push(pos.hash());
        let mut s = Self {
            start_pos,
            custom_start_fen: None,
            pos,
            moves: Vec::new(),
            hashes,
            last_move: None,
            white_control: SideControl::PlayerAssist,
            black_control: SideControl::FullAi,
            white_engine: EngineKind::Rust,
            black_engine: EngineKind::TinyPawn,
            play_as_black: false,
            time_preset: TimePreset::Sec3,
            difficulty: 8,
            flipped: false,
            screen: UiScreen::Game,
            menu_idx: 0,
            stage: SelectionStage::PickKind,
            available_kinds: Vec::new(),
            kind_cursor: 0,
            filtered_pieces: Vec::new(),
            piece_cursor: 0,
            selected_sq: None,
            legal_dests: Vec::new(),
            dest_cursor: 0,
            pending_promo: None,
            setup_board: [None; 64],
            setup_cursor: 28,
            setup_menu_idx: 0,
            setup_err: None,
            engine_status: EngineStatus::Ready,
            best_move: None,
            eval_cp: None,
            tp_win_pct: None,
            is_tp_only_result: false,
            search_depth: 0,
            think_ms: 0,
            status_msg: None,
            request_save: false,
            request_sleep: false,
            position_changed: true,
            duel_paused: false,
            dirty: true,
            needs_full_refresh: true,
        };
        s.rebuild_selectable();
        s
    }

    pub fn current_control(&self) -> SideControl {
        if self.pos.side_to_move() == Color::White { self.white_control } else { self.black_control }
    }

    pub fn active_engine_for_turn(&self) -> EngineKind {
        if self.pos.side_to_move() == Color::White { self.white_engine } else { self.black_engine }
    }

    pub fn is_both_full_ai(&self) -> bool {
        self.white_control == SideControl::FullAi && self.black_control == SideControl::FullAi
    }

    pub fn is_game_over(&self) -> bool {
        self.game_status_now() != GameStatus::Ongoing
    }

    pub fn game_status_now(&self) -> GameStatus {
        let history = if self.hashes.len() > 1 { &self.hashes[..self.hashes.len() - 1] } else { &[] };
        game_status(&self.pos, history)
    }

    pub fn is_cpu_turn(&self) -> bool {
        if self.screen == UiScreen::Setup || self.screen == UiScreen::SetupMenu { return false; }
        if self.is_game_over() { return false; }
        if self.current_control() != SideControl::FullAi { return false; }
        if self.is_both_full_ai() && self.duel_paused { return false; }
        true
    }

    pub fn needs_ai_assist(&self) -> bool {
        if self.screen == UiScreen::Setup || self.screen == UiScreen::SetupMenu { return false; }
        !self.is_game_over() && self.current_control() == SideControl::PlayerAssist
    }

    pub fn toggle_play_as(&mut self) {
        self.needs_full_refresh = true;
        self.play_as_black = !self.play_as_black;
        self.flipped = self.play_as_black;
        if self.white_control.is_human() != self.black_control.is_human() {
            core::mem::swap(&mut self.white_control, &mut self.black_control);
        }
        self.clear_selection();
        self.rebuild_selectable();
        self.position_changed = true;
        self.dirty = true;
    }

    pub fn restore(&mut self, saved: &SavedState) {
        self.white_control = SideControl::from_u8(saved.white_control);
        self.black_control = SideControl::from_u8(saved.black_control);
        self.white_engine = EngineKind::from_u8(saved.white_engine);
        self.black_engine = EngineKind::from_u8(saved.black_engine);
        self.play_as_black = saved.play_as_black != 0;
        self.time_preset = TimePreset::from_u8(saved.time_preset);
        self.difficulty = saved.difficulty.clamp(1, 8);
        self.flipped = saved.flipped != 0;

        self.start_pos = Position::start();
        self.custom_start_fen = None;
        let fen_len = (saved.start_fen_len as usize).min(MAX_FEN_BYTES);
        if fen_len > 0 {
            if let Ok(fen_str) = core::str::from_utf8(&saved.start_fen[..fen_len]) {
                if let Ok(parsed) = Position::from_fen(fen_str) {
                    self.start_pos = parsed;
                    let mut s = heapless::String::new();
                    let _ = s.push_str(fen_str);
                    self.custom_start_fen = Some(s);
                }
            }
        }

        self.pos = self.start_pos.clone();
        self.moves.clear();
        self.hashes.clear();
        let _ = self.hashes.push(self.pos.hash());
        self.last_move = None;

        for i in 0..(saved.move_count as usize).min(MAX_SAVED_MOVES) {
            let m = Move::from_raw(saved.moves_raw[i]);
            let list = legal_moves(&self.pos);
            if list.as_slice().contains(&m) {
                self.pos = self.pos.make_move(m);
                let _ = self.moves.push(m);
                let _ = self.hashes.push(self.pos.hash());
                self.last_move = Some(m);
            } else {
                break;
            }
        }
        self.clear_selection();
        self.rebuild_selectable();
        self.position_changed = true;
        self.dirty = true;
    }

    pub fn to_saved(&self) -> SavedState {
        let mut moves_raw = [0u16; MAX_SAVED_MOVES];
        for (i, &m) in self.moves.iter().enumerate() {
            moves_raw[i] = m.raw();
        }
        let mut start_fen = [0u8; MAX_FEN_BYTES];
        let mut start_fen_len = 0u8;
        if let Some(ref f) = self.custom_start_fen {
            let b = f.as_bytes();
            let n = b.len().min(MAX_FEN_BYTES);
            start_fen[..n].copy_from_slice(&b[..n]);
            start_fen_len = n as u8;
        }
        SavedState {
            white_control: self.white_control as u8,
            black_control: self.black_control as u8,
            white_engine: self.white_engine as u8,
            black_engine: self.black_engine as u8,
            play_as_black: if self.play_as_black { 1 } else { 0 },
            time_preset: self.time_preset as u8,
            difficulty: self.difficulty,
            flipped: if self.flipped { 1 } else { 0 },
            start_fen_len,
            start_fen,
            move_count: self.moves.len() as u16,
            moves_raw,
        }
    }

    pub fn reset_game(&mut self) {
        self.needs_full_refresh = true;
        self.start_pos = Position::start();
        self.custom_start_fen = None;
        self.pos = self.start_pos.clone();
        self.moves.clear();
        self.hashes.clear();
        let _ = self.hashes.push(self.pos.hash());
        self.last_move = None;
        self.duel_paused = false;
        self.clear_engine_display();
        self.clear_selection();
        self.rebuild_selectable();
        self.screen = UiScreen::Game;
        self.position_changed = true;
        self.dirty = true;
    }

    pub fn start_from_fen(&mut self, fen: &str) -> bool {
        self.needs_full_refresh = true;
        let Ok(parsed) = Position::from_fen(fen) else { return false; };
        let mut f = heapless::String::new();
        if f.push_str(fen).is_err() { return false; }
        self.start_pos = parsed;
        self.custom_start_fen = Some(f);
        self.pos = self.start_pos.clone();
        self.moves.clear();
        self.hashes.clear();
        let _ = self.hashes.push(self.pos.hash());
        self.last_move = None;
        self.duel_paused = false;
        self.clear_engine_display();
        self.clear_selection();
        self.rebuild_selectable();
        self.screen = UiScreen::Game;
        self.position_changed = true;
        self.dirty = true;
        true
    }

    // ==================== BOARD SETUP / PRACTICE EDITOR ====================

    pub fn enter_setup(&mut self) {
        let cur = self.pos.clone();
        self.load_setup_from_position(&cur);
        self.setup_cursor = 28;
        self.setup_menu_idx = 0;
        self.setup_err = None;
        self.screen = UiScreen::Setup;
        self.dirty = true;
    }

    pub fn load_setup_from_position(&mut self, p: &Position) {
        for idx in 0..64u8 {
            let sq = Square::from_coords(idx % 8, idx / 8);
            self.setup_board[idx as usize] = p.piece_at(sq);
        }
    }

    pub fn load_setup_from_fen(&mut self, fen: &str) {
        if let Ok(p) = Position::from_fen(fen) {
            self.load_setup_from_position(&p);
            self.setup_err = None;
        }
    }

    pub fn setup_cursor_sq(&self) -> Square {
        let vis_row = (self.setup_cursor / 8) as u8;
        let vis_col = (self.setup_cursor % 8) as u8;
        let file = if self.flipped { 7 - vis_col } else { vis_col };
        let rank = if self.flipped { vis_row } else { 7 - vis_row };
        Square::from_coords(file, rank)
    }

    pub fn setup_piece_at(&self, sq: Square) -> Option<Piece> {
        self.setup_board[(sq.rank() as usize) * 8 + (sq.file() as usize)]
    }

    pub fn setup_set_piece(&mut self, sq: Square, piece: Option<Piece>) {
        self.setup_board[(sq.rank() as usize) * 8 + (sq.file() as usize)] = piece;
    }

    pub fn setup_king_counts(&self) -> (u8, u8) {
        let mut wk = 0u8;
        let mut bk = 0u8;
        for p in self.setup_board.iter().flatten() {
            if p.kind() == PieceKind::King {
                if p.color() == Color::White { wk += 1; } else { bk += 1; }
            }
        }
        (wk, bk)
    }

    pub fn setup_cycle_piece(&mut self) {
        let sq = self.setup_cursor_sq();
        let cur = self.setup_piece_at(sq);
        let pos = SETUP_CYCLE.iter().position(|&x| x == cur).unwrap_or(0);
        let next = SETUP_CYCLE[(pos + 1) % SETUP_CYCLE.len()];
        self.setup_set_piece(sq, next);
        self.setup_err = None;
        self.dirty = true;
    }

    pub fn setup_clear_square(&mut self) {
        let sq = self.setup_cursor_sq();
        self.setup_set_piece(sq, None);
        self.setup_err = None;
        self.status_msg = Some("SQ CLEARED");
        self.dirty = true;
    }

    pub fn try_start_from_setup(&mut self, side_to_move: Color) -> bool {
        let (wk, bk) = self.setup_king_counts();
        if wk != 1 || bk != 1 {
            self.setup_err = Some("NEED 1W + 1B KING");
            self.screen = UiScreen::Setup;
            self.dirty = true;
            return false;
        }
        for f in 0..8u8 {
            for r in [0u8, 7u8] {
                if let Some(p) = self.setup_piece_at(Square::from_coords(f, r)) {
                    if p.kind() == PieceKind::Pawn {
                        self.setup_err = Some("NO PAWN R1/R8");
                        self.screen = UiScreen::Setup;
                        self.dirty = true;
                        return false;
                    }
                }
            }
        }
        let mut fen = heapless::String::<MAX_FEN_BYTES>::new();
        for rank in (0..8u8).rev() {
            let mut empty = 0u8;
            for file in 0..8u8 {
                if let Some(p) = self.setup_piece_at(Square::from_coords(file, rank)) {
                    if empty > 0 {
                        let _ = fen.push((b'0' + empty) as char);
                        empty = 0;
                    }
                    let _ = fen.push(p.fen_char());
                } else {
                    empty += 1;
                }
            }
            if empty > 0 {
                let _ = fen.push((b'0' + empty) as char);
            }
            if rank > 0 {
                let _ = fen.push('/');
            }
        }
        let _ = fen.push_str(if side_to_move == Color::White { " w " } else { " b " });
        let mut castling = heapless::String::<4>::new();
        let wk_home = self.setup_piece_at(Square::from_coords(4, 0)) == Some(Piece::new(Color::White, PieceKind::King));
        if wk_home && self.setup_piece_at(Square::from_coords(7, 0)) == Some(Piece::new(Color::White, PieceKind::Rook)) {
            let _ = castling.push('K');
        }
        if wk_home && self.setup_piece_at(Square::from_coords(0, 0)) == Some(Piece::new(Color::White, PieceKind::Rook)) {
            let _ = castling.push('Q');
        }
        let bk_home = self.setup_piece_at(Square::from_coords(4, 7)) == Some(Piece::new(Color::Black, PieceKind::King));
        if bk_home && self.setup_piece_at(Square::from_coords(7, 7)) == Some(Piece::new(Color::Black, PieceKind::Rook)) {
            let _ = castling.push('k');
        }
        if bk_home && self.setup_piece_at(Square::from_coords(0, 7)) == Some(Piece::new(Color::Black, PieceKind::Rook)) {
            let _ = castling.push('q');
        }
        if castling.is_empty() {
            let _ = fen.push('-');
        } else {
            let _ = fen.push_str(castling.as_str());
        }
        let _ = fen.push_str(" - 0 1");

        let Ok(parsed) = Position::from_fen(fen.as_str()) else {
            self.setup_err = Some("INVALID POSITION");
            self.screen = UiScreen::Setup;
            self.dirty = true;
            return false;
        };
        let opp = if side_to_move == Color::White { Color::Black } else { Color::White };
        let opp_king = parsed.king_square(opp);
        if parsed.is_attacked(opp_king, side_to_move) {
            self.setup_err = Some("OPP KING IN CHK!");
            self.screen = UiScreen::Setup;
            self.dirty = true;
            return false;
        }
        self.setup_err = None;
        self.start_from_fen(fen.as_str())
    }

    // ==================== CORE GAMEPLAY ====================

    pub fn clear_engine_display(&mut self) {
        self.best_move = None;
        self.eval_cp = None;
        self.tp_win_pct = None;
        self.is_tp_only_result = false;
        self.search_depth = 0;
        self.think_ms = 0;
        self.status_msg = None;
    }

    pub fn apply_move(&mut self, m: Move) {
        if self.moves.len() >= MAX_SAVED_MOVES {
            // Rebase start_pos so ultra-long >256-ply games never desync undo or flash save.
            let mut f = heapless::String::<MAX_FEN_BYTES>::new();
            if self.pos.write_fen(&mut f).is_ok() {
                self.start_pos = self.pos.clone();
                self.custom_start_fen = Some(f);
                self.moves.clear();
                self.hashes.clear();
                let _ = self.hashes.push(self.pos.hash());
            }
        }
        self.pos = self.pos.make_move(m);
        let _ = self.moves.push(m);
        let _ = self.hashes.push(self.pos.hash());
        self.last_move = Some(m);
        self.clear_engine_display();
        self.clear_selection();
        self.rebuild_selectable();
        self.position_changed = true;
        self.dirty = true;
    }

    pub fn play_suggested_move(&mut self) -> bool {
        if self.is_cpu_turn() || self.is_game_over() { return false; }
        if let Some(m) = self.best_move {
            let list = legal_moves(&self.pos);
            if list.as_slice().contains(&m) {
                self.apply_move(m);
                return true;
            }
        }
        false
    }

    pub fn undo_move(&mut self) {
        if self.moves.is_empty() { return; }
        let one_human_one_ai = self.white_control.is_human() != self.black_control.is_human();
        let plies = if one_human_one_ai && !self.is_cpu_turn() && self.moves.len() >= 2 { 2 } else { 1 };
        for _ in 0..plies { self.moves.pop(); }
        self.pos = self.start_pos.clone();
        self.hashes.clear();
        let _ = self.hashes.push(self.pos.hash());
        self.last_move = None;
        for &m in &self.moves {
            self.pos = self.pos.make_move(m);
            let _ = self.hashes.push(self.pos.hash());
            self.last_move = Some(m);
        }
        self.clear_engine_display();
        self.clear_selection();
        self.rebuild_selectable();
        self.position_changed = true;
        self.dirty = true;
    }

    fn clear_selection(&mut self) {
        self.stage = SelectionStage::PickKind;
        self.selected_sq = None;
        self.legal_dests.clear();
        self.dest_cursor = 0;
        self.pending_promo = None;
    }

    // ==================== PIECE-TYPE QUICK-JUMP ====================

    pub fn focused_kind(&self) -> Option<PieceKind> {
        self.available_kinds.get(self.kind_cursor).copied()
    }

    fn populate_filtered_pieces(&mut self, kind: PieceKind) {
        self.filtered_pieces.clear();
        let list = legal_moves(&self.pos);
        for &m in list.as_slice() {
            let from = m.from();
            if self.pos.kind_at(from) == Some(kind) && !self.filtered_pieces.contains(&from) {
                let _ = self.filtered_pieces.push(from);
            }
        }
        let flipped = self.flipped;
        self.filtered_pieces.sort_unstable_by_key(|&s| {
            let f = s.file();
            let r = s.rank();
            let vis_col = if flipped { 7 - f } else { f };
            let vis_row = if flipped { r } else { 7 - r };
            vis_col * 8 + (7 - vis_row)
        });

        self.piece_cursor = 0;
        if let Some(bm) = self.best_move {
            if let Some(idx) = self.filtered_pieces.iter().position(|&sq| sq == bm.from()) {
                self.piece_cursor = idx;
                return;
            }
        }
        if self.moves.is_empty() && self.custom_start_fen.is_none() {
            let side = self.pos.side_to_move();
            let pref = match (kind, side) {
                (PieceKind::Pawn, Color::White) => Some(Square::from_coords(4, 1)),
                (PieceKind::Pawn, Color::Black) => Some(Square::from_coords(4, 6)),
                (PieceKind::Knight, Color::White) => Some(Square::from_coords(6, 0)),
                (PieceKind::Knight, Color::Black) => Some(Square::from_coords(6, 7)),
                _ => None,
            };
            if let Some(sq) = pref {
                if let Some(idx) = self.filtered_pieces.iter().position(|&s| s == sq) {
                    self.piece_cursor = idx;
                    return;
                }
            }
        }
        if let Some(idx) = self.filtered_pieces.iter().position(|&sq| {
            list.as_slice().iter().any(|m| m.from() == sq && self.pos.piece_at(m.to()).is_some())
        }) {
            self.piece_cursor = idx;
            return;
        }
        if let Some((idx, _)) = self.filtered_pieces.iter().enumerate().min_by_key(|(_, sq)| {
            let df = (sq.file() as i32 * 2 - 7).abs();
            let dr = (sq.rank() as i32 * 2 - 7).abs();
            df + dr
        }) {
            self.piece_cursor = idx;
        }
    }

    fn populate_dests_for(&mut self, from: Square) {
        self.legal_dests.clear();
        let list = legal_moves(&self.pos);
        for &m in list.as_slice() {
            if m.from() == from && !self.legal_dests.contains(&m.to()) {
                let _ = self.legal_dests.push(m.to());
            }
        }
        let best_to = self.best_move.filter(|m| m.from() == from).map(|m| m.to());
        let side = self.pos.side_to_move();
        self.legal_dests.sort_unstable_by_key(|&s| {
            let is_best = if best_to == Some(s) { 0u8 } else { 1u8 };
            let is_cap = if self.pos.piece_at(s).is_some() { 0u8 } else { 1u8 };
            let forward_rank = if side == Color::White { 7 - s.rank() } else { s.rank() };
            let center_dist = ((s.file() as i32 * 2 - 7).abs() + (s.rank() as i32 * 2 - 7).abs()) as u8;
            (is_best, is_cap, forward_rank, center_dist)
        });
        self.dest_cursor = 0;
    }

    fn sync_preview_dests(&mut self) {
        match self.stage {
            SelectionStage::PickKind => {
                if self.filtered_pieces.len() == 1 {
                    let sq = self.filtered_pieces[0];
                    self.populate_dests_for(sq);
                } else {
                    self.legal_dests.clear();
                }
            }
            SelectionStage::PickPiece => {
                if let Some(&sq) = self.filtered_pieces.get(self.piece_cursor) {
                    self.populate_dests_for(sq);
                } else {
                    self.legal_dests.clear();
                }
            }
            SelectionStage::PickDest => {}
        }
    }

    pub fn rebuild_selectable(&mut self) {
        self.available_kinds.clear();
        self.filtered_pieces.clear();
        self.legal_dests.clear();
        self.selected_sq = None;
        self.stage = SelectionStage::PickKind;

        let list = legal_moves(&self.pos);
        for &k in &KIND_ORDER {
            if list.as_slice().iter().any(|m| self.pos.kind_at(m.from()) == Some(k)) {
                let _ = self.available_kinds.push(k);
            }
        }

        self.kind_cursor = 0;
        let mut chosen = false;
        if let Some(bm) = self.best_move {
            if let Some(k) = self.pos.kind_at(bm.from()) {
                if let Some(idx) = self.available_kinds.iter().position(|&ak| ak == k) {
                    self.kind_cursor = idx;
                    chosen = true;
                }
            }
        }
        if !chosen && self.moves.is_empty() && self.custom_start_fen.is_none() {
            if let Some(idx) = self.available_kinds.iter().position(|&ak| ak == PieceKind::Pawn) {
                self.kind_cursor = idx;
                chosen = true;
            }
        }
        if !chosen {
            if let Some(idx) = self.available_kinds.iter().position(|&ak| {
                list.as_slice().iter().any(|m| self.pos.kind_at(m.from()) == Some(ak) && self.pos.piece_at(m.to()).is_some())
            }) {
                self.kind_cursor = idx;
            }
        }

        if let Some(k) = self.focused_kind() {
            self.populate_filtered_pieces(k);
            self.sync_preview_dests();
        }
    }

    pub fn focused_piece_sq(&self) -> Option<Square> {
        self.filtered_pieces.get(self.piece_cursor).copied()
    }

    pub fn focused_piece_label(&self) -> Option<heapless::String<8>> {
        let sq = self.selected_sq.or_else(|| self.focused_piece_sq())?;
        let mut s = heapless::String::new();
        let ch = self.pos.kind_at(sq).map(kind_char).unwrap_or('P');
        let _ = s.push(ch);
        let _ = s.push((b'a' + sq.file()) as char);
        let _ = s.push((b'1' + sq.rank()) as char);
        Some(s)
    }

    pub fn focused_target_move(&self) -> Option<Move> {
        let _from = self.selected_sq?;
        let to = self.legal_dests.get(self.dest_cursor).copied()?;
        self.move_for_dest(to)
    }

    pub fn move_for_dest(&self, to: Square) -> Option<Move> {
        let from = self.selected_sq?;
        let list = legal_moves(&self.pos);
        list.as_slice()
            .iter()
            .copied()
            .find(|m| m.from() == from && m.to() == to && m.promotion_kind() == Some(PieceKind::Queen))
            .or_else(|| list.as_slice().iter().copied().find(|m| m.from() == from && m.to() == to))
    }

    pub fn is_human_nav_active(&self) -> bool {
        self.screen == UiScreen::Game
            && !self.is_cpu_turn()
            && !self.is_game_over()
            && self.current_control() != SideControl::FullAi
    }

    pub fn cursor_sq(&self) -> Option<Square> {
        if !self.is_human_nav_active() { return None; }
        match self.stage {
            SelectionStage::PickKind => {
                if self.filtered_pieces.len() == 1 { Some(self.filtered_pieces[0]) } else { None }
            }
            SelectionStage::PickPiece => self.filtered_pieces.get(self.piece_cursor).copied(),
            SelectionStage::PickDest => self.legal_dests.get(self.dest_cursor).copied(),
        }
    }

    pub fn is_kind_highlight(&self, sq: Square) -> bool {
        self.is_human_nav_active()
            && self.stage == SelectionStage::PickKind
            && self.filtered_pieces.contains(&sq)
    }

    pub fn is_legal_dest(&self, sq: Square) -> bool {
        self.is_human_nav_active() && self.legal_dests.contains(&sq)
    }

    pub fn eval_display(&self) -> Option<heapless::String<12>> {
        let mut s = heapless::String::new();
        if let Some(cp) = self.eval_cp {
            if let Some(m) = mate_in(cp) {
                if m > 0 { let _ = core::fmt::write(&mut s, format_args!("+M{}", m)); }
                else { let _ = core::fmt::write(&mut s, format_args!("-M{}", -m)); }
            } else {
                let white_cp = if self.pos.side_to_move() == Color::White { cp } else { -cp };
                let sign = if white_cp >= 0 { "+" } else { "-" };
                let abs = white_cp.abs();
                let _ = core::fmt::write(&mut s, format_args!("{}{}.{:02}", sign, abs / 100, abs % 100));
            }
            Some(s)
        } else if let Some(pct) = self.tp_win_pct {
            let _ = core::fmt::write(&mut s, format_args!("{}%", pct));
            Some(s)
        } else {
            None
        }
    }

    pub fn status_label(&self) -> &'static str {
        if let Some(msg) = self.status_msg { return msg; }
        match self.game_status_now() {
            GameStatus::Checkmate { winner: Color::White } => "WHITE WINS!",
            GameStatus::Checkmate { winner: Color::Black } => "BLACK WINS!",
            GameStatus::Stalemate => "STALEMATE",
            GameStatus::FiftyMoves => "DRAW 50-MOVE",
            GameStatus::Repetition => "DRAW 3-FOLD",
            GameStatus::InsufficientMaterial => "DRAW MATERIAL",
            GameStatus::Ongoing => {
                if self.pos.in_check() { "CHECK!" }
                else if self.is_both_full_ai() && self.duel_paused { "DUEL PAUSED" }
                else if self.is_cpu_turn() {
                    match self.active_engine_for_turn() {
                        EngineKind::Rust => "AI 1 THINKING",
                        EngineKind::TinyPawn => "AI 2 THINKING",
                        EngineKind::Hybrid => "HYB THINKING",
                    }
                } else { "YOUR MOVE" }
            }
        }
    }

    // ==================== INPUT HANDLERS ====================

    pub fn on_up(&mut self) {
        self.status_msg = None;
        match self.screen {
            UiScreen::Menu => {
                let len = MenuChoice::ALL.len();
                self.menu_idx = if self.menu_idx == 0 { len - 1 } else { self.menu_idx - 1 };
                self.dirty = true;
            }
            UiScreen::SetupMenu => {
                let len = SetupMenuChoice::ALL.len();
                self.setup_menu_idx = if self.setup_menu_idx == 0 { len - 1 } else { self.setup_menu_idx - 1 };
                self.dirty = true;
            }
            UiScreen::Setup => {
                self.setup_cursor = if self.setup_cursor == 0 { 63 } else { self.setup_cursor - 1 };
                self.setup_err = None;
                self.dirty = true;
            }
            UiScreen::Promote(idx) => {
                let next = if idx == 0 { 3 } else { idx - 1 };
                self.screen = UiScreen::Promote(next);
                self.dirty = true;
            }
            UiScreen::Game => {
                if !self.is_human_nav_active() { return; }
                match self.stage {
                    SelectionStage::PickKind => {
                        if !self.available_kinds.is_empty() {
                            let len = self.available_kinds.len();
                            self.kind_cursor = if self.kind_cursor == 0 { len - 1 } else { self.kind_cursor - 1 };
                            if let Some(k) = self.focused_kind() {
                                self.populate_filtered_pieces(k);
                                self.sync_preview_dests();
                            }
                            self.dirty = true;
                        }
                    }
                    SelectionStage::PickPiece => {
                        if !self.filtered_pieces.is_empty() {
                            let len = self.filtered_pieces.len();
                            self.piece_cursor = if self.piece_cursor == 0 { len - 1 } else { self.piece_cursor - 1 };
                            self.sync_preview_dests();
                            self.dirty = true;
                        }
                    }
                    SelectionStage::PickDest => {
                        if !self.legal_dests.is_empty() {
                            let len = self.legal_dests.len();
                            self.dest_cursor = if self.dest_cursor == 0 { len - 1 } else { self.dest_cursor - 1 };
                            self.dirty = true;
                        }
                    }
                }
            }
        }
    }

    pub fn on_down(&mut self) {
        self.status_msg = None;
        match self.screen {
            UiScreen::Menu => {
                self.menu_idx = (self.menu_idx + 1) % MenuChoice::ALL.len();
                self.dirty = true;
            }
            UiScreen::SetupMenu => {
                self.setup_menu_idx = (self.setup_menu_idx + 1) % SetupMenuChoice::ALL.len();
                self.dirty = true;
            }
            UiScreen::Setup => {
                self.setup_cursor = (self.setup_cursor + 1) % 64;
                self.setup_err = None;
                self.dirty = true;
            }
            UiScreen::Promote(idx) => {
                self.screen = UiScreen::Promote((idx + 1) % 4);
                self.dirty = true;
            }
            UiScreen::Game => {
                if !self.is_human_nav_active() { return; }
                match self.stage {
                    SelectionStage::PickKind => {
                        if !self.available_kinds.is_empty() {
                            self.kind_cursor = (self.kind_cursor + 1) % self.available_kinds.len();
                            if let Some(k) = self.focused_kind() {
                                self.populate_filtered_pieces(k);
                                self.sync_preview_dests();
                            }
                            self.dirty = true;
                        }
                    }
                    SelectionStage::PickPiece => {
                        if !self.filtered_pieces.is_empty() {
                            self.piece_cursor = (self.piece_cursor + 1) % self.filtered_pieces.len();
                            self.sync_preview_dests();
                            self.dirty = true;
                        }
                    }
                    SelectionStage::PickDest => {
                        if !self.legal_dests.is_empty() {
                            self.dest_cursor = (self.dest_cursor + 1) % self.legal_dests.len();
                            self.dirty = true;
                        }
                    }
                }
            }
        }
    }

    pub fn on_press(&mut self) {
        self.status_msg = None;
        match self.screen {
            UiScreen::Menu => {
                let item = MenuChoice::ALL[self.menu_idx];
                match item {
                    MenuChoice::WhiteControl => {
                        self.white_control = self.white_control.next();
                        self.duel_paused = false;
                        self.clear_engine_display();
                        self.position_changed = true;
                    }
                    MenuChoice::BlackControl => {
                        self.black_control = self.black_control.next();
                        self.duel_paused = false;
                        self.clear_engine_display();
                        self.position_changed = true;
                    }
                    MenuChoice::WhiteEngine => {
                        self.white_engine = self.white_engine.next();
                        self.clear_engine_display();
                        self.position_changed = true;
                    }
                    MenuChoice::BlackEngine => {
                        self.black_engine = self.black_engine.next();
                        self.clear_engine_display();
                        self.position_changed = true;
                    }
                    MenuChoice::PlayAs => { self.toggle_play_as(); }
                    MenuChoice::PlayHint => {
                        self.screen = UiScreen::Game;
                        if !self.play_suggested_move() {
                            self.status_msg = Some("NO HINT READY");
                        }
                    }
                    MenuChoice::NewGame => { self.reset_game(); }
                    MenuChoice::SetupBoard => { self.enter_setup(); }
                    MenuChoice::Undo => { self.undo_move(); self.screen = UiScreen::Game; }
                    MenuChoice::ThinkTime => { self.time_preset = self.time_preset.next(); }
                    MenuChoice::Difficulty => { self.difficulty = if self.difficulty >= 8 { 1 } else { self.difficulty + 1 }; }
                    MenuChoice::FlipBoard => { self.flipped = !self.flipped; self.rebuild_selectable(); self.needs_full_refresh = true; }
                    MenuChoice::SaveGame => {
                        self.request_save = true;
                        self.status_msg = Some("SAVED!");
                        self.screen = UiScreen::Game;
                    }
                    MenuChoice::Sleep => { self.request_sleep = true; }
                }
                self.dirty = true;
            }
            UiScreen::Setup => { self.setup_cycle_piece(); }
            UiScreen::SetupMenu => {
                let item = SetupMenuChoice::ALL[self.setup_menu_idx];
                match item {
                    SetupMenuChoice::PlayWhite => { let _ = self.try_start_from_setup(Color::White); }
                    SetupMenuChoice::PlayBlack => { let _ = self.try_start_from_setup(Color::Black); }
                    SetupMenuChoice::PresetKqMate => {
                        self.load_setup_from_fen(FEN_KQ_MATE);
                        self.needs_full_refresh = true;
                        self.status_msg = Some("LOADED K+Q MATE");
                        self.screen = UiScreen::Setup;
                    }
                    SetupMenuChoice::PresetKrMate => {
                        self.load_setup_from_fen(FEN_KR_MATE);
                        self.needs_full_refresh = true;
                        self.status_msg = Some("LOADED K+R MATE");
                        self.screen = UiScreen::Setup;
                    }
                    SetupMenuChoice::PresetPawnEndgame => {
                        self.load_setup_from_fen(FEN_PAWN_ENDGAME);
                        self.needs_full_refresh = true;
                        self.status_msg = Some("LOADED PAWN END");
                        self.screen = UiScreen::Setup;
                    }
                    SetupMenuChoice::PresetItalian => {
                        self.load_setup_from_fen(FEN_ITALIAN);
                        self.needs_full_refresh = true;
                        self.status_msg = Some("LOADED ITALIAN");
                        self.screen = UiScreen::Setup;
                    }
                    SetupMenuChoice::PresetBackRank => {
                        self.load_setup_from_fen(FEN_BACK_RANK);
                        self.needs_full_refresh = true;
                        self.status_msg = Some("LOADED TACTIC");
                        self.screen = UiScreen::Setup;
                    }
                    SetupMenuChoice::ClearKingsOnly => {
                        self.load_setup_from_fen(FEN_KINGS_ONLY);
                        self.needs_full_refresh = true;
                        self.status_msg = Some("CLEARED TO K+K");
                        self.screen = UiScreen::Setup;
                    }
                    SetupMenuChoice::ResetStandard => {
                        self.load_setup_from_position(&Position::start());
                        self.needs_full_refresh = true;
                        self.status_msg = Some("STANDARD START");
                        self.screen = UiScreen::Setup;
                    }
                    SetupMenuChoice::Cancel => { self.screen = UiScreen::Game; }
                }
                self.dirty = true;
            }
            UiScreen::Promote(idx) => {
                if let Some((from, to)) = self.pending_promo.take() {
                    let promo_kind = match idx {
                        0 => PieceKind::Queen,
                        1 => PieceKind::Rook,
                        2 => PieceKind::Bishop,
                        _ => PieceKind::Knight,
                    };
                    let list = legal_moves(&self.pos);
                    if let Some(&m) = list.as_slice().iter().find(|m| {
                        m.from() == from && m.to() == to && m.promotion_kind() == Some(promo_kind)
                    }) {
                        self.screen = UiScreen::Game;
                        self.apply_move(m);
                        return;
                    }
                }
                self.screen = UiScreen::Game;
                self.dirty = true;
            }
            UiScreen::Game => {
                if self.is_both_full_ai() && !self.is_game_over() {
                    self.duel_paused = !self.duel_paused;
                    self.position_changed = true;
                    self.status_msg = Some(if self.duel_paused { "DUEL PAUSED" } else { "DUEL RESUMED" });
                    self.dirty = true;
                    return;
                }
                if !self.is_human_nav_active() { return; }
                match self.stage {
                    SelectionStage::PickKind => {
                        if self.filtered_pieces.len() == 1 {
                            let from = self.filtered_pieces[0];
                            self.selected_sq = Some(from);
                            self.populate_dests_for(from);
                            self.stage = SelectionStage::PickDest;
                            self.dirty = true;
                        } else if self.filtered_pieces.len() >= 2 {
                            self.stage = SelectionStage::PickPiece;
                            self.sync_preview_dests();
                            self.dirty = true;
                        }
                    }
                    SelectionStage::PickPiece => {
                        if let Some(&from) = self.filtered_pieces.get(self.piece_cursor) {
                            self.selected_sq = Some(from);
                            self.populate_dests_for(from);
                            self.stage = SelectionStage::PickDest;
                            self.dirty = true;
                        }
                    }
                    SelectionStage::PickDest => {
                        if let (Some(from), Some(&to)) = (self.selected_sq, self.legal_dests.get(self.dest_cursor)) {
                            let list = legal_moves(&self.pos);
                            let matches: Vec<Move, 4> = list
                                .as_slice()
                                .iter()
                                .copied()
                                .filter(|m| m.from() == from && m.to() == to)
                                .collect();
                            if matches.len() > 1 {
                                self.pending_promo = Some((from, to));
                                self.screen = UiScreen::Promote(0);
                                self.dirty = true;
                            } else if let Some(&m) = matches.first() {
                                self.apply_move(m);
                            }
                        }
                    }
                }
            }
        }
    }

    pub fn on_back(&mut self) {
        self.status_msg = None;
        match self.screen {
            UiScreen::Menu | UiScreen::Promote(_) => {
                self.screen = UiScreen::Game;
                self.pending_promo = None;
                self.dirty = true;
            }
            UiScreen::Setup => {
                self.screen = UiScreen::SetupMenu;
                self.dirty = true;
            }
            UiScreen::SetupMenu => {
                self.screen = UiScreen::Setup;
                self.dirty = true;
            }
            UiScreen::Game => {
                match self.stage {
                    SelectionStage::PickDest => {
                        self.selected_sq = None;
                        if self.filtered_pieces.len() >= 2 {
                            self.stage = SelectionStage::PickPiece;
                        } else {
                            self.stage = SelectionStage::PickKind;
                        }
                        self.sync_preview_dests();
                        self.dirty = true;
                    }
                    SelectionStage::PickPiece => {
                        self.stage = SelectionStage::PickKind;
                        self.sync_preview_dests();
                        self.dirty = true;
                    }
                    SelectionStage::PickKind => {
                        if !self.moves.is_empty() && !self.is_cpu_turn() {
                            self.undo_move();
                            self.status_msg = Some("UNDONE!");
                        }
                    }
                }
            }
        }
    }

    pub fn on_menu(&mut self) {
        self.status_msg = None;
        match self.screen {
            UiScreen::Menu => { self.screen = UiScreen::Game; }
            UiScreen::Setup => { self.screen = UiScreen::SetupMenu; }
            UiScreen::SetupMenu => { self.screen = UiScreen::Setup; }
            UiScreen::Game | UiScreen::Promote(_) => { self.screen = UiScreen::Menu; }
        }
        self.dirty = true;
    }
}
