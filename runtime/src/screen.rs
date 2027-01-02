pub(crate) mod vector {
    //! Flat VectorDrawable subset. Validate the whole drawable before painting.
    use super::{Port, W};
    use crate::resources::{Node, Value};

    type Point = [f32; 2];
    #[derive(Debug, PartialEq)]
    pub(crate) struct Vector {
        pub size: Point,
        viewport: Point,
        polygons: Vec<(u32, Vec<Point>)>,
    }

    fn positive(n: f32) -> Option<f32> {
        (0.001..=16384.).contains(&n).then_some(n)
    }
    fn number(s: &mut &str) -> Option<f32> {
        *s = s.trim_start();
        if let Some(rest) = s.strip_prefix(',') {
            *s = rest.trim_start();
        }
        let mut len = usize::from(s.starts_with(['+', '-']));
        let mut dot = false;
        for b in s.bytes().skip(len) {
            if b == b'.' && !dot {
                dot = true;
            } else if !b.is_ascii_digit() {
                break;
            }
            len += 1;
        }
        let value = s[..len].parse::<f32>().ok()?;
        *s = &s[len..];
        Some(value)
    }

    // One contour, absolute/relative lines, implicit repetitions and optional close.
    fn contour(mut s: &str, left: &mut usize) -> Option<Vec<Point>> {
        let mut points = Vec::new();
        let mut cmd = b' ';
        let mut p = [0., 0.];
        loop {
            s = s.trim_start();
            let Some(&b) = s.as_bytes().first() else {
                break;
            };
            if b.is_ascii_alphabetic() {
                cmd = b;
                s = s[1..].trim_start();
                if s.starts_with(',') {
                    return None;
                }
            }
            let op = cmd.to_ascii_uppercase();
            if points.is_empty() != (op == b'M') {
                return None;
            }
            if op == b'Z' && s.trim().is_empty() {
                break;
            }
            let axes = match op {
                b'M' | b'L' => 0..2,
                b'H' => 0..1,
                b'V' => 1..2,
                _ => return None,
            };
            *left = left.checked_sub(1)?;
            for i in axes {
                let n = number(&mut s)?;
                p[i] = if cmd.is_ascii_lowercase() {
                    p[i] + n
                } else {
                    n
                };
                if !(-65536. ..=65536.).contains(&p[i]) {
                    return None;
                }
            }
            points.push(p);
            cmd = match cmd {
                b'M' => b'L',
                b'm' => b'l',
                _ => cmd,
            };
        }
        Some(points)
    }

    impl Vector {
        pub fn parse(root: &Node, density: f32) -> Option<Self> {
            if root.name != "vector"
                || !(1..=64).contains(&root.children.len())
                || root.attrs.keys().any(|k| {
                    !matches!(
                        k.as_str(),
                        "width" | "height" | "viewportWidth" | "viewportHeight" | "name"
                    )
                })
            {
                return None;
            }
            let dim = |key: &str| match root.attrs.get(key)? {
                Value::Dim(n, 1) => positive(n * density),
                Value::Dim(n, 0) => positive(*n),
                _ => None,
            };
            let float = |node: &Node, key: &str| match node.attrs.get(key)? {
                Value::Float(n) => positive(*n),
                _ => None,
            };
            let size = [dim("width")?, dim("height")?];
            let viewport = [
                float(root, "viewportWidth")?,
                float(root, "viewportHeight")?,
            ];
            let mut polygons = Vec::new();
            let mut left = 512usize;
            for path in &root.children {
                if path.name != "path"
                    || !path.children.is_empty()
                    || path.attrs.keys().any(|k| {
                        !matches!(
                            k.as_str(),
                            "name" | "pathData" | "fillColor" | "strokeColor" | "strokeWidth"
                        )
                    })
                {
                    return None;
                }
                let Value::Text(data) = path.attrs.get("pathData")? else {
                    return None;
                };
                let points = contour(data, &mut left)?;
                let (color, polygon) =
                    match (path.attrs.get("fillColor"), path.attrs.get("strokeColor")) {
                        (Some(Value::Color(c)), None) if points.len() >= 3 => (*c, points),
                        // A single butt-capped line is a rectangle in viewport space.
                        (None, Some(Value::Color(c))) => {
                            let &[a, b] = points.as_slice() else {
                                return None;
                            };
                            let half = float(path, "strokeWidth")? * 0.5;
                            let dx = b[0] - a[0];
                            let dy = b[1] - a[1];
                            let len = positive(dx.hypot(dy))?;
                            let offset =
                                |p: Point, k: f32| [p[0] - dy / len * k, p[1] + dx / len * k];
                            (
                                *c,
                                vec![
                                    offset(a, half),
                                    offset(b, half),
                                    offset(b, -half),
                                    offset(a, -half),
                                ],
                            )
                        }
                        _ => return None,
                    };
                if color >> 24 != 0 {
                    polygons.push((color, polygon));
                }
            }
            (!polygons.is_empty()).then_some(Self {
                size,
                viewport,
                polygons,
            })
        }

        pub fn draw(&self, pixels: &mut [u32], port: &Port, rect: [usize; 4]) -> Option<()> {
            let [x, y, w, h] = rect;
            let [l, t, width, height] = port.cut(rect)?;
            if width > W {
                return None;
            }
            let scale = (w as f32 / self.size[0]).min(h as f32 / self.size[1]);
            let axis = |i: usize, n: usize, start: usize| {
                let span = self.size[i] * scale;
                (
                    span / self.viewport[i],
                    (n as f32 - span) * 0.5 - start as f32,
                )
            };
            let (sx, tx) = axis(0, w, l - x);
            let (sy, ty) = axis(1, h, t - y);
            let mut crossings = Vec::new();
            for (color, polygon) in &self.polygons {
                let points: Vec<_> = polygon
                    .iter()
                    .map(|[u, v]| [u * sx + tx, v * sy + ty])
                    .collect();
                let top = points.iter().map(|p| p[1] as usize).min()?;
                let bottom = points
                    .iter()
                    .map(|p| p[1].ceil() as usize)
                    .max()?
                    .min(height);
                for j in top..bottom {
                    let mut coverage = [0f32; W];
                    // Nonzero winding. Integrate horizontal coverage on four subrows.
                    for sample in 0..4 {
                        let row = j as f32 + (sample as f32 + 0.5) * 0.25;
                        crossings.clear();
                        let mut a = *points.last()?;
                        for &b in &points {
                            if (a[1] > row) != (b[1] > row) {
                                let at = a[0] + (b[0] - a[0]) * ((row - a[1]) / (b[1] - a[1]));
                                crossings.push((
                                    at.clamp(0., width as f32),
                                    if b[1] > a[1] { 1 } else { -1 },
                                ));
                            }
                            a = b;
                        }
                        crossings.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
                        let mut winding = 0;
                        let mut start = 0f32;
                        for &(end, step) in &crossings {
                            if winding == 0 {
                                start = end;
                            }
                            winding += step;
                            if winding == 0 {
                                for (i, pixel) in coverage
                                    .iter_mut()
                                    .enumerate()
                                    .take(end.ceil() as usize)
                                    .skip(start as usize)
                                {
                                    *pixel += end.min(i as f32 + 1.) - start.max(i as f32);
                                }
                            }
                        }
                    }
                    let base = (t + j - port.shift[1]) * W + (l - port.shift[0]);
                    for (pixel, c) in pixels
                        .get_mut(base..base + width)?
                        .iter_mut()
                        .zip(coverage.iter())
                    {
                        if *c == 0. {
                            continue;
                        }
                        let alpha = (*c * 0.25 * (color >> 24) as f32).round().min(255.) as u32;
                        *pixel = [0, 8, 16]
                            .into_iter()
                            .map(|k| {
                                (((color >> k & 255) * alpha + (*pixel >> k & 255) * (255 - alpha))
                                    / 255)
                                    << k
                            })
                            .sum();
                    }
                }
            }
            Some(())
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        use std::collections::HashMap;
        fn fixture(data: &str) -> Node {
            Node {
                name: "vector".into(),
                attrs: HashMap::from([
                    ("width".into(), Value::Dim(12., 1)),
                    ("height".into(), Value::Dim(12., 1)),
                    ("viewportWidth".into(), Value::Float(12.)),
                    ("viewportHeight".into(), Value::Float(12.)),
                ]),
                children: vec![Node {
                    name: "path".into(),
                    attrs: HashMap::from([
                        ("pathData".into(), Value::Text(data.into())),
                        ("fillColor".into(), Value::Color(0x80ff0000)),
                    ]),
                    children: vec![],
                }],
            }
        }
        #[test]
        fn rejects_partial_or_excessive_drawables() {
            for data in [
                "M0,0h12v12zM1,1",
                "M0,,0h12v12z",
                "M0,0L5,5 6",
                "M0,0h5v4Q1,2 3,4",
                "M1,1L999999,0 0,1",
            ] {
                assert!(Vector::parse(&fixture(data), 1.).is_none(), "{data}");
            }
            assert!(Vector::parse(&fixture(&format!("M0,0{}", "h1".repeat(512))), 1.).is_none());
            let mut n = fixture("M0,0h12v12z");
            n.children.resize(65, n.children[0].clone());
            assert!(Vector::parse(&n, 1.).is_none());
            n.children.truncate(1);
            n.attrs
                .insert("viewportWidth".into(), Value::Float(f32::NAN));
            assert!(Vector::parse(&n, 1.).is_none());
        }
        #[test]
        fn thin_grid_scales_and_blends_inside_scroll_clip() {
            let mut n = fixture("M0,0h12v12h-12z");
            for data in ["M0,6.000000001h12", "M6,0v12"] {
                n.children.push(Node {
                    name: "path".into(),
                    attrs: HashMap::from([
                        ("pathData".into(), Value::Text(data.into())),
                        ("strokeColor".into(), Value::Color(0xff000000)),
                        ("strokeWidth".into(), Value::Float(0.75)),
                    ]),
                    children: vec![],
                });
            }
            let v = Vector::parse(&n, 2.).unwrap();
            assert_eq!(v.size, [24., 24.]);
            let mut pixels = vec![0xffffff; W * 8];
            let port = Port {
                shift: [2, 3],
                clip: [3, 4, 9, 9],
            };
            v.draw(&mut pixels, &port, [2, 3, 6, 6]).unwrap();
            assert_eq!(pixels[W + 1], 0xff7f7f);
            assert_eq!(pixels[W], 0xffffff);
            assert_eq!(pixels[1], 0xffffff);
            assert_eq!(pixels[W + 6], 0xffffff);
            assert!(pixels[W + 3] < pixels[W + 1]);
            assert!(pixels[3 * W + 1] < pixels[W + 1]);
            assert!(pixels[3 * W + 3] < pixels[3 * W + 1]);
        }
    }
}
use crate::layout::{Port, Scroll, Widget};
use fontdue::{Font, FontSettings};
pub const W: usize = 360;
pub const H: usize = 640;
#[derive(PartialEq)]
struct Place {
    text: String,
    vector: Option<std::sync::Arc<vector::Vector>>,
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
// Layout and paint use the same font advances.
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
fn load_font() -> Option<Font> {
    let path = if cfg!(target_os = "macos") {
        "/System/Library/Fonts/Supplemental/Arial.ttf"
    } else if cfg!(windows) {
        "C:\\Windows\\Fonts\\arial.ttf"
    } else {
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
    };
    Font::from_bytes(
        std::fs::read(path).ok()?,
        FontSettings {
            scale: 26.,
            load_substitutions: false,
            ..FontSettings::default()
        },
    )
    .ok()
}

// Keep advances in em units, not the parsed font or rasterized glyphs.
pub(crate) fn text_advance(c: char, size: f32) -> f32 {
    static WIDTHS: std::sync::OnceLock<Option<std::collections::HashMap<char, f32>>> =
        std::sync::OnceLock::new();
    let widths = WIDTHS.get_or_init(|| {
        let font = load_font()?;
        let mut widths: std::collections::HashMap<_, _> = font
            .chars()
            .keys()
            .map(|&ch| (ch, font.metrics(ch, 1.).advance_width))
            .collect();
        widths.insert('\u{fffd}', font.metrics('\u{fffd}', 1.).advance_width);
        Some(widths)
    });
    match widths {
        Some(map) => map.get(&c).unwrap_or_else(|| &map[&'\u{fffd}']) * size,
        None => size * 0.56,
    }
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
            #[cfg(feature = "heap-profile")]
            crate::heap_phase("before-font");
            let font = load_font()?;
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
                    vector: v.vector.clone(),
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
            if let Some(vector) = &v.vector {
                vector.draw(&mut self.pixels, port, v.rect)?;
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
            vector: None,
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
            vector: None,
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
            vector: None,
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
