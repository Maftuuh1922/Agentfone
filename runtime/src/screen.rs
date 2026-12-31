use fontdue::{Font, FontSettings};
pub const W: usize = 360;
pub const H: usize = 640;
const BTN: [usize; 4] = [40, 370, 280, 60];
pub struct Frame {
    pub pixels: Vec<u32>,
    font: Font,
}
fn inside([l, t, w, h]: [usize; 4], x: usize, y: usize, r: usize) -> bool {
    if !(l..l + w).contains(&x) || !(t..t + h).contains(&y) {
        return false;
    }
    let dx = x.abs_diff(x.clamp(l + r, l + w - r - 1));
    let dy = y.abs_diff(y.clamp(t + r, t + h - r - 1));
    dx * dx + dy * dy <= r * r
}
impl Frame {
    pub fn new() -> Option<Self> {
        let path = if cfg!(target_os = "macos") {
            "/System/Library/Fonts/Supplemental/Arial.ttf"
        } else {
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
        };
        let font = Font::from_bytes(
            std::fs::read(path).ok()?,
            FontSettings {
                scale: 26.,
                load_substitutions: false,
                ..FontSettings::default()
            },
        )
        .ok()?;
        Some(Self {
            pixels: vec![0; W * H],
            font,
        })
    }
    pub fn hit(&self, x: usize, y: usize) -> bool {
        inside(BTN, x, y, 20)
    }
    fn rect(&mut self, b: [usize; 4], r: usize, color: u32) {
        let [l, t, w, h] = b;
        for y in t..t + h {
            for x in l..l + w {
                if inside(b, x, y, r) {
                    self.pixels[y * W + x] = color
                }
            }
        }
    }
    fn text(&mut self, s: &str, size: f32, y: i32, c: u32) {
        let width: f32 = s
            .chars()
            .map(|a| self.font.metrics(a, size).advance_width)
            .sum();
        let mut pen = (W as f32 - width) / 2.;
        for a in s.chars() {
            let (g, alpha) = self.font.rasterize(a, size);
            for (i, v) in alpha.into_iter().enumerate() {
                let x = pen.round() as i32 + g.xmin + (i % g.width) as i32;
                let row = y - g.ymin - g.height as i32 + (i / g.width) as i32;
                if (0..W as i32).contains(&x) && (0..H as i32).contains(&row) {
                    let p = &mut self.pixels[row as usize * W + x as usize];
                    let a = v as u32;
                    *p = [0u32, 8, 16]
                        .iter()
                        .map(|&k| {
                            ((((c >> k) & 255) * a + ((*p >> k) & 255) * (255 - a)) / 255) << k
                        })
                        .sum();
                }
            }
            pen += g.advance_width;
        }
    }
    pub fn draw(&mut self, status: &str, button: &str) {
        self.pixels.fill(0x102735);
        self.rect([18, 107, 324, 400], 30, 0xf4f7f3);
        self.text("A G E N T F O N E", 13., 62, 0xb0e7d6);
        self.rect([148, 167, 64, 64], 22, 0xc7eddd);
        self.rect([169, 182, 22, 34], 5, 0x14594c);
        self.rect([172, 185, 16, 24], 2, 0xc7eddd);
        self.text(status, 26., 301, 0x102735);
        self.rect(BTN, 20, 0x106253);
        self.text(button, 18., 406, 0xffffff);
        self.text("Activity  /  API 37", 14., 568, 0xb0e7d6);
    }
    pub fn save(&self, path: &str) -> Option<()> {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .ok()?;
        let mut encoder = png::Encoder::new(file, W as u32, H as u32);
        encoder.set_color(png::ColorType::Rgb);
        let mut out = encoder.write_header().ok()?;
        let bytes: Vec<_> = self
            .pixels
            .iter()
            .flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8])
            .collect();
        out.write_image_data(&bytes).ok()?;
        out.finish().ok()
    }
}
#[test]
fn hit_test() {
    assert!(inside(BTN, 180, 400, 20));
    for (x, y) in [(40, 370), (320, 400), (80, 430), (usize::MAX, 0)] {
        assert!(!inside(BTN, x, y, 20))
    }
}
