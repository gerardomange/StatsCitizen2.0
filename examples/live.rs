//! Prueba real en un monitor secundario. live <carpeta> <\\.\DISPLAYn>
use statscitizen::{brand, config::*, demo, detect, overlay::{self, capture::*, render::*}, state::*, telemetry};
use std::{sync::Arc, time::{Duration, Instant}};
use windows::{core::*, Win32::{Foundation::*, System::Threading::*, UI::{HiDpi::*, WindowsAndMessaging::*}}};
fn cpu() -> f64 {
    let (mut a, mut b, mut k, mut u) = Default::default();
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u).unwrap(); }
    let f = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7;
    f(k) + f(u)
}
unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
    let v = &mut *(l.0 as *mut Vec<HWND>);
    let mut p = 0;
    GetWindowThreadProcessId(h, Some(&mut p));
    if p == GetCurrentProcessId() && IsWindowVisible(h).as_bool() { v.push(h) }
    TRUE
}
fn mine() -> Vec<HWND> {
    let mut v: Vec<HWND> = vec![];
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize)); }
    v
}
fn measure(tag: &str, s: u64) {
    let (c, t) = (cpu(), Instant::now());
    std::thread::sleep(Duration::from_secs(s));
    println!("{tag}: CPU {:.1} % de un núcleo, ventanas visibles {}", (cpu() - c) / t.elapsed().as_secs_f64() * 100.0, mine().len());
}
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    unsafe { let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
    let mut cfg = Config::default();
    cfg.boot = false;
    cfg.overlay_on = true;
    cfg.profiles.values_mut().flatten().for_each(|p| p.monitor = Some(a[2].clone()));
    let (sh, rx) = Shared::new(cfg);
    let s = sh.clone();
    std::thread::spawn(move || tokio::runtime::Runtime::new().unwrap().block_on(telemetry::run(s, rx, true)));
    let fg0 = unsafe { GetForegroundWindow() };
    let _t = overlay::spawn(sh.clone());
    std::thread::sleep(Duration::from_secs(3));
    measure("vidrio 60 Hz", 6);
    for h in mine() {
        let mut r = RECT::default();
        unsafe {
            GetWindowRect(h, &mut r)?;
            println!("ventana {r:?} estilo {:x} | clic en el centro llega a otra ventana: {}", GetWindowLongPtrW(h, GWL_EXSTYLE), WindowFromPoint(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }) != h);
        }
    }
    println!("foco intacto o en otra app: {}", !mine().contains(&unsafe { GetForegroundWindow() }) && !mine().contains(&fg0));
    sh.edit(|c| c.glass.refract = false);
    std::thread::sleep(Duration::from_secs(1));
    let r = Renderer::new()?;
    if let Some(h) = mine().first() {
        let mut c = Capture::start(&r.dev, Source::Window(h.0 as isize), 30)?;
        let mut done = false;
        for _ in 0..60 {
            c.latest(|t, _, _| if !done { done = true; let (w, h, mut px) = r.read(t).unwrap(); px.chunks_exact_mut(4).for_each(|p| p[3] = 255); image::RgbaImage::from_raw(w, h, px).unwrap().save(format!("{}/ventana.png", a[1])).unwrap(); })?;
            std::thread::sleep(Duration::from_millis(16));
        }
        println!("captura de la ventana propia: {done}");
    }
    measure("panel liso", 4);
    sh.edit(|c| c.overlay_on = false);
    std::thread::sleep(Duration::from_secs(1));
    measure("apagado", 3);
    // Vidrio con la imagen real del juego, fuera de pantalla.
    let Some(g) = detect::game_window() else { println!("sin juego"); return Ok(()) };
    let mut r = Renderer::new()?;
    let mut c = Capture::start(&r.dev, Source::Window(g.0 as isize), 60)?;
    println!("borde amarillo quitado: {}", c.borderless());
    let (mut n, t, mut bd, mut raw) = (0, Instant::now(), None, None);
    while t.elapsed() < Duration::from_secs(4) {
        let last = t.elapsed() > Duration::from_millis(3500) && raw.is_none();
        n += c.latest(|tex, w, h| { let b = bd.get_or_insert_with(|| r.backdrop(w, h).unwrap()); r.feed(b, tex, 0.35); if last { raw = Some(r.read(tex).unwrap()); } })? as u32;
        std::thread::sleep(Duration::from_millis(4));
    }
    println!("cuadros del juego: {:.0} por segundo", n as f32 / t.elapsed().as_secs_f32());
    if let (Some(b), Some((w, h, base))) = (bd, raw) {
        let cfg = Config::default();
        let mut live = Live::default();
        live.link = LinkState::Demo;
        let t0 = Instant::now();
        for i in 0..200 { live.ingest(Arc::new(demo::frame(i + 1, 12.0 + i as f32 * 0.05, false)), t0 + Duration::from_millis(i * 50), &cfg); }
        let now = t0 + Duration::from_secs(10);
        let ui = w.min(h) as f32 / 1080.0;
        let items: Vec<Item> = cfg.profiles[&live.ctx].iter().filter(|p| overlay::wanted(p, &cfg, &live, false, [1.0; 4])).map(|p| {
            let (rect, s) = overlay::item_rect(p, (w as f32, h as f32), ui, p.compact);
            Item { kind: p.kind, rect, s, compact: p.compact, transparency: cfg.glass.transparency, alpha: 1.0, hover: false, selected: false }
        }).collect();
        let sc = Scene { items: &items, live: &live, acc: accent_of(&cfg, brand::find("orig_300i", "Origin")), branded: 1.0, streamer: true, glass: &cfg.glass, boot: None, boot_full: false, toast: None, edit: None, now, t: 10.0, dt: 1.0, ui };
        let (tex, tg) = r.offscreen(w, h)?;
        r.draw(&tg, Some((&b, [0.0, 0.0])), &sc)?;
        let (_, _, px) = r.read(&tex)?;
        let mut o = image::RgbaImage::new(w, h);
        for ((o, p), q) in o.pixels_mut().zip(px.chunks_exact(4)).zip(base.chunks_exact(4)) {
            let ia = 255 - p[3] as u32;
            for i in 0..3 { o[i] = (p[i] as u32 + q[i] as u32 * ia / 255).min(255) as u8; }
            o[3] = 255;
        }
        o.save(format!("{}/juego.png", a[1]))?;
    }
    Ok(())
}
