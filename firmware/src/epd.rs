//! Elecrow CrowPanel 2.13" V1.2 E-Paper Driver (JD79661, 250x122 landscape)
//! Pinout verified from Elecrow V1.2 schematic & EPD_Init.cpp:
//!   PWR=GPIO7 (HIGH), SCK=GPIO12, MOSI=GPIO11, CS=GPIO14, DC=GPIO13, RES=GPIO10, BUSY=GPIO9 (active-low)

use esp_hal::delay::Delay;
use esp_hal::gpio::{Input, Output};
use crate::epd_luts::*;

pub const WIDTH: usize = 250;
pub const HEIGHT: usize = 122;
pub const EPD_H_BYTES: usize = 16; // 128 / 8
pub const FB_SIZE: usize = WIDTH * EPD_H_BYTES; // 4000 bytes
const PARTIALS_BEFORE_FULL: u8 = 5;

pub struct Epd<'a> {
    pwr: Output<'a>,
    sck: Output<'a>,
    mosi: Output<'a>,
    cs: Output<'a>,
    dc: Output<'a>,
    res: Output<'a>,
    busy: Input<'a>,
    delay: Delay,
    pub fb: [u8; FB_SIZE],
    prev_fb: [u8; FB_SIZE],
    partial_count: u8,
    sleeping: bool,
    /// Alternates R22/R23 waveform polarity each refresh (Elecrow V1.2 lut_flag).
    lut_flag: bool,
}

impl<'a> Epd<'a> {
    pub fn new(
        mut pwr: Output<'a>,
        sck: Output<'a>,
        mosi: Output<'a>,
        cs: Output<'a>,
        dc: Output<'a>,
        res: Output<'a>,
        busy: Input<'a>,
    ) -> Self {
        pwr.set_high();
        Self {
            pwr,
            sck,
            mosi,
            cs,
            dc,
            res,
            busy,
            delay: Delay::new(),
            fb: [0x00; FB_SIZE],
            prev_fb: [0x00; FB_SIZE],
            partial_count: 0,
            sleeping: false,
            lut_flag: false,
        }
    }

    #[inline(always)]
    fn write_byte(&mut self, mut dat: u8) {
        self.cs.set_low();
        for _ in 0..8 {
            self.sck.set_low();
            if (dat & 0x80) != 0 {
                self.mosi.set_high();
            } else {
                self.mosi.set_low();
            }
            self.sck.set_high();
            dat <<= 1;
        }
        self.cs.set_high();
    }

    #[inline(always)]
    fn cmd(&mut self, reg: u8) {
        self.dc.set_low();
        self.write_byte(reg);
        self.dc.set_high();
    }

    #[inline(always)]
    fn data(&mut self, val: u8) {
        self.write_byte(val);
    }

    fn wait_busy(&mut self) {
        self.wait_busy_with(|| {});
    }

    fn wait_busy_with<F: FnMut()>(&mut self, mut poll_fn: F) {
        // JD79661 V1.2: BUSY is LOW while busy, HIGH when idle (with 5s safety timeout).
        // Poll input buttons every ~2ms so rapid dial clicks are NEVER dropped during refresh!
        let mut spins = 0u32;
        while self.busy.is_low() {
            self.delay.delay_micros(500);
            spins += 1;
            if (spins & 3) == 0 {
                poll_fn();
            }
            if spins > 10_000 {
                break;
            }
        }
    }

    fn hw_reset(&mut self) {
        self.delay.delay_millis(20);
        self.res.set_high();
        self.delay.delay_millis(10);
        self.res.set_low();
        self.delay.delay_millis(50);
        self.res.set_high();
        self.delay.delay_millis(50);
    }

    pub fn init(&mut self) {
        self.pwr.set_high();
        self.cs.set_high();
        self.sck.set_low();
        self.dc.set_high();
        self.hw_reset();

        self.cmd(0x00);
        self.data(0xF7);
        self.data(0x8A);

        self.cmd(0x01);
        self.data(0x03);
        self.data(0x00);
        self.data(0x3F);
        self.data(0x3F);
        self.data(0x03);

        self.cmd(0x03);
        self.data(0x00);

        self.cmd(0x06);
        self.data(0x27);
        self.data(0x27);
        self.data(0x2F);

        self.cmd(0x30);
        self.data(0x0D);

        self.cmd(0x60);
        self.data(0x22);

        self.cmd(0x82);
        self.data(0x07);

        self.cmd(0xE3);
        self.data(0x88);

        self.cmd(0x41);
        self.data(0x00);

        self.cmd(0x61);
        self.data(0x80); // 128
        self.data(0x00);
        self.data(0xFA); // 250

        self.cmd(0x65);
        self.data(0x00);
        self.data(0x00);
        self.data(0x00);

        self.cmd(0x50);
        self.data(0xB7);

        self.sleeping = false;
        self.lut_flag = false;
    }

    fn write_lut(&mut self, reg: u8, lut: &[u8]) {
        self.cmd(reg);
        for &b in lut {
            self.data(b);
        }
    }

    /// GC waveform. Elecrow V1.2 alternates R22/R23 across 0x22/0x23 on successive
    /// refreshes so pixel drive polarity stays DC-balanced. A fixed mapping leaves residue.
    fn load_lut_gc(&mut self) {
        self.write_lut(0x20, &LUT_R20_GC);
        self.write_lut(0x21, &LUT_R21_GC);
        self.write_lut(0x24, &LUT_R24_GC);
        if !self.lut_flag {
            self.write_lut(0x22, &LUT_R22_GC);
            self.write_lut(0x23, &LUT_R23_GC);
            self.lut_flag = true;
        } else {
            self.write_lut(0x23, &LUT_R22_GC);
            self.write_lut(0x22, &LUT_R23_GC);
            self.lut_flag = false;
        }
    }

    /// DU partial waveform, with the same alternating R22/R23 swap as Elecrow lut_DU().
    fn load_lut_du(&mut self) {
        self.write_lut(0x20, &LUT_R20_DU);
        self.write_lut(0x21, &LUT_R21_DU);
        self.write_lut(0x24, &LUT_R24_DU);
        if !self.lut_flag {
            self.write_lut(0x22, &LUT_R22_DU);
            self.write_lut(0x23, &LUT_R23_DU);
            self.lut_flag = true;
        } else {
            self.write_lut(0x22, &LUT_R23_DU);
            self.write_lut(0x23, &LUT_R22_DU);
            self.lut_flag = false;
        }
    }

    fn trigger_refresh_with<F: FnMut()>(&mut self, poll_fn: F) {
        self.cmd(0x17);
        self.data(0xA5);
        self.wait_busy_with(poll_fn);
    }

    /// Clear framebuffer to white (0x00 in Elecrow V1.2 convention: 1 = BLACK, 0 = WHITE).
    pub fn clear_fb(&mut self) {
        self.fb.fill(0x00);
    }

    /// Draw a single pixel in 250x122 landscape coordinates (USE_HORIZONTIAL = 2).
    #[inline(always)]
    pub fn set_pixel(&mut self, x: i32, y: i32, black: bool) {
        if x < 0 || y < 0 || x >= WIDTH as i32 || y >= HEIGHT as i32 {
            return;
        }
        let xpoint = y as usize;
        let ypoint = x as usize;
        let addr = (xpoint >> 3) + ypoint * EPD_H_BYTES;
        let mask = 0x80u8 >> (xpoint & 7);
        if black {
            self.fb[addr] |= mask;
        } else {
            self.fb[addr] &= !mask;
        }
    }

    /// Full GC refresh (eliminates ghosting).
    pub fn refresh_full(&mut self) {
        if self.sleeping {
            self.init();
        }
        self.cmd(0x50);
        self.data(0xD7);

        self.cmd(0x10);
        for i in 0..FB_SIZE {
            self.data(self.prev_fb[i]);
        }
        self.cmd(0x13);
        for i in 0..FB_SIZE {
            self.data(self.fb[i]);
        }
        self.load_lut_gc();
        self.trigger_refresh_with(|| {});
        self.prev_fb.copy_from_slice(&self.fb);
        self.partial_count = 0;
    }

    /// Fast DU partial refresh (minimal flicker). Automatically performs a full GC refresh
    /// every PARTIALS_BEFORE_FULL updates to prevent ghosting.
    pub fn refresh_partial(&mut self) {
        if self.fb == self.prev_fb {
            return; // Avoid unnecessary screen refreshes!
        }
        if self.partial_count >= PARTIALS_BEFORE_FULL {
            self.refresh_full();
            return;
        }
        if self.sleeping {
            self.init();
        }
        self.cmd(0x50);
        self.data(0xD7);

        self.cmd(0x10);
        for i in 0..FB_SIZE {
            self.data(self.prev_fb[i]);
        }
        self.cmd(0x13);
        for i in 0..FB_SIZE {
            self.data(self.fb[i]);
        }
        self.load_lut_du();
        self.trigger_refresh_with(|| {});
        self.prev_fb.copy_from_slice(&self.fb);
        self.partial_count += 1;
    }

    /// Full GC refresh while continuously polling buttons (zero dropped clicks).
    pub fn refresh_full_with<F: FnMut()>(&mut self, mut poll_fn: F) {
        if self.sleeping {
            self.init();
        }
        self.cmd(0x50);
        self.data(0xD7);
        self.cmd(0x10);
        for i in 0..FB_SIZE {
            self.data(self.prev_fb[i]);
            if (i & 255) == 0 { poll_fn(); }
        }
        self.cmd(0x13);
        for i in 0..FB_SIZE {
            self.data(self.fb[i]);
            if (i & 255) == 0 { poll_fn(); }
        }
        self.load_lut_gc();
        self.trigger_refresh_with(poll_fn);
        self.prev_fb.copy_from_slice(&self.fb);
        self.partial_count = 0;
    }

    /// Fast DU partial refresh while continuously polling buttons (zero dropped clicks).
    pub fn refresh_partial_with<F: FnMut()>(&mut self, mut poll_fn: F) {
        if self.fb == self.prev_fb {
            return;
        }
        if self.partial_count >= PARTIALS_BEFORE_FULL {
            self.refresh_full_with(poll_fn);
            return;
        }
        if self.sleeping {
            self.init();
        }
        self.cmd(0x50);
        self.data(0xD7);
        self.cmd(0x10);
        for i in 0..FB_SIZE {
            self.data(self.prev_fb[i]);
            if (i & 255) == 0 { poll_fn(); }
        }
        self.cmd(0x13);
        for i in 0..FB_SIZE {
            self.data(self.fb[i]);
            if (i & 255) == 0 { poll_fn(); }
        }
        self.load_lut_du();
        self.trigger_refresh_with(poll_fn);
        self.prev_fb.copy_from_slice(&self.fb);
        self.partial_count += 1;
    }

    /// Put JD79661 into deep sleep (retains displayed image with ~0 uA draw).
    pub fn sleep(&mut self) {
        if !self.sleeping {
            self.cmd(0x07);
            self.data(0xA5);
            self.delay.delay_millis(20);
            self.sleeping = true;
        }
    }
}
