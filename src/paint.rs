//! Lienzo Direct2D/DirectWrite. Las coordenadas son las lógicas de cada módulo.
use crate::brand;
use eframe::egui;
use std::{collections::HashMap, collections::VecDeque, ffi::c_void};
use windows::{
    core::{w, Interface, Result},
    Win32::{
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D11::ID3D11Device,
            DirectWrite::*,
            Dxgi::{Common::*, IDXGIDevice, IDXGISurface},
        },
    },
};
use windows_numerics::{Matrix3x2, Vector2};

pub type Col = [f32; 4];
pub const fn white(a: f32) -> Col {
    [1.0, 1.0, 1.0, a]
}
pub const AMBER: Col = [1.0, 0.74, 0.25, 1.0];
pub const RED: Col = [1.0, 0.36, 0.33, 1.0];
pub fn fade(c: Col, a: f32) -> Col {
    [c[0], c[1], c[2], c[3] * a]
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum W {
    Reg,
    Med,
    Bold,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Al {
    L,
    C,
    R,
}

/// JetBrains Mono es de ancho fijo: 0.6 em por carácter.
pub fn width(s: &str, size: f32) -> f32 {
    s.chars().count() as f32 * size * 0.6
}
pub fn fit(s: &str, size: f32, max: f32) -> String {
    let n = (max / (size * 0.6) + 0.01).floor().max(1.0) as usize;
    if s.chars().count() <= n {
        s.to_owned()
    } else {
        s.chars().take(n.saturating_sub(1)).collect::<String>().trim_end().to_owned() + "…"
    }
}
/// Parte un texto en renglones sin cortar palabras; el último lleva "…" si no cabe.
pub fn wrap(s: &str, size: f32, max: f32, lines: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut words = s.split_whitespace().peekable();
    while words.peek().is_some() && out.len() < lines {
        if out.len() + 1 == lines {
            let rest: Vec<_> = words.by_ref().collect();
            out.push(fit(&rest.join(" "), size, max));
            break;
        }
        let mut line = String::new();
        while let Some(w) = words.peek() {
            let t = if line.is_empty() { (*w).to_string() } else { format!("{line} {w}") };
            if !line.is_empty() && width(&t, size) > max {
                break;
            }
            line = t;
            words.next();
        }
        out.push(fit(&line, size, max));
    }
    out
}

struct D2 {
    factory: ID2D1Factory1,
    dc: ID2D1DeviceContext,
    dw: IDWriteFactory5,
    fonts: IDWriteFontCollection1,
    _loader: IDWriteInMemoryFontFileLoader,
    formats: HashMap<(u32, W, Al), IDWriteTextFormat>,
    brush: ID2D1SolidColorBrush,
    round: ID2D1StrokeStyle1,
    logos: HashMap<&'static str, Option<(ID2D1Bitmap1, f32, f32)>>,
}
/// Destino egui, para los mismos módulos dentro de una ventana normal.
struct Eg {
    p: egui::Painter,
    org: egui::Pos2,
    s: f32,
    logos: HashMap<&'static str, Option<(egui::TextureHandle, f32, f32)>>,
}
impl Eg {
    fn at(&self, x: f32, y: f32) -> egui::Pos2 {
        self.org + egui::vec2(x, y) * self.s
    }
    fn rc(&self, x: f32, y: f32, w: f32, h: f32) -> egui::Rect {
        egui::Rect::from_min_size(self.at(x, y), egui::vec2(w, h) * self.s)
    }
}
enum Back {
    D2(Box<D2>),
    Eg(Eg),
}
pub struct Gfx {
    back: Back,
    smooth: HashMap<(u64, &'static str), f32>,
    scope: u64,
    dt: f32,
    pub alpha: f32,
    pub shadow: f32,
    pub moving: bool,
}

static FONTS: [&[u8]; 3] = [
    include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"),
];

impl Gfx {
    pub fn new(dev: &ID3D11Device) -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2 = factory.CreateDevice(&dev.cast::<IDXGIDevice>()?)?;
            let dc = d2.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            dc.SetUnitMode(D2D1_UNIT_MODE_PIXELS);
            let dw: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
            let loader = dw.CreateInMemoryFontFileLoader()?;
            dw.RegisterFontFileLoader(&loader)?;
            let b = dw.CreateFontSetBuilder()?;
            for f in FONTS {
                let file = loader.CreateInMemoryFontFileReference(&dw, f.as_ptr() as *const c_void, f.len() as u32, None)?;
                b.AddFontFile(&file)?;
            }
            let fonts = dw.CreateFontCollectionFromFontSet(&b.CreateFontSet()?)?;
            let brush = dc.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
            let round = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES1 { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1.0, ..Default::default() },
                None,
            )?;
            Ok(Self::with(Back::D2(Box::new(D2 { factory, dc, dw, fonts, _loader: loader, formats: HashMap::new(), brush, round, logos: HashMap::new() }))))
        }
    }
    fn with(back: Back) -> Self {
        Self { back, smooth: HashMap::new(), scope: 0, dt: 0.016, alpha: 1.0, shadow: 0.0, moving: false }
    }
    pub fn egui(p: egui::Painter) -> Self {
        Self::with(Back::Eg(Eg { p, org: egui::Pos2::ZERO, s: 1.0, logos: HashMap::new() }))
    }
    pub fn begin_egui(&mut self, p: egui::Painter, dt: f32) {
        self.dt = dt;
        self.moving = false;
        if let Back::Eg(e) = &mut self.back {
            e.p = p;
        }
    }
    fn d2(&self) -> &D2 {
        match &self.back {
            Back::D2(d) => d,
            Back::Eg(_) => unreachable!("Direct2D call on the egui backend"),
        }
    }
    fn eg(&self) -> Option<&Eg> {
        match &self.back {
            Back::Eg(e) => Some(e),
            _ => None,
        }
    }
    fn c32(&self, c: Col) -> egui::Color32 {
        let u = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        egui::Color32::from_rgba_unmultiplied(u(c[0]), u(c[1]), u(c[2]), u(c[3] * self.alpha))
    }
    pub fn target(&self, s: &IDXGISurface) -> Result<ID2D1Bitmap1> {
        let p = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        unsafe { self.d2().dc.CreateBitmapFromDxgiSurface(s, Some(&p)) }
    }
    pub fn begin(&mut self, t: &ID2D1Bitmap1, dt: f32) {
        self.dt = dt;
        self.moving = false;
        unsafe {
            self.d2().dc.SetTarget(t);
            self.d2().dc.BeginDraw();
        }
    }
    pub fn end(&mut self) -> Result<()> {
        unsafe {
            self.d2().dc.SetTransform(&Matrix3x2::identity());
            let r = self.d2().dc.EndDraw(None, None);
            self.d2().dc.SetTarget(None);
            r
        }
    }
    /// Origen y escala del módulo que sigue.
    pub fn place(&mut self, scope: u64, x: f32, y: f32, s: f32, alpha: f32) {
        self.scope = scope;
        self.alpha = alpha;
        if let Back::Eg(e) = &mut self.back {
            (e.org, e.s) = (egui::pos2(x, y), s);
            return;
        }
        unsafe { self.d2().dc.SetTransform(&Matrix3x2 { M11: s, M12: 0.0, M21: 0.0, M22: s, M31: x, M32: y }) };
    }
    fn ink(&self, c: Col) -> &ID2D1SolidColorBrush {
        unsafe { self.d2().brush.SetColor(&D2D1_COLOR_F { r: c[0], g: c[1], b: c[2], a: (c[3] * self.alpha).clamp(0.0, 1.0) }) };
        &self.d2().brush
    }
    fn format(&mut self, size: f32, w: W, a: Al) -> Option<IDWriteTextFormat> {
        let key = ((size * 10.0) as u32, w, a);
        let Back::D2(d) = &mut self.back else { return None };
        if let Some(f) = d.formats.get(&key) {
            return Some(f.clone());
        }
        let wt = match w {
            W::Reg => DWRITE_FONT_WEIGHT_NORMAL,
            W::Med => DWRITE_FONT_WEIGHT_MEDIUM,
            W::Bold => DWRITE_FONT_WEIGHT_BOLD,
        };
        unsafe {
            let f = d.dw.CreateTextFormat(w!("JetBrains Mono"), &d.fonts, wt, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-US")).ok()?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP).ok()?;
            f.SetTextAlignment(match a {
                Al::L => DWRITE_TEXT_ALIGNMENT_LEADING,
                Al::C => DWRITE_TEXT_ALIGNMENT_CENTER,
                Al::R => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })
            .ok()?;
            d.formats.insert(key, f.clone());
            Some(f)
        }
    }
    /// Texto sobre línea base. Regresa el ancho.
    pub fn text(&mut self, x: f32, base: f32, s: &str, size: f32, w: W, a: Al, c: Col) -> f32 {
        if let Some(e) = self.eg() {
            let fam = match w {
                W::Reg => egui::FontFamily::Proportional,
                W::Med => egui::FontFamily::Name("m".into()),
                W::Bold => egui::FontFamily::Name("b".into()),
            };
            let al = match a { Al::L => egui::Align2::LEFT_TOP, Al::C => egui::Align2::CENTER_TOP, Al::R => egui::Align2::RIGHT_TOP };
            // Tamaños en medios puntos: así no se llena la memoria de letras al cambiar la escala.
            let px = (size * e.s * 2.0).round() / 2.0;
            let mut p = e.at(x, base);
            p.y -= px * 1.02;
            e.p.text(p, al, s, egui::FontId::new(px, fam), self.c32(c));
            return width(s, size);
        }
        let Some(f) = self.format(size, w, a) else { return 0.0 };
        let u: Vec<u16> = s.encode_utf16().collect();
        let top = base - size * 1.02;
        let (l, r) = match a {
            Al::L => (x, x + 4000.0),
            Al::C => (x - 2000.0, x + 2000.0),
            Al::R => (x - 4000.0, x),
        };
        let rc = |d: f32| D2D_RECT_F { left: l, top: top + d, right: r, bottom: top + d + size * 1.4 };
        unsafe {
            if self.shadow > 0.02 {
                for d in [0.8, 1.8] {
                    let b = self.ink([0.0, 0.0, 0.0, 0.55 * self.shadow * c[3]]);
                    self.d2().dc.DrawText(&u, &f, &rc(d), b, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                }
            }
            self.d2().dc.DrawText(&u, &f, &rc(0.0), self.ink(c), D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
        }
        width(s, size)
    }
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Col) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = r.min(w / 2.0).min(h / 2.0);
        if let Some(e) = self.eg() {
            let q = e.rc(x, y, w, h);
            let k = r * e.s;
            if k > 0.5 && q.height() < 14.0 {
                // CornerRadius es entero; en barras finas se nota, así que va como línea redondeada.
                let t = q.height();
                let c = self.c32(c);
                if q.width() <= t {
                    e.p.circle_filled(q.center(), t / 2.0, c);
                } else {
                    e.p.rect_filled(q, egui::CornerRadius::same((t / 2.0).ceil() as u8), c);
                }
            } else {
                e.p.rect_filled(q, k, self.c32(c));
            }
            return;
        }
        let rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }, radiusX: r, radiusY: r };
        unsafe { self.d2().dc.FillRoundedRectangle(&rr, self.ink(c)) }
    }
    pub fn frame(&self, x: f32, y: f32, w: f32, h: f32, r: f32, t: f32, c: Col) {
        if let Some(e) = self.eg() {
            e.p.rect_stroke(e.rc(x, y, w, h), r * e.s, egui::Stroke::new(t * e.s, self.c32(c)), egui::StrokeKind::Middle);
            return;
        }
        let rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }, radiusX: r, radiusY: r };
        unsafe { self.d2().dc.DrawRoundedRectangle(&rr, self.ink(c), t, None) }
    }
    pub fn bar(&self, x: f32, y: f32, w: f32, h: f32, v: f32, c: Col) {
        self.rect(x, y, w, h, h / 2.0, white(0.16));
        let v = v.clamp(0.0, 1.0);
        if v > 0.004 {
            self.rect(x, y, (w * v).max(h), h, h / 2.0, c);
        }
    }
    pub fn line(&self, x0: f32, y0: f32, x1: f32, y1: f32, t: f32, c: Col) {
        if let Some(e) = self.eg() {
            let (a, b, w, c) = (e.at(x0, y0), e.at(x1, y1), t * e.s, self.c32(c));
            e.p.line_segment([a, b], egui::Stroke::new(w, c));
            if w > 1.6 && c.a() == 255 {
                e.p.circle_filled(a, w / 2.0, c);
                e.p.circle_filled(b, w / 2.0, c);
            }
            return;
        }
        unsafe { self.d2().dc.DrawLine(Vector2 { X: x0, Y: y0 }, Vector2 { X: x1, Y: y1 }, self.ink(c), t, &self.d2().round) }
    }
    pub fn dot(&self, x: f32, y: f32, r: f32, c: Col) {
        if let Some(e) = self.eg() {
            e.p.circle_filled(e.at(x, y), r * e.s, self.c32(c));
            return;
        }
        unsafe { self.d2().dc.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: r, radiusY: r }, self.ink(c)) }
    }
    pub fn ring(&self, x: f32, y: f32, r: f32, t: f32, c: Col) {
        if let Some(e) = self.eg() {
            e.p.circle_stroke(e.at(x, y), r * e.s, egui::Stroke::new(t * e.s, self.c32(c)));
            return;
        }
        unsafe { self.d2().dc.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: r, radiusY: r }, self.ink(c), t, None) }
    }
    pub fn poly(&self, pts: &[(f32, f32)], t: f32, c: Col, fill: Option<Col>) {
        if pts.len() < 2 {
            return;
        }
        if let Some(e) = self.eg() {
            let v: Vec<_> = pts.iter().map(|p| e.at(p.0, p.1)).collect();
            if let Some(f) = fill {
                e.p.add(egui::Shape::convex_polygon(v.clone(), self.c32(f), egui::Stroke::NONE));
            }
            if t > 0.0 {
                let (w, k) = (t * e.s, self.c32(c));
                let (a, b) = (v[0], v[v.len() - 1]);
                e.p.add(if fill.is_some() { egui::Shape::closed_line(v, egui::Stroke::new(w, k)) } else { egui::Shape::line(v, egui::Stroke::new(w, k)) });
                if fill.is_none() && w > 2.0 && k.a() == 255 {
                    e.p.circle_filled(a, w / 2.0, k);
                    e.p.circle_filled(b, w / 2.0, k);
                }
            }
            return;
        }
        let build = || -> Result<ID2D1PathGeometry1> {
            unsafe {
                let g = self.d2().factory.CreatePathGeometry()?;
                let s = g.Open()?;
                s.BeginFigure(Vector2 { X: pts[0].0, Y: pts[0].1 }, if fill.is_some() { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
                let v: Vec<Vector2> = pts[1..].iter().map(|p| Vector2 { X: p.0, Y: p.1 }).collect();
                s.AddLines(&v);
                s.EndFigure(if fill.is_some() { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
                s.Close()?;
                Ok(g)
            }
        };
        if let Ok(g) = build() {
            unsafe {
                if let Some(f) = fill {
                    self.d2().dc.FillGeometry(&g, self.ink(f), None);
                }
                if t > 0.0 {
                    self.d2().dc.DrawGeometry(&g, self.ink(c), t, &self.d2().round);
                }
            }
        }
    }
    /// Ángulos en grados; 0 es arriba y crece con el reloj.
    pub fn arc(&self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, t: f32, c: Col) {
        let n = (((a1 - a0).abs() / 3.0).ceil() as usize).max(2);
        let pts: Vec<_> = (0..=n)
            .map(|i| {
                let a = (a0 + (a1 - a0) * i as f32 / n as f32 - 90.0).to_radians();
                (cx + r * a.cos(), cy + r * a.sin())
            })
            .collect();
        self.poly(&pts, t, c, None);
    }
    pub fn spark(&self, x: f32, y: f32, w: f32, h: f32, q: &VecDeque<f32>, floor: Option<f32>, c: Col) {
        if q.len() < 2 {
            return;
        }
        let (mut lo, mut hi) = q.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        if let Some(f) = floor {
            lo = lo.min(f);
        }
        if hi - lo < 1e-3 {
            hi = lo + 1.0;
        }
        let m = (q.len() - 1) as f32;
        let step = (q.len() / (w as usize).max(1)).max(1);
        let pts: Vec<_> = q.iter().enumerate().filter(|(i, _)| i % step == 0 || *i == q.len() - 1).map(|(i, v)| (x + w * i as f32 / m, y + h - h * (v - lo) / (hi - lo))).collect();
        self.poly(&pts, 1.6, c, None);
        let e = pts[pts.len() - 1];
        self.dot(e.0, e.1, 2.6, c);
    }
    /// Suaviza agujas y barras entre cuadros de 20 Hz. Los números no pasan por aquí.
    pub fn ease(&mut self, key: &'static str, to: f32) -> f32 {
        let to = if to.is_finite() { to } else { 0.0 };
        let v = self.smooth.entry((self.scope, key)).or_insert(to);
        let k = 1.0 - (-self.dt * 12.0).exp();
        *v += (to - *v) * k;
        if (to - *v).abs() < 0.0005 {
            *v = to;
        } else {
            self.moving = true;
        }
        *v
    }
    pub fn ease_angle(&mut self, key: &'static str, to: f32) -> f32 {
        let cur = *self.smooth.get(&(self.scope, key)).unwrap_or(&to);
        let d = (to - cur + 540.0).rem_euclid(360.0) - 180.0;
        self.ease(key, cur + d)
    }
    pub fn logo(&mut self, b: &'static brand::Brand, x: f32, y: f32, w: f32, h: f32, reveal: f32, c: Col) {
        let tint = self.c32(c);
        if let Back::Eg(e) = &mut self.back {
            let t = e.logos.entry(b.id).or_insert_with(|| {
                let m = brand::logo_mask(b, 720)?;
                let img = egui::ColorImage::new([m.w as usize, m.h as usize], m.bgra.chunks_exact(4).map(|p| egui::Color32::from_rgba_premultiplied(p[0], p[1], p[2], p[3])).collect());
                Some((e.p.ctx().load_texture(b.id, img, egui::TextureOptions::LINEAR), m.w as f32, m.h as f32))
            });
            let Some((t, bw, bh)) = t else { return };
            let k = (w / *bw).min(h / *bh);
            let id = t.id();
            let (dw, dh, r) = (*bw * k, *bh * k, reveal.clamp(0.0, 1.0));
            let q = e.rc(x + (w - dw) / 2.0, y + (h - dh) / 2.0, dw * r, dh);
            e.p.image(id, q, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(r, 1.0)), tint);
            return;
        }
        let Back::D2(d) = &mut self.back else { return };
        if !d.logos.contains_key(b.id) {
            let made = brand::logo_mask(b, 720).and_then(|m| unsafe {
                let p = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
                d.dc.CreateBitmap(D2D_SIZE_U { width: m.w, height: m.h }, Some(m.bgra.as_ptr() as *const c_void), m.w * 4, &p).ok().map(|bm| (bm, m.w as f32, m.h as f32))
            });
            d.logos.insert(b.id, made);
        }
        let Some(Some((bm, bw, bh))) = self.d2().logos.get(b.id) else { return };
        let s = (w / bw).min(h / bh);
        let (dw, dh) = (bw * s, bh * s);
        let (l, t) = (x + (w - dw) / 2.0, y + (h - dh) / 2.0);
        let r = reveal.clamp(0.0, 1.0);
        let dst = D2D_RECT_F { left: l, top: t, right: l + dw * r, bottom: t + dh };
        let src = D2D_RECT_F { left: 0.0, top: 0.0, right: bw * r, bottom: *bh };
        unsafe {
            self.d2().dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            // El método base acepta rectángulos; el de DeviceContext perdería la escala.
            let rt: ID2D1RenderTarget = self.d2().dc.cast().unwrap();
            rt.FillOpacityMask(bm, self.ink(c), D2D1_OPACITY_MASK_CONTENT_GRAPHICS, Some(&dst), Some(&src));
            self.d2().dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wraps_and_truncates() {
        assert_eq!(fit("hola", 10.0, 100.0), "hola");
        assert_eq!(fit("hola mundo", 10.0, 36.0), "hola…");
        let l = wrap("uno dos tres cuatro cinco", 10.0, 48.0, 2);
        assert_eq!(l.len(), 2);
        assert!(l.iter().all(|s| s.chars().count() <= 8), "{l:?}");
    }
}
