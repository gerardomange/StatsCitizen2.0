//! Dibuja la escena fuera de pantalla y la guarda en PNG, sin tocar el escritorio.
//! shot <fondo.png> <salida.png> <segundo de la demo> [transparencia] [minimo|edit|full]
use statscitizen::{config::*, demo, modules::Kind, overlay::{self, render::*}, state::*};
use std::{sync::Arc, time::{Duration, Instant}};
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let img = image::open(&a[1])?.to_rgba8();
    let (w, h) = img.dimensions();
    let mut bgra = img.clone().into_raw();
    bgra.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    let end: f32 = a[3].parse()?;
    let mut cfg = Config::default();
    if let Some(t) = a.get(4) { cfg.glass.transparency = t.parse()?; }
    let mode = a.get(5).map(|s| s.as_str()).unwrap_or("");
    if mode == "minimo" { cfg.view = View::Minimal; }
    if mode == "solido" { cfg.glass.refract = false; }
    let mut live = Live::default();
    live.link = LinkState::Demo;
    let t0 = Instant::now();
    let step = 0.05;
    let mut t = (end - 12.0).max(0.0);
    let mut n = 1;
    while t <= end {
        live.contract = Some(Arc::new(demo::contract()));
        live.ingest(Arc::new(demo::frame(n, t, mode == "stealth")), t0 + Duration::from_secs_f32(t), &cfg);
        n += 1; t += step;
    }
    let now = t0 + Duration::from_secs_f32(end);
    let mut r = Renderer::new()?;
    let bd = r.backdrop_pixels(w, h, &bgra, cfg.glass.blur)?;
    let (tex, tg) = r.offscreen(w, h)?;
    let ui = w.min(h) as f32 / 1080.0;
    let mut list = cfg.profiles[&live.ctx].clone();
    if mode == "todos" {
        list.clear();
        let (mut x, mut y, mut rowh) = (20.0f32, 20.0f32, 0.0f32);
        for k in Kind::ALL {
            let (mw, mh) = k.size(false);
            let (mw, mh) = (mw * ui, mh * ui);
            if x + mw > w as f32 { x = 20.0; y += rowh + 16.0; rowh = 0.0; }
            list.push(Placement { kind: k, monitor: None, x: (x + mw / 2.0) / w as f32, y: (y + mh / 2.0) / h as f32, scale: 1.0, compact: false, transparency: None });
            x += mw + 16.0; rowh = rowh.max(mh);
        }
    }
    let acc = accent_of(&cfg, live.brand);
    let edit = mode == "edit";
    let items: Vec<Item> = list.iter().filter(|p| mode == "todos" || overlay::wanted(p, &cfg, &live, edit, [1.0; 4])).map(|p| {
        let c = p.compact || cfg.view == View::Minimal;
        let (rect, s) = overlay::item_rect(p, (w as f32, h as f32), ui, c && p.kind.can_compact());
        Item { kind: p.kind, rect, s, compact: c, transparency: cfg.glass.transparency, alpha: 1.0, hover: false, selected: false }
    }).collect();
    let ev = EditView { hint: Some("Modo edición · perfil Piloto\nArrastra · esquina: tamaño · rueda: transparencia".into()), guides_x: vec![w as f32 / 2.0], ..Default::default() };
    let sc = Scene { items: &items, live: &live, acc, branded: live.brand.is_some() as u8 as f32, streamer: false, glass: &cfg.glass, boot: live.boot.as_ref().filter(|_| mode != "todos"), boot_full: mode == "full", toast: (mode == "toast").then_some(("Stealth pedido", true, 1.0)), edit: edit.then_some(&ev), now, t: end, dt: 1.0, ui };
    let g = cfg.glass.refract.then_some((&bd, [0.0, 0.0]));
    r.draw(&tg, g, &sc)?;
    let s = Instant::now();
    for _ in 0..100 { r.draw(&tg, g, &sc)?; }
    let (_, _, px) = r.read(&tex)?;
    println!("100 cuadros: {:?}", s.elapsed());
    let mut out = img;
    for (o, p) in out.pixels_mut().zip(px.chunks_exact(4)) {
        let ia = 255 - p[3] as u32;
        for i in 0..3 { o[i] = (p[i] as u32 + o[i] as u32 * ia / 255).min(255) as u8; }
        o[3] = 255;
    }
    out.save(&a[2])?;
    Ok(())
}
