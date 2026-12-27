pub const WIDTH: usize = 250;
pub const HEIGHT: usize = 122;

pub struct Epd {
    pub fb: [[bool; WIDTH]; HEIGHT],
}

impl Epd {
    pub fn new() -> Self {
        Self { fb: [[false; WIDTH]; HEIGHT] }
    }

    pub fn clear_fb(&mut self) {
        self.fb = [[false; WIDTH]; HEIGHT];
    }

    #[inline(always)]
    pub fn set_pixel(&mut self, x: i32, y: i32, black: bool) {
        if x < 0 || y < 0 || x >= WIDTH as i32 || y >= HEIGHT as i32 {
            return;
        }
        self.fb[y as usize][x as usize] = black;
    }

    pub fn black_pixel_count(&self) -> usize {
        self.fb.iter().flat_map(|r| r.iter()).filter(|&&b| b).count()
    }

    pub fn save_ppm(&self, path: &str, scale: usize) {
        let w = WIDTH * scale;
        let h = HEIGHT * scale;
        let mut out = format!("P6\n{} {}\n255\n", w, h).into_bytes();
        for y in 0..HEIGHT {
            for _ in 0..scale {
                for x in 0..WIDTH {
                    let px = if self.fb[y][x] { [20u8, 22, 24] } else { [244u8, 243, 236] };
                    for _ in 0..scale {
                        out.extend_from_slice(&px);
                    }
                }
            }
        }
        std::fs::write(path, out).expect("write ppm");
    }
}

