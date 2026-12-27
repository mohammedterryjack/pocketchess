//! PocketChess — Standalone Hybrid E-Ink Chess Computer
//! Target: Elecrow CrowPanel 2.13" V1.2 (ESP32-S3, 8 MB Flash, 8 MB PSRAM, JD79661 250x122 EPD)

#![no_std]
#![no_main]

extern crate alloc;

mod engine_worker;
mod epd;
mod epd_luts;
mod game;
mod gfx;
mod psram;
mod storage;
#[cfg(feature = "selftest")]
mod selftest;
mod tinypawn;

use embassy_executor::Spawner;
use embassy_time::{Duration, Instant, Timer};
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::gpio::{Input, InputConfig, Level, Output, OutputConfig, Pull};
use esp_hal::timer::timg::TimerGroup;
use heapless::Deque;
use log::info;

use crate::engine_worker::{BENCH_REQUEST, cancel_search, submit_job, take_update};
use crate::epd::Epd;
use crate::game::{EngineStatus, GameState};

esp_bootloader_esp_idf::esp_app_desc!();

const IDLE_SLEEP_MS: u64 = 10 * 60 * 1000;
const NAV_COALESCE_MS: u64 = 120;
const NAV_MAX_LATENCY_MS: u64 = 320;

#[derive(Clone, Copy, PartialEq, Eq)]
enum InputEvt {
    Up,
    Down,
    Ok,
    OkLong,
    Menu,
    Back,
}

/// Press-edge debounced button with optional smooth auto-repeat (for UP/DOWN dial).
struct RepeatBtn<'a> {
    pin: Input<'a>,
    stable_low: bool,
    last_raw_low: bool,
    changed_at: u64,
    next_repeat_at: u64,
    allow_repeat: bool,
}

impl<'a> RepeatBtn<'a> {
    fn new(pin: Input<'a>, allow_repeat: bool) -> Self {
        Self {
            pin,
            stable_low: false,
            last_raw_low: false,
            changed_at: 0,
            next_repeat_at: 0,
            allow_repeat,
        }
    }

    fn poll(&mut self, now_ms: u64) -> bool {
        let raw_low = self.pin.is_low();
        if raw_low != self.last_raw_low {
            self.last_raw_low = raw_low;
            self.changed_at = now_ms;
        }
        if raw_low != self.stable_low && now_ms.saturating_sub(self.changed_at) >= 20 {
            self.stable_low = raw_low;
            if raw_low {
                self.next_repeat_at = now_ms + 340; // initial repeat delay
                return true; // fire immediately on press!
            }
        } else if self.allow_repeat && self.stable_low && now_ms >= self.next_repeat_at {
            self.next_repeat_at = now_ms + 170; // smooth repeat while held
            return true;
        }
        false
    }
}

/// Dual-action OK button (short press on release, long press at 650ms hold).
struct OkBtn<'a> {
    pin: Input<'a>,
    was_low: bool,
    pressed_at: u64,
    long_fired: bool,
}

impl<'a> OkBtn<'a> {
    fn new(pin: Input<'a>) -> Self {
        Self { pin, was_low: false, pressed_at: 0, long_fired: false }
    }

    fn poll(&mut self, now_ms: u64) -> Option<InputEvt> {
        let is_low = self.pin.is_low();
        if is_low && !self.was_low {
            self.was_low = true;
            self.pressed_at = now_ms;
            self.long_fired = false;
            return None;
        }
        if is_low && self.was_low && !self.long_fired && now_ms.saturating_sub(self.pressed_at) >= 650 {
            self.long_fired = true;
            return Some(InputEvt::OkLong);
        }
        if !is_low && self.was_low {
            self.was_low = false;
            let held = now_ms.saturating_sub(self.pressed_at);
            if !self.long_fired && held >= 20 {
                return Some(InputEvt::Ok);
            }
        }
        None
    }
}

struct InputBank<'a> {
    up: RepeatBtn<'a>,
    down: RepeatBtn<'a>,
    ok: OkBtn<'a>,
    menu: RepeatBtn<'a>,
    back: RepeatBtn<'a>,
    queue: Deque<InputEvt, 16>,
}

impl<'a> InputBank<'a> {
    fn poll_all(&mut self) {
        let now = Instant::now().as_millis();
        if self.up.poll(now) {
            let _ = self.queue.push_back(InputEvt::Up);
        }
        if self.down.poll(now) {
            let _ = self.queue.push_back(InputEvt::Down);
        }
        if let Some(ev) = self.ok.poll(now) {
            let _ = self.queue.push_back(ev);
        }
        if self.menu.poll(now) {
            let _ = self.queue.push_back(InputEvt::Menu);
        }
        if self.back.poll(now) {
            let _ = self.queue.push_back(InputEvt::Back);
        }
    }
}

#[esp_rtos::main]
async fn main(_spawner: Spawner) -> ! {
    esp_println::logger::init_logger(log::LevelFilter::Info);
    info!("PocketChess booting (ESP32-S3, offline, no Wi-Fi/BT)...");

    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));

    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 64 * 1024);
    esp_alloc::heap_allocator!(size: 96 * 1024);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, peripherals.FROM_CPU_INTR0);

    let psram_layout = psram::init(peripherals.PSRAM);
    storage::init(peripherals.FLASH);

    let (tt_mem, tp_weights) = match psram_layout {
        Some(layout) => {
            let blob_len = tinypawn::TinyPawn::blob_bytes() as usize;
            let loaded = storage::load_tinypawn_to_psram(layout.tinypawn_buf, blob_len);
            let tp_slice: Option<&'static [u8]> = if loaded {
                Some(&layout.tinypawn_buf[..blob_len])
            } else {
                None
            };
            (Some(layout.tt_buf), tp_slice)
        }
        None => (None, None),
    };

    let epd_pwr = Output::new(peripherals.GPIO7, Level::High, OutputConfig::default());
    let epd_sck = Output::new(peripherals.GPIO12, Level::Low, OutputConfig::default());
    let epd_mosi = Output::new(peripherals.GPIO11, Level::Low, OutputConfig::default());
    let epd_cs = Output::new(peripherals.GPIO14, Level::High, OutputConfig::default());
    let epd_dc = Output::new(peripherals.GPIO13, Level::High, OutputConfig::default());
    let epd_res = Output::new(peripherals.GPIO10, Level::High, OutputConfig::default());
    let epd_busy = Input::new(peripherals.GPIO9, InputConfig::default().with_pull(Pull::Up));

    let mut led = Output::new(peripherals.GPIO19, Level::Low, OutputConfig::default());

    let mut inputs = InputBank {
        back: RepeatBtn::new(Input::new(peripherals.GPIO1, InputConfig::default().with_pull(Pull::Up)), false),
        menu: RepeatBtn::new(Input::new(peripherals.GPIO2, InputConfig::default().with_pull(Pull::Up)), false),
        down: RepeatBtn::new(Input::new(peripherals.GPIO4, InputConfig::default().with_pull(Pull::Up)), true),
        ok: OkBtn::new(Input::new(peripherals.GPIO5, InputConfig::default().with_pull(Pull::Up))),
        up: RepeatBtn::new(Input::new(peripherals.GPIO6, InputConfig::default().with_pull(Pull::Up)), true),
        queue: Deque::new(),
    };

    let mut epd = Epd::new(epd_pwr, epd_sck, epd_mosi, epd_cs, epd_dc, epd_res, epd_busy);
    epd.init();
    gfx::render_startup(&mut epd);
    epd.refresh_full();
    info!("Startup screen rendered. Heap free={} bytes, used={} bytes", esp_alloc::HEAP.free(), esp_alloc::HEAP.used());

    engine_worker::start_on_core1(
        peripherals.CPU_CTRL,
        peripherals.FROM_CPU_INTR1,
        tt_mem,
        tp_weights,
    );

    if inputs.menu.pin.is_low() {
        BENCH_REQUEST.store(true, core::sync::atomic::Ordering::Release);
    }

    #[cfg(feature = "selftest")]
    selftest::run().await;

    Timer::after(Duration::from_millis(1200)).await;

    let mut state = GameState::new();
    if let Some(saved) = storage::load_game() {
        state.restore(&saved);
    }

    gfx::render_ui(&mut epd, &state);
    epd.refresh_full_with(|| inputs.poll_all());
    state.dirty = false;

    let mut active_seq: u32 = 0;
    let mut last_ui_refresh_ms: u64 = Instant::now().as_millis();
    let mut last_activity_ms: u64 = last_ui_refresh_ms;
    let mut coalesce_until: Option<u64> = None;
    let mut coalesce_max: Option<u64> = None;
    let mut sleeping = false;
    let mut prev_screen = state.screen;

    info!("PocketChess ready! (Idle auto-sleep: 10 min, zero-drop dial queue active)");

    loop {
        inputs.poll_all();
        let now = Instant::now().as_millis();

        while let Some(ev) = inputs.queue.pop_front() {
            last_activity_ms = now;
            if sleeping {
                sleeping = false;
                epd.init();
                gfx::render_ui(&mut epd, &state);
                epd.refresh_full_with(|| inputs.poll_all());
                state.dirty = false;
                continue;
            }
            match ev {
                InputEvt::Up => {
                    state.on_up();
                    coalesce_until = Some(now + NAV_COALESCE_MS);
                    if coalesce_max.is_none() {
                        coalesce_max = Some(now + NAV_MAX_LATENCY_MS);
                    }
                }
                InputEvt::Down => {
                    state.on_down();
                    coalesce_until = Some(now + NAV_COALESCE_MS);
                    if coalesce_max.is_none() {
                        coalesce_max = Some(now + NAV_MAX_LATENCY_MS);
                    }
                }
                InputEvt::Ok => {
                    state.on_press();
                    coalesce_until = None;
                    coalesce_max = None;
                }
                InputEvt::OkLong => {
                    if state.screen == game::UiScreen::Setup {
                        state.setup_clear_square();
                    } else if state.is_cpu_turn() && !state.is_both_full_ai() {
                        cancel_search();
                        state.status_msg = Some("FORCED MOVE");
                        state.dirty = true;
                    } else if state.play_suggested_move() {
                        state.status_msg = Some("PLAYED HINT");
                        state.dirty = true;
                    }
                    coalesce_until = None;
                    coalesce_max = None;
                }
                InputEvt::Menu => {
                    state.on_menu();
                    coalesce_until = None;
                    coalesce_max = None;
                }
                InputEvt::Back => {
                    state.on_back();
                    coalesce_until = None;
                    coalesce_max = None;
                }
            }
        }

        if state.request_save {
            state.request_save = false;
            let snap = state.to_saved();
            let _ = storage::save_game(&snap);
        }

        if state.request_sleep || (!sleeping && !state.is_cpu_turn() && now.saturating_sub(last_activity_ms) >= IDLE_SLEEP_MS) {
            state.request_sleep = false;
            cancel_search();
            led.set_low();
            let snap = state.to_saved();
            let _ = storage::save_game(&snap);
            state.status_msg = Some("SLEEP (PRESS KEY)");
            gfx::render_ui(&mut epd, &state);
            epd.refresh_full();
            epd.sleep();
            sleeping = true;
            state.dirty = false;
            info!("Entered idle/sleep mode (game saved, EPD in deep sleep)");
        }

        if sleeping {
            Timer::after(Duration::from_millis(50)).await;
            continue;
        }

        if state.position_changed {
            state.position_changed = false;
            let snap = state.to_saved();
            let _ = storage::save_game(&snap);

            if state.is_cpu_turn() {
                state.engine_status = EngineStatus::Thinking;
                led.set_high();
                active_seq = submit_job(
                    state.pos.clone(),
                    &state.hashes,
                    state.active_engine_for_turn(),
                    state.time_preset,
                    state.difficulty,
                    false,
                );
            } else if state.needs_ai_assist() {
                state.engine_status = EngineStatus::Assisting;
                led.set_high();
                active_seq = submit_job(
                    state.pos.clone(),
                    &state.hashes,
                    state.active_engine_for_turn(),
                    state.time_preset,
                    state.difficulty,
                    true,
                );
            } else {
                state.engine_status = EngineStatus::Ready;
                led.set_low();
                cancel_search();
            }
            state.dirty = true;
            coalesce_until = None;
            coalesce_max = None;
        }

        if matches!(state.screen, game::UiScreen::Setup | game::UiScreen::SetupMenu)
            && state.engine_status != EngineStatus::Ready
        {
            cancel_search();
            led.set_low();
            state.engine_status = EngineStatus::Ready;
        }

        if let Some(upd) = take_update() {
            if upd.seq == active_seq {
                let legal_best = upd.best_move != chess_core::Move::NULL
                    && chess_core::legal_moves(&state.pos).as_slice().contains(&upd.best_move);
                if legal_best {
                    state.best_move = Some(upd.best_move);
                }
                if upd.eval_cp.is_some() {
                    state.eval_cp = upd.eval_cp;
                    state.is_tp_only_result = false;
                } else if upd.tp_win_pct.is_some() {
                    state.tp_win_pct = upd.tp_win_pct;
                    state.is_tp_only_result = true;
                }
                state.search_depth = upd.depth;
                state.think_ms = upd.elapsed_ms;

                if upd.finished && !upd.is_ponder && state.is_cpu_turn() {
                    led.set_low();
                    state.engine_status = EngineStatus::Ready;
                    if legal_best {
                        state.apply_move(upd.best_move);
                    }
                    coalesce_until = None;
                    coalesce_max = None;
                } else if upd.finished && upd.is_ponder {
                    led.set_low();
                    state.engine_status = EngineStatus::Ready;
                    if coalesce_until.is_none() {
                        state.dirty = true;
                    }
                } else if now.saturating_sub(last_ui_refresh_ms) >= 900 && coalesce_until.is_none() {
                    state.dirty = true;
                }
            }
        }

        // Flush e-paper partial refresh only once burst-coalescing window expires (or immediately for OK/Menu/Back/AI)
        let ready_to_flush = match (coalesce_until, coalesce_max) {
            (Some(u), Some(m)) => now >= u || now >= m,
            (Some(u), None) => now >= u,
            _ => true,
        };

        if state.dirty && ready_to_flush {
            gfx::render_ui(&mut epd, &state);
            // Full GC refresh on every full-screen layout change so previous pixels
            // cannot linger as residue. Dial flicks within one screen stay partial.
            let screen_changed = state.screen != prev_screen;
            if screen_changed || state.needs_full_refresh {
                epd.refresh_full_with(|| inputs.poll_all());
                state.needs_full_refresh = false;
            } else {
                epd.refresh_partial_with(|| inputs.poll_all());
            }
            prev_screen = state.screen;
            state.dirty = false;
            coalesce_until = None;
            coalesce_max = None;
            last_ui_refresh_ms = Instant::now().as_millis();
        }

        Timer::after(Duration::from_millis(8)).await;
    }
}
