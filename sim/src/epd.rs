pub const WIDTH: usize = 250;
pub const HEIGHT: usize = 122;

pub struct Epd {
    pub px: [[bool; WIDTH]; HEIGHT],
    pub partial_refreshes: usize,
    pub full_refreshes: usize,
}

impl Epd {
    pub fn new() -> Self {
        Self {
            px: [[false; WIDTH]; HEIGHT],
            partial_refreshes: 0,
            full_refreshes: 0,
        }
    }

    pub fn clear_fb(&mut self) {
        self.px = [[false; WIDTH]; HEIGHT];
    }

    #[inline(always)]
    pub fn set_pixel(&mut self, x: i32, y: i32, black: bool) {
        if x < 0 || y < 0 || x >= WIDTH as i32 || y >= HEIGHT as i32 {
            return;
        }
        self.px[y as usize][x as usize] = black;
    }

    /// Save as crisp 3x upscaled e-ink PNG (using PPM + python Pillow, or pure PPM converted cleanly).
    pub fn save_ppm(&self, path: &str, scale: usize) {
        use std::io::Write;
        let w = WIDTH * scale;
        let h = HEIGHT * scale;
        let mut f = std::fs::File::create(path).expect("create ppm");
        write!(f, "P6\n{} {}\n255\n", w, h).unwrap();
        // Realistic high-contrast monochrome e-paper palette: paper=#F2F1EA, ink=#141418
        let mut row = Vec::with_capacity(w * 3);
        for y in 0..HEIGHT {
            row.clear();
            for x in 0..WIDTH {
                let rgb: [u8; 3] = if self.px[y][x] { [20, 20, 24] } else { [242, 241, 234] };
                for _ in 0..scale {
                    row.extend_from_slice(&rgb);
                }
            }
            for _ in 0..scale {
                f.write_all(&row).unwrap();
            }
        }
    }
}
