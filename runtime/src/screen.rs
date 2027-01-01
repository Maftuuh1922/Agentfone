use fontdue::{Font, FontSettings};
pub const W: usize = 360;
pub const H: usize = 640;
#[derive(Default)]
pub struct Frame {
    pub pixels: Vec<u32>,
    /// Rows [top, bottom) painted since a host window last took them.
    pub damage: Option<[usize; 2]>,
    // Geometry and image resources are immutable for a session.
    painted: Option<Vec<String>>,
    glyphs: std::collections::HashMap<(char, u32), (fontdue::Metrics, Vec<u8>)>,
    font: Option<Box<Font>>,
}
impl Frame {
    pub fn new() -> Option<Self> {
        Some(Self {
            pixels: vec![0; W * H],
            damage: None,
            painted: None,
            glyphs: Default::default(),
            font: None,
        })
    }
    #[cfg(target_os = "macos")]
    pub fn swap_surface(&mut self, other: &mut Self) {
        std::mem::swap(&mut self.pixels, &mut other.pixels);
        std::mem::swap(&mut self.painted, &mut other.painted);
    }
    fn ensure_glyph(&mut self, a: char, size: f32) -> Option<()> {
        let key = (a, size.to_bits());
        if self.glyphs.contains_key(&key) {
            return Some(());
        }
        if self.font.is_none() {
            let path = if cfg!(target_os = "macos") {
                "/System/Library/Fonts/Supplemental/Arial.ttf"
            } else if cfg!(windows) {
                "C:\\Windows\\Fonts\\arial.ttf"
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
            self.font = Some(Box::new(font));
        }
        self.glyphs
            .insert(key, self.font.as_ref()?.rasterize(a, size));
        Some(())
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
            .map(|a| self.glyphs[&(a, size.to_bits())].0.advance_width)
            .sum();
        let mut pen = l as f32 + ((w as f32 - width) / 2.).max(0.);
        for a in s.chars() {
            let (g, alpha) = &self.glyphs[&(a, size.to_bits())];
            for (i, v) in alpha.iter().copied().enumerate() {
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
        let mut dirty = [W, H, 0, 0];
        if let Some(previous) = self.painted.as_ref().filter(|v| v.len() == widgets.len()) {
            for (v, old) in widgets.iter().zip(previous) {
                if &v.text != old {
                    let [x, y, w, h] = v.rect;
                    dirty = [
                        dirty[0].min(x),
                        dirty[1].min(y),
                        dirty[2].max(x.saturating_add(w).min(W)),
                        dirty[3].max(y.saturating_add(h).min(H)),
                    ];
                }
            }
        } else {
            dirty = [0, 0, W, H]
        }
        self.painted = Some(widgets.iter().map(|v| v.text.clone()).collect());
        if dirty[0] >= dirty[2] || dirty[1] >= dirty[3] {
            return Some(());
        }
        // Expand to the full bounds of intersecting widgets before repainting
        // in z-order, including any backgrounds beneath transparent text.
        let intersects = |[x, y, w, h]: [usize; 4], d: [usize; 4]| {
            x < d[2] && y < d[3] && x.saturating_add(w) > d[0] && y.saturating_add(h) > d[1]
        };
        for _round in 0..16 {
            let before = dirty;
            for v in widgets {
                let [x, y, w, h] = v.rect;
                if intersects(v.rect, dirty) {
                    dirty = [
                        dirty[0].min(x),
                        dirty[1].min(y),
                        dirty[2].max(x.saturating_add(w).min(W)),
                        dirty[3].max(y.saturating_add(h).min(H)),
                    ];
                }
            }
            if dirty == before {
                break;
            }
            if _round == 15 {
                dirty = [0, 0, W, H]
            }
        }
        let [top, bottom] = self.damage.unwrap_or([H, 0]);
        self.damage = Some([top.min(dirty[1]), bottom.max(dirty[3])]);
        self.rect(
            [dirty[0], dirty[1], dirty[2] - dirty[0], dirty[3] - dirty[1]],
            0xfafafa,
        );
        for v in widgets {
            if !intersects(v.rect, dirty) {
                continue;
            }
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
            let size = v.size.clamp(1., 128.);
            // Keep printable glyphs at the default input/alert size. Avoid
            // parsing a whole font for each previously unseen key.
            if size == 14. && matches!(v.kind.as_str(), "EditText" | "Button") {
                for c in ' '..='~' {
                    self.ensure_glyph(c, size)?;
                }
            }
            if !v.text.is_empty() && v.text.bytes().all(|b| b.is_ascii_digit()) {
                for digit in '0'..='9' {
                    self.ensure_glyph(digit, size)?;
                }
            }
            if v.text.contains(' ') {
                self.ensure_glyph(' ', size)?;
            }
            for a in v.text.chars() {
                self.ensure_glyph(a, size)?;
            }
            if v.text.contains(' ')
                && v.text.is_ascii()
                && !v.text.contains(['\n', '\t', '\r'])
                && v.kind == "TextView"
                && h >= 54
                && v.text.len() > w / 8
                && size == 14.
            {
                let mut row = 0;
                let mut line = String::new();
                for word in v.text.split_whitespace() {
                    if !line.is_empty() && line.len() + 1 + word.len() > w / 8 {
                        self.text(&line, size, [x, y + row * 18, w, 18], v.color & 0xffffff);
                        row += 1;
                        line.clear();
                    }
                    if row >= h / 18 {
                        break;
                    }
                    if !line.is_empty() {
                        line.push(' ')
                    }
                    line.push_str(word);
                }
                if !line.is_empty() {
                    self.text(&line, size, [x, y + row * 18, w, 18], v.color & 0xffffff);
                }
            } else {
                self.text(&v.text, size, v.rect, v.color & 0xffffff);
            }
            // Retain only a small working set, never the full parsed font.
            if self.glyphs.len() > 256
                || self.glyphs.values().map(|(_, v)| v.len()).sum::<usize>() > 256 * 1024
            {
                self.glyphs = Default::default();
            }
        }
        self.font = None;
        Some(())
    }
    pub fn save(&self, path: &str) -> Option<()> {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .ok()?;
        self.encode(file)
    }
    pub fn encode(&self, out: impl std::io::Write) -> Option<()> {
        let mut encoder = png::Encoder::new(out, W as u32, H as u32);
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
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn small_text_primes_input_before_releasing_font() {
        let mut f = Frame::new().unwrap();
        let v = crate::layout::Widget {
            kind: "EditText".into(),
            id: 1,
            rect: [4, 4, 80, 48],
            text: String::new(),
            size: 14.,
            color: 0,
            background: None,
            src: None,
            click: None,
        };
        f.draw(&[v], &Default::default()).unwrap();
        assert!(f.font.is_none());
        assert!((' '..='~').all(|c| f.glyphs.contains_key(&(c, 14f32.to_bits()))));
    }
    #[test]
    fn numeric_update_reuses_glyphs_and_matches_full_draw() {
        let mut f = Frame::new().unwrap();
        let images = std::collections::HashMap::new();
        let mut v = crate::layout::Widget {
            kind: "TextView".into(),
            id: 1,
            rect: [5, 5, 80, 60],
            text: "0".into(),
            size: 32.,
            color: 0,
            background: None,
            src: None,
            click: None,
        };
        f.draw(std::slice::from_ref(&v), &images).unwrap();
        assert!(f.font.is_none());
        assert!(f.glyphs.contains_key(&('9', 32f32.to_bits())));
        assert_eq!(f.damage.take(), Some([0, H]));
        f.draw(std::slice::from_ref(&v), &images).unwrap();
        assert_eq!(f.damage, None);
        v.text = "99".into();
        f.draw(std::slice::from_ref(&v), &images).unwrap();
        assert_eq!(f.damage, Some([5, 65]));
        let mut reference = Frame::new().unwrap();
        reference.draw(&[v], &images).unwrap();
        assert!(f.pixels == reference.pixels);
    }
    #[test]
    fn unchanged_frame_skips_paint_and_releases_font() {
        let mut f = Frame::new().unwrap();
        let images = std::collections::HashMap::new();
        f.draw(&[], &images).unwrap();
        f.pixels[0] = 123;
        f.draw(&[], &images).unwrap();
        assert_eq!(f.pixels[0], 123);
        assert!(f.font.is_none() && f.glyphs.is_empty());
    }
}
