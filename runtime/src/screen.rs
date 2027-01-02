use crate::layout::{Port, Scroll, Widget};
use fontdue::{Font, FontSettings};
pub const W: usize = 360;
pub const H: usize = 640;
#[derive(PartialEq)]
struct Place {
    text: String,
    port: Port,
    shown: Option<[usize; 4]>,
}
#[derive(Default)]
pub struct Frame {
    pub pixels: Vec<u32>,
    /// Rows [top, bottom) painted since a host window last took them.
    pub damage: Option<[usize; 2]>,
    // Text and place of each widget. Images do not change during a session.
    painted: Option<Vec<Place>>,
    glyphs: std::collections::HashMap<(char, u32), (fontdue::Metrics, Vec<u8>)>,
    font: Option<Box<Font>>,
}
// Borrow UTF-8 lines without changing the text used by the app or hit tests.
// Layout uses estimated advances; paint can use cached glyph metrics.
pub(crate) fn wrapped_lines(text: &str, width: f32, advance: impl Fn(char) -> f32) -> Vec<&str> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut start = 0;
        let mut used = 0.;
        let mut end = 0;
        for word in paragraph.split_inclusive(char::is_whitespace) {
            let ink: f32 = word.trim_end().chars().map(&advance).sum();
            if ink > 0. && used + ink > width && end > start {
                lines.push(paragraph[start..end].trim_end());
                start = end;
                used = 0.;
            }
            for c in word.chars() {
                let step = advance(c);
                if !c.is_whitespace() && used + step > width && end > start {
                    lines.push(&paragraph[start..end]);
                    start = end;
                    used = 0.;
                }
                used += step;
                end += c.len_utf8();
            }
        }
        lines.push(paragraph[start..].trim_end());
    }
    lines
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
            #[cfg(feature = "heap-profile")]
            crate::heap_phase("before-font");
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
            #[cfg(feature = "heap-profile")]
            crate::heap_phase("parsed-font");
        }
        let font = self.font.as_ref()?;
        let drawn = if a != '\u{fffd}' && font.lookup_glyph_index(a) == 0 {
            '\u{fffd}'
        } else {
            a
        };
        self.glyphs.insert(key, font.rasterize(drawn, size));
        Some(())
    }
    fn rect(&mut self, port: &Port, rect: [usize; 4], color: u32) {
        let Some([x, y, w, h]) = port.show(rect) else {
            return;
        };
        for row in self
            .pixels
            .as_chunks_mut::<W>()
            .0
            .iter_mut()
            .skip(y)
            .take(h)
        {
            row[x..x + w].fill(color & 0xffffff);
        }
    }
    fn image(&mut self, port: &Port, data: &[u8], rect: [usize; 4]) -> Option<()> {
        let [x, y, w, h] = rect;
        let [left, top, width, height] = port.cut(rect)?;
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
        for j in top..top + height {
            for i in left..left + width {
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
                let dest = &mut self.pixels[(j - port.shift[1]) * W + i - port.shift[0]];
                let mut out = 0;
                for (k, v) in [16, 8, 0].into_iter().zip(rgb) {
                    out |= ((v as u32 * alpha + ((*dest >> k) & 255) * (255 - alpha)) / 255) << k;
                }
                *dest = out;
            }
        }
        Some(())
    }
    fn text(&mut self, port: &Port, s: &str, size: f32, rect: [usize; 4], c: u32) {
        let [l, t, w, h] = rect;
        let Some([left, top, width, height]) = port.cut(rect) else {
            return;
        };
        let (columns, rows) = (left..left + width, top..top + height);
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
                if columns.contains(&(x as usize)) && rows.contains(&(row as usize)) {
                    let (x, row) = (x as usize - port.shift[0], row as usize - port.shift[1]);
                    let p = &mut self.pixels[row * W + x];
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
        widgets: &[Widget],
        scrolls: &[Scroll],
        images: &std::collections::HashMap<String, Vec<u8>>,
    ) -> Option<()> {
        let grow = |d: &mut [usize; 4], [x, y, w, h]: [usize; 4]| {
            *d = [d[0].min(x), d[1].min(y), d[2].max(x + w), d[3].max(y + h)]
        };
        let places: Vec<_> = widgets
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let port = Port::new(scrolls.iter().filter(|s| s.widgets.contains(&i)));
                Place {
                    text: v.text.clone(),
                    port,
                    shown: port.show(v.rect),
                }
            })
            .collect();
        let mut dirty = [W, H, 0, 0];
        if let Some(previous) = self.painted.as_ref().filter(|v| v.len() == widgets.len()) {
            for (new, old) in places.iter().zip(previous) {
                if new != old {
                    for shown in [new.shown, old.shown].into_iter().flatten() {
                        grow(&mut dirty, shown);
                    }
                }
            }
        } else {
            dirty = [0, 0, W, H]
        }
        let ports: Vec<_> = places
            .iter()
            .map(|place| (place.port, place.shown))
            .collect();
        self.painted = Some(places);
        if dirty[0] >= dirty[2] || dirty[1] >= dirty[3] {
            return Some(());
        }
        // Expand to the full bounds of intersecting widgets before repainting
        // in z-order, including any backgrounds beneath transparent text.
        let intersects = |[x, y, w, h]: [usize; 4], d: [usize; 4]| {
            x < d[2] && y < d[3] && x + w > d[0] && y + h > d[1]
        };
        for _round in 0..16 {
            let before = dirty;
            for shown in ports.iter().filter_map(|(_, shown)| *shown) {
                if intersects(shown, dirty) {
                    grow(&mut dirty, shown);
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
            &Port::new([].iter()),
            [dirty[0], dirty[1], dirty[2] - dirty[0], dirty[3] - dirty[1]],
            0xfafafa,
        );
        for (v, (port, shown)) in widgets.iter().zip(&ports) {
            if !shown.is_some_and(|shown| intersects(shown, dirty)) {
                continue;
            }
            let [x, y, w, h] = v.rect;
            let button = v.kind == "Button";
            if let Some(bg) = v.background {
                if bg >> 24 != 0 {
                    self.rect(port, v.rect, bg)
                }
            } else if button {
                self.rect(port, v.rect, 0xdbe4f2)
            }
            if v.kind == "EditText" {
                self.rect(port, [x, y + h - 1, w, 1], 0x395474)
            }
            let size = v.size.clamp(1., 128.);
            if v.kind == "EditText" && v.text.contains('\n') {
                for (row, line) in v.text.split('\n').enumerate() {
                    if row * 18 >= h {
                        break;
                    }
                    for a in line.chars() {
                        self.ensure_glyph(a, size)?;
                    }
                    self.text(
                        port,
                        line,
                        size,
                        [x, y + row * 18, w, 18.min(h.saturating_sub(row * 18))],
                        v.color & 0xffffff,
                    );
                }
                continue;
            }
            if let Some(path) = &v.src {
                self.image(port, images.get(path)?, v.rect)?;
            }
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
            let step = (size * 1.3).round().max(1.) as usize;
            if v.kind == "TextView" && h >= step * 2 {
                let lines = wrapped_lines(&v.text, w as f32, |a| {
                    self.glyphs[&(a, size.to_bits())].0.advance_width
                });
                let count = lines.len().min(h / step);
                let top = y + (h - count * step) / 2;
                for (row, line) in lines.into_iter().take(count).enumerate() {
                    self.text(
                        port,
                        line,
                        size,
                        [x, top + row * step, w, step],
                        v.color & 0xffffff,
                    );
                }
            } else {
                self.text(port, &v.text, size, v.rect, v.color & 0xffffff);
            }
            // Retain only a small working set, never the full parsed font.
            if self.glyphs.len() > 256
                || self.glyphs.values().map(|(_, v)| v.len()).sum::<usize>() > 256 * 1024
            {
                self.glyphs = Default::default();
            }
        }
        if let Some(font) = self.font.take() {
            drop(font);
            #[cfg(feature = "heap-profile")]
            crate::heap_phase("font-dropped");
            // DejaVu parsing leaves large free spans between cached glyphs.
            // Return whole unused pages only after a parse, not on cache hits.
            #[cfg(all(target_os = "linux", target_env = "gnu"))]
            {
                // SAFETY: glibc trims its own free pages; no caller pointers.
                unsafe { libc::malloc_trim(0) };
                #[cfg(feature = "heap-profile")]
                crate::heap_phase("font-trimmed");
            }
        }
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
    fn wraps_unicode_at_non_default_size() {
        let mut f = Frame::new().unwrap();
        let v = Widget {
            kind: "TextView".into(),
            id: 0,
            rect: [0, 0, 70, 52],
            text: "café café".into(),
            size: 20.,
            color: 0xff000000,
            background: None,
            src: None,
            click: None,
        };
        f.draw(&[v], &[], &Default::default()).unwrap();
        for rows in [0..18, 34..52] {
            assert!(f.pixels[rows.start * W..rows.end * W]
                .iter()
                .any(|&p| p != 0xfafafa));
        }
    }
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
        f.draw(&[v], &[], &Default::default()).unwrap();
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
        f.draw(std::slice::from_ref(&v), &[], &images).unwrap();
        assert!(f.font.is_none());
        assert!(f.glyphs.contains_key(&('9', 32f32.to_bits())));
        assert_eq!(f.damage.take(), Some([0, H]));
        f.draw(std::slice::from_ref(&v), &[], &images).unwrap();
        assert_eq!(f.damage, None);
        v.text = "99".into();
        f.draw(std::slice::from_ref(&v), &[], &images).unwrap();
        assert_eq!(f.damage, Some([5, 65]));
        let mut reference = Frame::new().unwrap();
        reference.draw(&[v], &[], &images).unwrap();
        assert!(f.pixels == reference.pixels);
    }
    #[test]
    fn unchanged_frame_skips_paint_and_releases_font() {
        let mut f = Frame::new().unwrap();
        let images = std::collections::HashMap::new();
        f.draw(&[], &[], &images).unwrap();
        f.pixels[0] = 123;
        f.draw(&[], &[], &images).unwrap();
        assert_eq!(f.pixels[0], 123);
        assert!(f.font.is_none() && f.glyphs.is_empty());
    }
}
