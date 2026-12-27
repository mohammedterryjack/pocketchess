//! Core 1 Dedicated Chess Engine Worker (Hybrid: TinyPawn David + ESP32 Rust Chess NNUE)

use core::cell::RefCell;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use chess_core::{Move, Position};
use chess_engine::{Engine, IterationInfo, SearchHooks, SearchLimits, SearchTables, TtEntry, level_limits};
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_time::Instant;
use log::info;
use static_cell::ConstStaticCell;

use crate::game::{EngineKind, TimePreset};
use crate::tinypawn::TinyPawn;

const ENGINE_STACK: usize = 48 * 1024;

static TABLES: ConstStaticCell<SearchTables> = ConstStaticCell::new(SearchTables::new());
static FALLBACK_TT: ConstStaticCell<[TtEntry; 1024]> = ConstStaticCell::new([TtEntry::EMPTY; 1024]);
static CORE1_STACK: ConstStaticCell<esp_hal::system::Stack<ENGINE_STACK>> =
    ConstStaticCell::new(esp_hal::system::Stack::new());

pub static STOP_FLAG: AtomicBool = AtomicBool::new(false);
pub static JOB_SEQ: AtomicU32 = AtomicU32::new(0);
pub static BENCH_REQUEST: AtomicBool = AtomicBool::new(false);

#[derive(Clone)]
pub struct EngineJob {
    pub seq: u32,
    pub pos: Position,
    pub history: heapless::Vec<u64, 257>,
    pub kind: EngineKind,
    pub time_preset: TimePreset,
    pub difficulty: u8,
    pub is_ponder: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct EngineUpdate {
    pub seq: u32,
    pub best_move: Move,
    pub eval_cp: Option<i32>,
    pub tp_win_pct: Option<u8>,
    #[allow(dead_code)]
    pub is_tp_only: bool,
    pub depth: u8,
    #[allow(dead_code)]
    pub nodes: u64,
    pub elapsed_ms: u64,
    pub finished: bool,
    pub is_ponder: bool,
}

static CURRENT_JOB: Mutex<CriticalSectionRawMutex, RefCell<Option<EngineJob>>> =
    Mutex::new(RefCell::new(None));
static LATEST_UPDATE: Mutex<CriticalSectionRawMutex, RefCell<Option<EngineUpdate>>> =
    Mutex::new(RefCell::new(None));

pub fn now_ms() -> u64 {
    Instant::now().as_millis()
}

pub fn submit_job(
    pos: Position,
    history: &[u64],
    kind: EngineKind,
    time_preset: TimePreset,
    difficulty: u8,
    is_ponder: bool,
) -> u32 {
    let seq = JOB_SEQ.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
    STOP_FLAG.store(true, Ordering::Release);
    let mut h = heapless::Vec::new();
    for &x in history.iter().take(257) {
        let _ = h.push(x);
    }
    CURRENT_JOB.lock(|cell| {
        *cell.borrow_mut() = Some(EngineJob {
            seq,
            pos,
            history: h,
            kind,
            time_preset,
            difficulty,
            is_ponder,
        });
    });
    seq
}

pub fn cancel_search() {
    JOB_SEQ.fetch_add(1, Ordering::AcqRel);
    STOP_FLAG.store(true, Ordering::Release);
    CURRENT_JOB.lock(|cell| *cell.borrow_mut() = None);
}

pub fn take_update() -> Option<EngineUpdate> {
    LATEST_UPDATE.lock(|cell| cell.borrow_mut().take())
}

fn publish_update(upd: EngineUpdate) {
    LATEST_UPDATE.lock(|cell| *cell.borrow_mut() = Some(upd));
}

pub fn start_on_core1(
    cpu_control: esp_hal::peripherals::CPU_CTRL<'static>,
    int1: esp_hal::peripherals::FROM_CPU_INTR1<'static>,
    tt_mem: Option<&'static mut [u8]>,
    tp_weights: Option<&'static [u8]>,
) {
    let tt_slice = match tt_mem {
        Some(mem) => init_tt_in_psram(mem),
        None => FALLBACK_TT.take().as_mut_slice(),
    };
    info!(
        "Engine Core 1 starting: TT = {} entries ({} KB)",
        tt_slice.len(),
        (tt_slice.len() * core::mem::size_of::<TtEntry>()) / 1024
    );
    esp_rtos::start_second_core(cpu_control, int1, CORE1_STACK.take(), move || {
        worker_loop(tt_slice, tp_weights)
    });
}

fn init_tt_in_psram(mem: &'static mut [u8]) -> &'static mut [TtEntry] {
    let align = core::mem::align_of::<TtEntry>();
    let offset = mem.as_ptr().align_offset(align);
    let usable = mem.len().saturating_sub(offset);
    let count = usable / core::mem::size_of::<TtEntry>();
    unsafe {
        let ptr = mem.as_mut_ptr().add(offset).cast::<TtEntry>();
        for i in 0..count {
            ptr.add(i).write(TtEntry::EMPTY);
        }
        core::slice::from_raw_parts_mut(ptr, count)
    }
}

struct LiveHooks {
    seq: u32,
    is_ponder: bool,
    start_ms: u64,
}

impl SearchHooks for LiveHooks {
    fn now_ms(&self) -> u64 { now_ms() }
    fn check_interval(&self) -> u64 { 512 }
    fn should_stop(&self) -> bool {
        STOP_FLAG.load(Ordering::Relaxed) || JOB_SEQ.load(Ordering::Relaxed) != self.seq
    }
    fn on_iteration(&mut self, info: &IterationInfo) {
        if let Some(&best) = info.pv().first() {
            if best != Move::NULL {
                publish_update(EngineUpdate {
                    seq: self.seq,
                    best_move: best,
                    eval_cp: Some(info.score),
                    tp_win_pct: None,
                    is_tp_only: false,
                    depth: info.depth,
                    nodes: info.nodes,
                    elapsed_ms: now_ms().saturating_sub(self.start_ms),
                    finished: false,
                    is_ponder: self.is_ponder,
                });
            }
        }
    }
}

fn build_limits(preset: TimePreset, difficulty: u8, is_ponder: bool, seed: u64) -> SearchLimits {
    if is_ponder || preset == TimePreset::Unlimited {
        return SearchLimits {
            move_time_ms: None,
            min_depth: 0,
            hard_time_ms: None,
            max_depth: None,
            max_nodes: None,
            eval_noise: 0,
            noise_seed: seed,
        };
    }
    let mut lim = level_limits(difficulty, seed);
    if let Some(ms) = preset.ms() {
        lim.move_time_ms = Some(ms);
        lim.hard_time_ms = Some(ms + ms / 5 + 50);
    }
    if difficulty == 8 {
        lim.max_depth = None;
        lim.eval_noise = 0;
    }
    lim
}

fn run_on_chip_bench(engine: &mut Engine<'_>, tp: &mut Option<TinyPawn>) {
    info!("=== POCKETCHESS ON-CHIP BENCHMARK START ===");
    let pos = Position::start();
    struct BenchHooks;
    impl SearchHooks for BenchHooks {
        fn now_ms(&self) -> u64 { now_ms() }
        fn check_interval(&self) -> u64 { 512 }
    }
    let t0 = now_ms();
    let res = engine.search(
        &pos,
        &[],
        &SearchLimits {
            move_time_ms: Some(3_000),
            min_depth: 1,
            hard_time_ms: Some(3_200),
            max_depth: None,
            max_nodes: None,
            eval_noise: 0,
            noise_seed: 1,
        },
        &mut BenchHooks,
    );
    let dt = (now_ms() - t0).max(1);
    let nps = (res.nodes * 1000) / dt;
    info!(
        "BENCH RUST_NNUE: depth={} nodes={} time_ms={} nps={} score_cp={} best={}",
        res.depth, res.nodes, dt, nps, res.score,
        chess_core::to_san(&pos, res.best_move).as_str()
    );

    if let Some(tp_eng) = tp.as_mut() {
        if tp_eng.is_ready() {
            let t1 = now_ms();
            if let Some(r) = tp_eng.evaluate(&pos) {
                let tp_dt = now_ms() - t1;
                info!(
                    "BENCH TINYPAWN_DAVID: time_ms={} win_pct={}% best={} ws_bytes={} blob_bytes={}",
                    tp_dt, r.win_prob_pct,
                    chess_core::to_san(&pos, r.best_move).as_str(),
                    TinyPawn::workspace_bytes(),
                    TinyPawn::blob_bytes()
                );
            }
        }
    }
    info!("=== POCKETCHESS ON-CHIP BENCHMARK END ===");
}

fn worker_loop(tt: &'static mut [TtEntry], tp_weights: Option<&'static [u8]>) -> ! {
    let tables = TABLES.take();
    let mut engine = Engine::new(tables, tt);
    let mut tp = tp_weights.map(TinyPawn::init);

    let mut last_seq = 0u32;
    loop {
        if BENCH_REQUEST.swap(false, Ordering::AcqRel) {
            run_on_chip_bench(&mut engine, &mut tp);
        }

        let job_opt = CURRENT_JOB.lock(|cell| {
            let b = cell.borrow();
            match b.as_ref() {
                Some(j) if j.seq != last_seq => Some(j.clone()),
                _ => None,
            }
        });

        let Some(job) = job_opt else {
            let delay = esp_hal::delay::Delay::new();
            delay.delay_millis(10);
            continue;
        };

        last_seq = job.seq;
        STOP_FLAG.store(false, Ordering::Release);
        let t0 = now_ms();

        let mut tp_best: Option<Move> = None;
        if matches!(job.kind, EngineKind::TinyPawn | EngineKind::Hybrid) {
            if let Some(tp_eng) = tp.as_mut() {
                if tp_eng.is_ready() && JOB_SEQ.load(Ordering::Relaxed) == job.seq {
                    if let Some(r) = tp_eng.evaluate(&job.pos) {
                        let elapsed = now_ms().saturating_sub(t0);
                        tp_best = Some(r.best_move);
                        let done = job.kind == EngineKind::TinyPawn;
                        publish_update(EngineUpdate {
                            seq: job.seq,
                            best_move: r.best_move,
                            eval_cp: None,
                            tp_win_pct: Some(r.win_prob_pct),
                            is_tp_only: true,
                            depth: 0,
                            nodes: 1,
                            elapsed_ms: elapsed,
                            finished: done,
                            is_ponder: job.is_ponder,
                        });
                        if done {
                            continue;
                        }
                    }
                }
            }
        }

        if JOB_SEQ.load(Ordering::Relaxed) != job.seq {
            continue;
        }
        let limits = build_limits(job.time_preset, job.difficulty, job.is_ponder, t0);
        let mut hooks = LiveHooks {
            seq: job.seq,
            is_ponder: job.is_ponder,
            start_ms: t0,
        };
        let res = engine.search(&job.pos, &job.history, &limits, &mut hooks);
        let best = if res.best_move != Move::NULL {
            res.best_move
        } else {
            tp_best.unwrap_or(Move::NULL)
        };
        if JOB_SEQ.load(Ordering::Relaxed) == job.seq && best != Move::NULL {
            publish_update(EngineUpdate {
                seq: job.seq,
                best_move: best,
                eval_cp: Some(res.score),
                tp_win_pct: None,
                is_tp_only: false,
                depth: res.depth,
                nodes: res.nodes,
                elapsed_ms: now_ms().saturating_sub(t0),
                finished: !job.is_ponder && job.time_preset != TimePreset::Unlimited,
                is_ponder: job.is_ponder,
            });
        }
    }
}
