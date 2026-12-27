use esp_hal::efuse::{self, PSRAM_CAP, PSRAM_CAP_3};
use esp_hal::psram::{FlashFreq, Psram, PsramConfig, PsramMode, SpiRamFreq};
use log::{info, warn};
use static_cell::StaticCell;

static PSRAM: StaticCell<Psram> = StaticCell::new();

pub struct PsramLayout {
    pub tinypawn_buf: &'static mut [u8],
    pub tt_buf: &'static mut [u8],
    #[allow(dead_code)]
    pub total_bytes: usize,
}

/// Initialize 8 MB PSRAM and partition into 1 MB TinyPawn weight buffer + ~7 MB Rust Chess TT.
pub fn init(peripheral: esp_hal::peripherals::PSRAM<'static>) -> Option<PsramLayout> {
    let cap: u8 = efuse::read_field_le(PSRAM_CAP);
    let cap3 = efuse::read_bit(PSRAM_CAP_3);
    if cap == 0 && !cap3 {
        warn!("PSRAM not present in eFuse");
        return None;
    }
    let mode = if cap == 2 && !cap3 {
        PsramMode::QuadSpi
    } else {
        PsramMode::Auto
    };
    let config = PsramConfig {
        mode,
        ram_frequency: SpiRamFreq::Freq80m,
        flash_frequency: FlashFreq::FlashFreq80m,
        ..PsramConfig::default()
    };
    let psram = PSRAM.init(Psram::new(peripheral, config));
    let (start, size) = psram.raw_parts();
    if size < 1024 * 1024 {
        warn!("PSRAM size too small: {} bytes", size);
        return None;
    }
    info!("PSRAM initialized: {} KB at {:p} ({:?}, 80 MHz)", size / 1024, start, mode);
    let full = unsafe { core::slice::from_raw_parts_mut(start, size) };
    let (tp_buf, tt_buf) = full.split_at_mut(1024 * 1024);
    Some(PsramLayout {
        tinypawn_buf: tp_buf,
        tt_buf,
        total_bytes: size,
    })
}
