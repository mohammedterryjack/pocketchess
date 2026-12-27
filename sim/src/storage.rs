pub const MAX_SAVED_MOVES: usize = 256;

#[derive(Clone, Copy)]
pub struct SavedState {
    pub white_control: u8,
    pub black_control: u8,
    pub white_engine: u8,
    pub black_engine: u8,
    pub play_as_black: u8,
    pub time_preset: u8,
    pub difficulty: u8,
    pub flipped: u8,
    pub move_count: u16,
    pub moves_raw: [u16; MAX_SAVED_MOVES],
}
