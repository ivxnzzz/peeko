//! Drawing into a plain pixel buffer. All sizes are in design pixels and grow with the screen's scale.
use std::{cell::RefCell, collections::HashMap, sync::OnceLock};
use tiny_skia::*;

pub type Rgb = u32; // 0xRRGGBB

/// A picture with its colors already multiplied by alpha.
#[derive(Clone)]
pub struct Pic {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
    /// How bright the visible part is, 0 to 255
    pub light: f32,
}

impl Pic {
    pub fn new(w: u32, h: u32, data: Vec<u8>) -> Option<Self> {
        if w == 0 || h == 0 || w > 1024 || h > 1024 || data.len() != (w * h * 4) as usize {
            return None;
        }
        let (mut sum, mut seen) = (0.0, 0.0);
        for p in data.chunks_exact(4) {
            sum += grey(p);
            seen += p[3] as f32 / 255.0;
        }
        Some(Self { w, h, data, light: if seen > 0.0 { sum / seen } else { 128.0 } })
    }
}

fn grey(p: &[u8]) -> f32 {
    p[0] as f32 * 0.299 + p[1] as f32 * 0.587 + p[2] as f32 * 0.114
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect4 {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect4 {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

type Glyph = (fontdue::Metrics, Vec<u8>);
thread_local!(static GLYPHS: RefCell<HashMap<(char, u32), Glyph>> = RefCell::default());

fn font() -> &'static fontdue::Font {
    static F: OnceLock<fontdue::Font> = OnceLock::new();
    F.get_or_init(|| {
        let data: &[u8] = include_bytes!("../assets/JetBrainsMono-Regular.ttf");
        fontdue::Font::from_bytes(data, fontdue::FontSettings { scale: 24.0, ..Default::default() }).expect("the font inside Peeko")
    })
}

/// Letters the font does not have become a small dot instead of a box.
fn known(c: char) -> char {
    if font().has_glyph(c) { c } else { '\u{2022}' }
}

/// All letters are equally wide.
pub fn text_width(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * 0.6
}

/// Cuts text to a width and ends it with dots.
pub fn fit(text: &str, size: f32, w: f32) -> String {
    let n = (w / (size * 0.6) + 0.01).floor().max(0.0) as usize;
    if text.chars().count() <= n {
        return text.into();
    }
    let mut s: String = text.chars().take(n.saturating_sub(1)).collect();
    s.truncate(s.trim_end().len());
    if n > 0 {
        s.push('\u{2026}');
    }
    s
}

pub struct Canvas {
    pub pm: Pixmap,
    pub s: f32,
    clip: Option<(i32, i32)>, // top and bottom, in real pixels
    /// Everything drawn next moves this far to the right.
    pub ox: f32,
}

fn paint(c: Rgb, a: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, (a.clamp(0.0, 1.0) * 255.0).round() as u8);
    p.anti_alias = true;
    p
}

fn round_path(r: Rect4, rad: f32) -> Option<Path> {
    let rad = rad.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    let k = rad * 0.5523;
    let (l, t, rt, b) = (r.x, r.y, r.x + r.w, r.y + r.h);
    let mut p = PathBuilder::new();
    p.move_to(l + rad, t);
    p.line_to(rt - rad, t);
    p.cubic_to(rt - rad + k, t, rt, t + rad - k, rt, t + rad);
    p.line_to(rt, b - rad);
    p.cubic_to(rt, b - rad + k, rt - rad + k, b, rt - rad, b);
    p.line_to(l + rad, b);
    p.cubic_to(l + rad - k, b, l, b - rad + k, l, b - rad);
    p.line_to(l, t + rad);
    p.cubic_to(l, t + rad - k, l + rad - k, t, l + rad, t);
    p.close();
    p.finish()
}

impl Canvas {
    pub fn new(w: f32, h: f32, s: f32) -> Option<Self> {
        Some(Self { pm: Pixmap::new((w * s).ceil() as u32, (h * s).ceil() as u32)?, s, clip: None, ox: 0.0 })
    }

    /// Everything drawn next only shows between these two heights.
    pub fn clip(&mut self, between: Option<(f32, f32)>) {
        self.clip = between.map(|(a, b)| ((a * self.s).round() as i32, (b * self.s).round() as i32));
    }

    fn mask(&self) -> Option<Mask> {
        let (a, b) = self.clip?;
        let (w, h) = (self.pm.width(), self.pm.height());
        let mut m = Mask::new(w, h)?;
        let (a, b) = (a.clamp(0, h as i32) as usize, b.clamp(0, h as i32) as usize);
        if a < b {
            m.data_mut()[a * w as usize..b * w as usize].fill(255);
        }
        Some(m)
    }

    pub fn fill(&mut self, r: Rect4, rad: f32, c: Rgb, a: f32) {
        let r = Rect4 { x: r.x + self.ox, ..r };
        let m = self.mask();
        if let Some(p) = round_path(r, rad) {
            self.pm.fill_path(&p, &paint(c, a), FillRule::Winding, Transform::from_scale(self.s, self.s), m.as_ref());
        }
    }

    /// A line one design pixel wide, inside the edge and always sharp.
    pub fn outline(&mut self, r: Rect4, rad: f32, c: Rgb, a: f32) {
        let r = Rect4 { x: r.x + self.ox, ..r };
        let px = self.s.round().max(1.0) / self.s;
        let i = px / 2.0;
        let m = self.mask();
        if let Some(p) = round_path(Rect4::new(r.x + i, r.y + i, r.w - px, r.h - px), rad - i) {
            let st = Stroke { width: px, ..Default::default() };
            self.pm.stroke_path(&p, &paint(c, a), &st, Transform::from_scale(self.s, self.s), m.as_ref());
        }
    }

    /// An empty place for something to be dropped.
    pub fn dashes(&mut self, r: Rect4, rad: f32, c: Rgb) {
        let r = Rect4 { x: r.x + self.ox, ..r };
        let m = self.mask();
        if let Some(p) = round_path(Rect4::new(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0), rad) {
            let st = Stroke { width: 1.0, dash: StrokeDash::new(vec![4.0, 3.0], 0.0), ..Default::default() };
            self.pm.stroke_path(&p, &paint(c, 1.0), &st, Transform::from_scale(self.s, self.s), m.as_ref());
        }
    }

    /// A sharp straight line, across or down.
    pub fn rule(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb) {
        let x = x + self.ox;
        let s = self.s;
        let one = s.round().max(1.0);
        let (x, y) = ((x * s).round(), (y * s).round());
        let (w, h) = (if w > 0.0 { (w * s).round() } else { one }, if h > 0.0 { (h * s).round() } else { one });
        let m = self.mask();
        if let Some(r) = Rect::from_xywh(x, y, w, h) {
            self.pm.fill_rect(r, &paint(c, 1.0), Transform::identity(), m.as_ref());
        }
    }

    /// A line drawing made on a 24 by 24 grid.
    pub fn sign(&mut self, d: &str, x: f32, y: f32, size: f32, c: Rgb) {
        let x = x + self.ox;
        let m = self.mask();
        if let Some(p) = parse(d) {
            let k = size / 24.0 * self.s;
            let st = Stroke { width: 1.5, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
            self.pm.stroke_path(&p, &paint(c, 1.0), &st, Transform::from_row(k, 0.0, 0.0, k, x * self.s, y * self.s), m.as_ref());
        }
    }

    pub fn shape(&mut self, d: &str, x: f32, y: f32, c: Rgb, line: Option<f32>, a: f32) {
        let x = x + self.ox;
        let m = self.mask();
        if let Some(p) = parse(d) {
            let t = Transform::from_row(self.s, 0.0, 0.0, self.s, x * self.s, y * self.s);
            match line {
                Some(w) => {
                    let st = Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
                    self.pm.stroke_path(&p, &paint(c, a), &st, t, m.as_ref());
                }
                None => self.pm.fill_path(&p, &paint(c, a), FillRule::Winding, t, m.as_ref()),
            }
        }
    }

    /// `mid` is the height of the middle of the line. Returns where the text ends.
    pub fn text(&mut self, text: &str, x: f32, mid: f32, size: f32, c: Rgb) -> f32 {
        let end_x = x + text_width(text, size);
        let x = x + self.ox;
        let px = size * self.s;
        let step = px * 0.6;
        let base = (mid * self.s + px * 0.365).round() as i32; // the middle of capitals sits on `mid`
        let (w, h) = (self.pm.width() as i32, self.pm.height() as i32);
        let (top, end) = self.clip.unwrap_or((0, h));
        let (top, end) = (top.max(0), end.min(h));
        let rgb = [(c >> 16) as u8 as u32, (c >> 8) as u8 as u32, c as u8 as u32];
        let data = self.pm.data_mut();
        GLYPHS.with_borrow_mut(|all| {
            if all.len() > 600 {
                all.clear();
            }
            for (i, ch) in text.chars().enumerate() {
                if ch.is_whitespace() || ch.is_control() {
                    continue;
                }
                let ch = known(ch);
                let (m, cover) = all.entry((ch, px.to_bits())).or_insert_with(|| font().rasterize(ch, px));
                let gx = (x * self.s + step * i as f32).round() as i32 + m.xmin;
                let gy = base - m.ymin - m.height as i32;
                for row in 0..m.height as i32 {
                    let yy = gy + row;
                    if yy < top || yy >= end {
                        continue;
                    }
                    for col in 0..m.width as i32 {
                        let xx = gx + col;
                        if xx < 0 || xx >= w {
                            continue;
                        }
                        let a = cover[(row * m.width as i32 + col) as usize] as u32;
                        if a == 0 {
                            continue;
                        }
                        let o = ((yy * w + xx) * 4) as usize;
                        for k in 0..4 {
                            let src = if k < 3 { rgb[k] * a } else { 255 * a };
                            data[o + k] = ((src + data[o + k] as u32 * (255 - a) + 127) / 255) as u8;
                        }
                    }
                }
            }
        });
        end_x
    }

    /// A square picture with round corners.
    pub fn cover(&mut self, pic: &Pic, r: Rect4, rad: f32) {
        let r = Rect4 { x: r.x + self.ox, ..r };
        let Some(src) = PixmapRef::from_bytes(&pic.data, pic.w, pic.h) else { return };
        let Some(mut m) = Mask::new(self.pm.width(), self.pm.height()) else { return };
        let Some(p) = round_path(r, rad) else { return };
        m.fill_path(&p, FillRule::Winding, true, Transform::from_scale(self.s, self.s));
        if let Some((a, b)) = self.clip {
            let w = self.pm.width() as i32;
            for (i, v) in m.data_mut().iter_mut().enumerate() {
                let y = i as i32 / w;
                if y < a || y >= b {
                    *v = 0;
                }
            }
        }
        let k = r.w * self.s / pic.w.min(pic.h) as f32;
        let (dx, dy) = ((r.w * self.s - pic.w as f32 * k) / 2.0, (r.w * self.s - pic.h as f32 * k) / 2.0);
        let t = Transform::from_row(k, 0.0, 0.0, k, (r.x * self.s + dx).round(), (r.y * self.s + dy).round());
        let q = if (k - 1.0).abs() < 0.001 { FilterQuality::Nearest } else { FilterQuality::Bicubic };
        self.pm.draw_pixmap(0, 0, src, &PixmapPaint { quality: q, ..Default::default() }, t, Some(&m));
    }

    /// An app icon. `lit` goes from 0, grey, to 1, its own colors.
    pub fn icon(&mut self, pic: &Pic, x: f32, y: f32, size: f32, lit: f32, dark: bool) {
        let x = x + self.ox;
        let faint = lit < 0.0;
        let lit = lit.clamp(0.0, 1.0);
        // An icon that would vanish against the box when grey is moved towards the middle.
        let gain = match (dark, pic.light) {
            (true, l) if l < 90.0 => (110.0 - l.max(1.0)) * 0.9,
            (false, l) if l > 190.0 => -(l - 150.0) * 0.8,
            _ => 0.0,
        };
        let fade = if faint { 0.25 } else { 0.62 + 0.38 * lit };
        let mut data = pic.data.clone();
        for p in data.chunks_exact_mut(4) {
            let a = p[3] as f32;
            let g = (grey(p) + gain * a / 255.0).clamp(0.0, a);
            for v in &mut p[..3] {
                *v = ((*v as f32 * lit + g * (1.0 - lit)) * fade).round() as u8;
            }
            p[3] = (a * fade).round() as u8;
            let a = p[3];
            p[..3].iter_mut().for_each(|v| *v = (*v).min(a));
        }
        let Some(src) = PixmapRef::from_bytes(&data, pic.w, pic.h) else { return };
        let m = self.mask();
        let want = (size * self.s).round();
        let k = want / pic.w.max(pic.h) as f32;
        let (dx, dy) = ((want - pic.w as f32 * k) / 2.0, (want - pic.h as f32 * k) / 2.0);
        let t = Transform::from_row(k, 0.0, 0.0, k, (x * self.s + dx).round(), (y * self.s + dy).round());
        let q = if (k - 1.0).abs() < 0.001 { FilterQuality::Nearest } else { FilterQuality::Bicubic };
        self.pm.draw_pixmap(0, 0, src, &PixmapPaint { quality: q, ..Default::default() }, t, m.as_ref());
    }
}

/// Reads the small part of SVG paths that our drawings use. Every arc in them is a half circle.
fn parse(d: &str) -> Option<Path> {
    let mut b = PathBuilder::new();
    let mut nums: Vec<f32> = vec![];
    let (mut x, mut y, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let bytes = d.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let cmd = bytes[i];
        if !cmd.is_ascii_alphabetic() {
            i += 1;
            continue;
        }
        i += 1;
        nums.clear();
        while i < bytes.len() && !bytes[i].is_ascii_alphabetic() {
            if matches!(bytes[i], b' ' | b',') {
                i += 1;
                continue;
            }
            let from = i;
            i += 1;
            let mut dot = bytes[from] == b'.';
            while i < bytes.len() && (bytes[i].is_ascii_digit() || (bytes[i] == b'.' && !dot)) {
                dot |= bytes[i] == b'.';
                i += 1;
            }
            nums.push(d[from..i].parse().ok()?);
        }
        let rel = cmd.is_ascii_lowercase();
        match cmd.to_ascii_uppercase() {
            b'Z' => {
                b.close();
                (x, y) = (sx, sy);
            }
            b'M' | b'L' => {
                for (n, p) in nums.chunks_exact(2).enumerate() {
                    (x, y) = if rel { (x + p[0], y + p[1]) } else { (p[0], p[1]) };
                    if cmd.to_ascii_uppercase() == b'M' && n == 0 {
                        b.move_to(x, y);
                        (sx, sy) = (x, y);
                    } else {
                        b.line_to(x, y);
                    }
                }
            }
            b'H' => nums.iter().for_each(|v| {
                x = if rel { x + v } else { *v };
                b.line_to(x, y);
            }),
            b'V' => nums.iter().for_each(|v| {
                y = if rel { y + v } else { *v };
                b.line_to(x, y);
            }),
            b'C' => {
                for p in nums.chunks_exact(6) {
                    let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
                    b.cubic_to(ox + p[0], oy + p[1], ox + p[2], oy + p[3], ox + p[4], oy + p[5]);
                    (x, y) = (ox + p[4], oy + p[5]);
                }
            }
            b'A' => {
                for p in nums.chunks_exact(7) {
                    let (ex, ey) = if rel { (x + p[5], y + p[6]) } else { (p[5], p[6]) };
                    let (cx, cy) = ((x + ex) / 2.0, (y + ey) / 2.0);
                    let (rx, ry) = (x - cx, y - cy); // from the middle to the start
                    let turn = if p[4] != 0.0 { 1.0 } else { -1.0 };
                    let (qx, qy) = (-ry * turn, rx * turn); // a quarter further
                    let k = 0.5523;
                    b.cubic_to(x + qx * k, y + qy * k, cx + qx + rx * k, cy + qy + ry * k, cx + qx, cy + qy);
                    b.cubic_to(cx + qx - rx * k, cy + qy - ry * k, ex + qx * k, ey + qy * k, ex, ey);
                    (x, y) = (ex, ey);
                }
            }
            _ => return None,
        }
    }
    b.finish()
}

/// Line drawings for the list.
pub fn drawing(name: &str) -> &'static str {
    match name {
        "swap" => "M4 8h14l-3.5-3.5M20 16H6l3.5 3.5",
        "theme" => "M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0M12 3.5a8.5 8.5 0 0 1 0 17z",
        "sun" => "M8.25 12a3.75 3.75 0 1 0 7.5 0a3.75 3.75 0 1 0 -7.5 0M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6L7 7M17 17l1.4 1.4M18.4 5.6L17 7M7 17l-1.4 1.4",
        "clock" => "M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0M12 7v5l3.5 2",
        "calendar" => "M4 6h16v13.5H4zM8 3.5V8M16 3.5V8M4 10.5h16M13.5 13.8h3v3h-3z",
        "photos" => "M3.5 4.5h17v15h-17zM3.5 16l5-5l4 4l3-3l5 5M14 8.6a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0 -3 0",
        "hide" => "M4 16v3.5h16V16M12 4v11M7.5 10.5L12 15l4.5-4.5",
        "start" => "M3.5 4.5h17v15h-17zM7 9l3 3l-3 3M12.5 15.5H17",
        "lock" => "M5 10.5h14v10H5zM8 10.5V8a4 4 0 0 1 8 0v2.5M12 14.5v2",
        "calc" => "M5 3.5h14v17H5zM8 7h8M9 12h.01M12 12h.01M15 12h.01M9 16h.01M12 16h.01M15 16h.01",
        "settings" => "M3.5 8h9M18 8h2.5M3.5 16h2.5M11.5 16h9M12.5 8a2.75 2.75 0 1 0 5.5 0a2.75 2.75 0 1 0 -5.5 0M6 16a2.75 2.75 0 1 0 5.5 0a2.75 2.75 0 1 0 -5.5 0",
        "pin" => "M9 3.5h6l-1 6l3.5 4h-11l3.5-4zM12 13.5v7",
        "web" => "M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0M3.5 12h17M12 3.5c-5 5-5 12 0 17c5-5 5-12 0-17z",
        "folder" => "M3.5 18.5v-13h6l2 2.5h9v10.5zM3.5 11.5h17",
        "mail" => "M3.5 5.5h17v13h-17zM3.5 6.5L12 13l8.5 -6.5",
        "sheets" => "M4 4h16v16h-16zM4 9.5h16M9.5 9.5V20M13 13.2h4M13 16.5h4",
        "editor" => "M7.5 7l-5 5l5 5M16.5 7l5 5l-5 5M13.5 5.5l-3 13",
        "git" => "M4.75 6a2.25 2.25 0 1 0 4.5 0a2.25 2.25 0 1 0 -4.5 0M4.75 18a2.25 2.25 0 1 0 4.5 0a2.25 2.25 0 1 0 -4.5 0M7 8.25v7.5M14.75 8.5a2.25 2.25 0 1 0 4.5 0a2.25 2.25 0 1 0 -4.5 0M17 10.75c0 4 -8 1.5 -9.6 5",
        "database" => "M4.5 6c0 -3.6 15 -3.6 15 0c0 3.6 -15 3.6 -15 0zM4.5 6v12c0 3.6 15 3.6 15 0V6M4.5 12c0 3.6 15 3.6 15 0",
        "games" => "M7.5 6.5h9c3.5 0 5 11 2.5 11c-2 0 -2.5 -3.5 -4 -3.5H9c-1.5 0 -2 3.5 -4 3.5c-2.5 0 -1 -11 2.5 -11zM8.5 8.8v3M7 10.3h3M15.6 10.3h.01",
        "chat" => "M3.5 5h17v11.5h-9.5L7 20v-3.5h-3.5zM8 10.75h8",
        "videos" => "M3.5 5h17v14h-17zM10 9v6l5 -3z",
        "capture" => "M3.5 8V4.5h3.5M17 4.5h3.5V8M20.5 16v3.5h-3.5M7 19.5h-3.5V16M8.5 12a3.5 3.5 0 1 0 7 0a3.5 3.5 0 1 0 -7 0",
        "notes" => "M5 3.5h9.5L19 8v12.5h-14zM14.5 3.5V8H19M8.5 12.5h7M8.5 16h4.5",
        "clip" => "M6 5.5h12v15h-12zM9.5 3.5h5v4h-5zM9 12h6M9 15.5h4",
        "bluetooth" => "M7 8l10 8l-5 4V4l5 4l-10 8",
        "music" => "M9 17V5.5l10 -2V15M3.5 17a2.75 2.75 0 1 0 5.5 0a2.75 2.75 0 1 0 -5.5 0M13.5 15a2.75 2.75 0 1 0 5.5 0a2.75 2.75 0 1 0 -5.5 0",
        "cpu" => "M7 7h10v10h-10zM9.5 4v3M14.5 4v3M9.5 17v3M14.5 17v3M4 9.5h3M4 14.5h3M17 9.5h3M17 14.5h3M10.5 10.5h3v3h-3z",
        "memory" => "M3.5 7h17v9h-17zM7 10v3M12 10v3M17 10v3M6 16v2.5M10 16v2.5M14 16v2.5M18 16v2.5",
        "disk" => "M4 5h16v14h-16zM4 14h16M16 16.5h.5",
        "battery" => "M3.5 8h15v8h-15zM21 10.5v3M6 10.5h7v3h-7z",
        "volume" => "M3.5 9.5h4L12 5.5v13l-4.5 -4h-4zM15.5 9c2 1.8 2 4.2 0 6M18.3 6.5c3.4 3.2 3.4 7.8 0 11",
        "wifi" => "M3.5 9.5c5 -4.7 12 -4.7 17 0M6.7 13c3.2 -2.9 7.4 -2.9 10.6 0M10 16.4c1.2 -1 2.8 -1 4 0",
        "help" => "M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0M9.5 10a2.5 2.5 0 0 1 5 0l-2.5 3.2M12 16.3v.4",
        "quit" => "M6 6l12 12M18 6L6 18",
        "coffee" => "M5 9h11v7c0 2.5 -1.5 4 -4 4h-3c-2.5 0 -4 -1.5 -4 -4zM16 10.5h1.5a2.5 2.5 0 0 1 0 5H16M8.5 3.5v2.5M12.5 3.5v2.5",
        "done" => "M5 12.5l4.5 4.5L19 7.5",
        _ => "M5 3.5h9.5L19 8v12.5H5zM14.5 3.5V8H19M8.5 13h7",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drawings_are_readable() {
        for n in ["coffee", "swap", "theme", "sun", "clock", "calendar", "photos", "hide", "start", "lock", "calc", "settings", "pin", "web", "folder", "quit", "mail", "sheets", "editor", "git", "database", "games", "chat", "videos", "capture", "notes", "clip", "bluetooth", "help", "music", "cpu", "memory", "disk", "battery", "volume", "wifi", "done", ""] {
            assert!(parse(drawing(n)).is_some(), "{n}");
        }
    }
    #[test]
    fn cutting() {
        assert_eq!(fit("hello", 10.0, 30.0), "hello");
        assert_eq!(fit("hello world", 10.0, 42.0), "hello\u{2026}");
        assert_eq!(fit("hello", 10.0, 0.0), "");
    }
    #[test]
    fn text_stays_inside() {
        let mut c = Canvas::new(20.0, 10.0, 1.5).unwrap();
        c.text("far too long \u{4e16}\u{754c}", -15.0, 2.0, 13.0, 0xffffff);
        c.text("low", 0.0, 40.0, 13.0, 0xffffff);
    }
}
