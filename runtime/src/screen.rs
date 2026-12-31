use fontdue::{Font, FontSettings};
pub const W: usize = 360;
pub const H: usize = 640;
pub struct Frame {
    pub pixels: Vec<u32>,
    font: Font,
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
    fn rect(&mut self, [x, y, w, h]: [usize; 4], color: u32) {
        for j in y..y.saturating_add(h).min(H) {
            for i in x..x.saturating_add(w).min(W) {
                self.pixels[j * W + i] = color & 0xffffff
            }
        }
    }
    fn image(&mut self, data: &[u8], [x, y, w, h]: [usize; 4]) -> Option<()> {
        let mut decoder = png::Decoder::new(data);
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().ok()?;
        let n = reader.output_buffer_size();
        if n > 4 * 1024 * 1024 {
            return None;
        }
        let mut buf = vec![0; n];
        let info = reader.next_frame(&mut buf).ok()?;
        let channels = info.color_type.samples();
        for j in y..(y + h).min(H) {
            for i in x..(x + w).min(W) {
                let a = ((j - y) * info.height as usize / h * info.width as usize
                    + (i - x) * info.width as usize / w)
                    * channels;
                let pix = &buf[a..a + channels];
                let rgb = if channels < 3 {
                    [pix[0]; 3]
                } else {
                    [pix[0], pix[1], pix[2]]
                };
                let alpha = if channels % 2 == 0 {
                    pix[channels - 1] as u32
                } else {
                    255
                };
                let dest = &mut self.pixels[j * W + i];
                let mut out = 0;
                for (k, v) in [16, 8, 0].into_iter().zip(rgb) {
                    out |= ((v as u32 * alpha + ((*dest >> k) & 255) * (255 - alpha)) / 255) << k;
                }
                *dest = out;
            }
        }
        Some(())
    }
    fn text(&mut self, s: &str, size: f32, [l, t, w, h]: [usize; 4], c: u32) {
        let y = (t + h / 2) as i32 + (size * 0.35) as i32;
        let width: f32 = s
            .chars()
            .map(|a| self.font.metrics(a, size).advance_width)
            .sum();
        let mut pen = l as f32 + ((w as f32 - width) / 2.).max(0.);
        for a in s.chars() {
            let (g, alpha) = self.font.rasterize(a, size);
            for (i, v) in alpha.into_iter().enumerate() {
                let x = pen.round() as i32 + g.xmin + (i % g.width) as i32;
                let row = y - g.ymin - g.height as i32 + (i / g.width) as i32;
                if (l..(l + w).min(W)).contains(&(x as usize))
                    && (t..(t + h).min(H)).contains(&(row as usize))
                {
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
    pub fn draw(
        &mut self,
        widgets: &[crate::layout::Widget],
        images: &std::collections::HashMap<String, Vec<u8>>,
    ) -> Option<()> {
        self.pixels.fill(0xfafafa);
        for v in widgets {
            let [x, y, w, h] = v.rect;
            if w == 0 || h == 0 || x >= W || y >= H {
                continue;
            }
            let button = v.kind == "Button";
            if let Some(bg) = v.background {
                if bg >> 24 != 0 {
                    self.rect(v.rect, bg)
                }
            } else if button {
                self.rect(v.rect, 0xdbe4f2)
            }
            if v.kind == "EditText" {
                self.rect([x, y + h - 1, w, 1], 0x395474)
            }
            if let Some(path) = &v.src {
                self.image(images.get(path)?, v.rect)?;
            }
            self.text(&v.text, v.size.clamp(1., 128.), v.rect, v.color & 0xffffff);
        }
        Some(())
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
