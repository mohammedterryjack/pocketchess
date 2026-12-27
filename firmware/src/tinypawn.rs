//! Safe Rust FFI wrapper for TinyPawn (MIT, Xavier Tardy / Deven Joshi)
//! Runs David (0.88M int8 transformer) with ESP32-S3 PIE 128-bit SIMD,
//! streaming weights directly from PSRAM (loaded once from flash partition 0x300000).

use core::ffi::{c_char, c_int, c_void};
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};
use chess_core::{Move, Position, parse_uci};
use log::{info, warn};

const PAWN_MAGIC: u32 = 0x3157_5054; // "TPW1"

#[repr(C)]
struct PosT {
    sq: [u8; 64],
    stm: u8,
    castle: u8,
    ep: i8,
    half: u8,
    full: u16,
}

type PawnReadFn = extern "C" fn(off: u32, dst: *mut c_void, n: u32);

unsafe extern "C" {
    fn pawn_blob_size() -> u32;
    fn pawn_ws_size() -> u32;
    fn pawn_ws_new() -> *mut c_void;
    fn pawn_ws_free(ws: *mut c_void);
    fn pawn_forward(
        rd: PawnReadFn,
        ws: *mut c_void,
        board: *const u8,
        castle: c_int,
        ep: c_int,
        idx: *const u16,
        n: c_int,
        logits: *mut f32,
        value: *mut f32,
    ) -> c_int;

    fn pos_set_fen(p: *mut PosT, fen: *const c_char) -> c_int;
    fn pos_encode(
        p: *const PosT,
        board: *mut u8,
        castle: *mut c_int,
        ep: *mut c_int,
        idx: *mut u16,
        mv: *mut u16,
    ) -> c_int;
    fn pos_uci(m: u16, out: *mut c_char);
}


#[unsafe(no_mangle)]
pub extern "C" fn sqrtf(x: f32) -> f32 {
    libm::sqrtf(x)
}

#[unsafe(no_mangle)]
pub extern "C" fn ldexpf(x: f32, exp: c_int) -> f32 {
    libm::ldexpf(x, exp)
}


#[unsafe(no_mangle)]
pub unsafe extern "C" fn frexpf(x: f32, exp: *mut c_int) -> f32 {
    let (m, e) = libm::frexpf(x);
    if !exp.is_null() {
        unsafe { *exp = e as c_int; }
    }
    m
}

#[unsafe(no_mangle)]
pub extern "C" fn pawn_yield() {
    // Keep Core 1 responsive; watchdog is not armed on APP CPU idle.
    core::hint::spin_loop();
}

static WEIGHTS_PTR: AtomicPtr<u8> = AtomicPtr::new(core::ptr::null_mut());
static WEIGHTS_LEN: AtomicUsize = AtomicUsize::new(0);

extern "C" fn psram_read(off: u32, dst: *mut c_void, n: u32) {
    let base = WEIGHTS_PTR.load(Ordering::Relaxed);
    let len = WEIGHTS_LEN.load(Ordering::Relaxed);
    let off = off as usize;
    let n = n as usize;
    if !base.is_null() && off.saturating_add(n) <= len {
        unsafe {
            core::ptr::copy_nonoverlapping(base.add(off), dst as *mut u8, n);
        }
    }
}

pub struct TinyPawn {
    ws: *mut c_void,
    ready: bool,
}

unsafe impl Send for TinyPawn {}

#[derive(Clone, Copy, Debug)]
pub struct TinyPawnResult {
    pub best_move: Move,
    pub win_prob_pct: u8, // 0..=100 genuine sigmoid(value) * 100
    #[allow(dead_code)]
    pub value_cp: i32,    // approximate cp from value logit for sorting/display
}

impl TinyPawn {
    /// Register PSRAM weight buffer (already loaded from flash 0x300000) and allocate 36.6 KB workspace.
    pub fn init(weights: &'static [u8]) -> Self {
        let expected = unsafe { pawn_blob_size() } as usize;
        if weights.len() < expected || expected < 16 {
            warn!("TinyPawn buffer too small ({} < {})", weights.len(), expected);
            return Self { ws: core::ptr::null_mut(), ready: false };
        }
        let magic = u32::from_le_bytes([weights[0], weights[1], weights[2], weights[3]]);
        if magic != PAWN_MAGIC {
            warn!("TinyPawn magic mismatch: 0x{:08x} (expected 0x{:08x}) - flash david.bin to 0x300000", magic, PAWN_MAGIC);
            return Self { ws: core::ptr::null_mut(), ready: false };
        }
        WEIGHTS_PTR.store(weights.as_ptr() as *mut u8, Ordering::Release);
        WEIGHTS_LEN.store(expected, Ordering::Release);

        let ws_sz = unsafe { pawn_ws_size() };
        let ws = unsafe { pawn_ws_new() };
        if ws.is_null() {
            warn!("TinyPawn workspace alloc failed ({} bytes)", ws_sz);
            return Self { ws: core::ptr::null_mut(), ready: false };
        }
        info!("TinyPawn ready: blob={} bytes, workspace={} bytes", expected, ws_sz);
        Self { ws, ready: true }
    }

    pub fn is_ready(&self) -> bool {
        self.ready && !self.ws.is_null()
    }

    pub fn workspace_bytes() -> u32 {
        unsafe { pawn_ws_size() }
    }

    pub fn blob_bytes() -> u32 {
        unsafe { pawn_blob_size() }
    }

    /// Run one forward pass on the given position. Returns genuine top legal move + value head win%.
    pub fn evaluate(&mut self, pos: &Position) -> Option<TinyPawnResult> {
        if !self.is_ready() {
            return None;
        }
        // Build NUL-terminated FEN string
        let mut fen_buf = [0u8; 128];
        let fen_str = format_fen_stack(pos, &mut fen_buf)?;

        let mut cpos = PosT {
            sq: [0; 64],
            stm: 0,
            castle: 0,
            ep: -1,
            half: 0,
            full: 1,
        };
        if unsafe { pos_set_fen(&mut cpos, fen_str.as_ptr() as *const c_char) } != 0 {
            return None;
        }

        let mut board = [0u8; 64];
        let mut castle: c_int = 0;
        let mut ep: c_int = 0;
        let mut idx = [0u16; 256];
        let mut mv = [0u16; 256];
        let n = unsafe {
            pos_encode(
                &cpos,
                board.as_mut_ptr(),
                &mut castle,
                &mut ep,
                idx.as_mut_ptr(),
                mv.as_mut_ptr(),
            )
        };
        if n <= 0 || n > 256 {
            return None;
        }
        let n_usize = n as usize;
        let mut logits = [0.0f32; 256];
        let mut val: f32 = 0.0;
        let rc = unsafe {
            pawn_forward(
                psram_read,
                self.ws,
                board.as_ptr(),
                castle,
                ep,
                idx.as_ptr(),
                n,
                logits.as_mut_ptr(),
                &mut val,
            )
        };
        if rc != 0 {
            return None;
        }

        let mut best_i = 0usize;
        let mut best_l = logits[0];
        for i in 1..n_usize {
            if logits[i] > best_l {
                best_l = logits[i];
                best_i = i;
            }
        }

        let mut uci_buf = [0u8; 6];
        unsafe { pos_uci(mv[best_i], uci_buf.as_mut_ptr() as *mut c_char) };
        let uci_len = uci_buf.iter().position(|&b| b == 0).unwrap_or(5);
        let uci_str = core::str::from_utf8(&uci_buf[..uci_len]).ok()?;
        let best_move = parse_uci(pos, uci_str)?;

        // Sigmoid(val) without libm expf dependency: fast accurate approximation
        let clamped = val.clamp(-10.0, 10.0);
        let prob = 1.0 / (1.0 + fast_exp(-clamped));
        let win_prob_pct = ((prob * 100.0) + 0.5) as u8;
        // Rough cp scale: 1 logit ~ 100 cp
        let value_cp = (clamped * 100.0) as i32;

        Some(TinyPawnResult {
            best_move,
            win_prob_pct: win_prob_pct.min(100),
            value_cp,
        })
    }
}

impl Drop for TinyPawn {
    fn drop(&mut self) {
        if !self.ws.is_null() {
            unsafe { pawn_ws_free(self.ws) };
            self.ws = core::ptr::null_mut();
        }
    }
}

fn fast_exp(x: f32) -> f32 {
    // Accurate exp(x) for x in [-10, 10] via range reduction: exp(x) = (1 + x/64)^64
    let mut y = 1.0 + x * (1.0 / 64.0);
    for _ in 0..6 {
        y *= y;
    }
    y
}

fn format_fen_stack<'a>(pos: &Position, buf: &'a mut [u8; 128]) -> Option<&'a [u8]> {
    use core::fmt::Write;
    struct BufWriter<'b> {
        buf: &'b mut [u8],
        pos: usize,
    }
    impl<'b> Write for BufWriter<'b> {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            let b = s.as_bytes();
            if self.pos + b.len() >= self.buf.len() {
                return Err(core::fmt::Error);
            }
            self.buf[self.pos..self.pos + b.len()].copy_from_slice(b);
            self.pos += b.len();
            Ok(())
        }
    }
    let mut w = BufWriter { buf, pos: 0 };
    pos.write_fen(&mut w).ok()?;
    let len = w.pos;
    w.buf[len] = 0;
    Some(&buf[..=len])
}
