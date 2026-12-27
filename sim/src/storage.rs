pub const MAX_SAVED_MOVES: usize = 256;
pub const MAX_FEN_BYTES: usize = 96;
pub const SAVE_MAGIC: u32 = 0x5043_4833; // "PCH3"
pub const RECORD_BYTES: usize = 4 + 16 + MAX_FEN_BYTES + MAX_SAVED_MOVES * 2 + 4; // 632 bytes

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

pub fn encode_saved(state: &SavedState) -> ([u8; RECORD_BYTES], u32) {
    let mut buf = [0u8; RECORD_BYTES];
    buf[0..4].copy_from_slice(&SAVE_MAGIC.to_le_bytes());
    buf[4] = state.white_control;
    buf[5] = state.black_control;
    buf[6] = state.white_engine;
    buf[7] = state.black_engine;
    buf[8] = state.play_as_black;
    buf[9] = state.time_preset;
    buf[10] = state.difficulty;
    buf[11] = state.flipped;
    let clamped_moves = (state.move_count as usize).min(MAX_SAVED_MOVES) as u16;
    buf[12..14].copy_from_slice(&clamped_moves.to_le_bytes());
    let fen_n = (state.start_fen_len as usize).min(MAX_FEN_BYTES);
    buf[14] = fen_n as u8;
    buf[20..20 + fen_n].copy_from_slice(&state.start_fen[..fen_n]);
    let mut pos = 20 + MAX_FEN_BYTES;
    for &m in &state.moves_raw {
        buf[pos..pos + 2].copy_from_slice(&m.to_le_bytes());
        pos += 2;
    }
    let crc = crc32(&buf[..RECORD_BYTES - 4]);
    buf[RECORD_BYTES - 4..].copy_from_slice(&crc.to_le_bytes());
    (buf, crc)
}

pub fn decode_saved(buf: &[u8]) -> Option<SavedState> {
    if buf.len() < RECORD_BYTES {
        return None;
    }
    let magic = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
    if magic != SAVE_MAGIC {
        return None;
    }
    let stored_crc = u32::from_le_bytes([
        buf[RECORD_BYTES - 4],
        buf[RECORD_BYTES - 3],
        buf[RECORD_BYTES - 2],
        buf[RECORD_BYTES - 1],
    ]);
    if crc32(&buf[..RECORD_BYTES - 4]) != stored_crc {
        return None;
    }
    let move_count = u16::from_le_bytes([buf[12], buf[13]]);
    if move_count as usize > MAX_SAVED_MOVES {
        return None;
    }
    let start_fen_len = buf[14];
    if start_fen_len as usize > MAX_FEN_BYTES {
        return None;
    }
    let mut start_fen = [0u8; MAX_FEN_BYTES];
    start_fen.copy_from_slice(&buf[20..20 + MAX_FEN_BYTES]);
    if start_fen_len > 0 && core::str::from_utf8(&start_fen[..start_fen_len as usize]).is_err() {
        return None;
    }
    let mut moves_raw = [0u16; MAX_SAVED_MOVES];
    let mut pos = 20 + MAX_FEN_BYTES;
    for m in &mut moves_raw {
        *m = u16::from_le_bytes([buf[pos], buf[pos + 1]]);
        pos += 2;
    }
    Some(SavedState {
        white_control: buf[4],
        black_control: buf[5],
        white_engine: buf[6],
        black_engine: buf[7],
        play_as_black: buf[8],
        time_preset: buf[9],
        difficulty: buf[10],
        flipped: buf[11],
        start_fen_len,
        start_fen,
        move_count,
        moves_raw,
    })
}

