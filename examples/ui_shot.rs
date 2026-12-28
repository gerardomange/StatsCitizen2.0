//! Guarda las páginas de la ventana en PNG. ui_shot <carpeta> <ancho> <alto> [edit]
use eframe::egui::*;
use statscitizen::{config::Config, state::{Ctx, Shared}, telemetry, ui};
use std::{sync::Arc, time::{Duration, Instant}};
struct Shot { app: ui::App, dir: String, plan: Vec<(usize, Option<Ctx>, &'static str)>, n: usize, asked: bool, at: Instant, edit: bool }
impl eframe::App for Shot {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let (p, c, name) = self.plan[self.n];
        self.app.go(p);
        self.app.dash.lock = c;
        self.app.dash.edit = self.edit;
        self.app.paint(ctx);
        let img = ctx.input(|i| i.raw.events.iter().find_map(|e| if let Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(i) = img {
            let px: Vec<u8> = i.pixels.iter().flat_map(|c| c.to_array()).collect();
            image::RgbaImage::from_raw(i.size[0] as u32, i.size[1] as u32, px).unwrap().save(format!("{}/{}_{}.png", self.dir, name, i.size[0])).unwrap();
            self.n += 1; self.asked = false; self.at = Instant::now();
            if self.n == self.plan.len() { std::process::exit(0) }
        }
        if !self.asked && self.at.elapsed() > Duration::from_millis(450) {
            self.asked = true;
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
        }
        ctx.request_repaint();
    }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = a[1].clone();
    let (w, h): (i32, i32) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let edit = a.get(4).is_some_and(|x| x == "edit");
    let d2 = dir.clone();
    std::panic::set_hook(Box::new(move |i| { let _ = std::fs::write(format!("{d2}/ui_error.txt"), i.to_string()); }));
    let cfg = Config { win: Some([0, 0, w, h]), maximized: false, boot: !edit, ..Default::default() };
    let (sh, rx): (Arc<Shared>, _) = Shared::new(cfg);
    let s = sh.clone();
    std::thread::spawn(move || tokio::runtime::Runtime::new().unwrap().block_on(telemetry::run(s, rx, true)));
    std::thread::sleep(Duration::from_millis(5600));
    let mut plan = vec![(0, None, "boot"), (0, Some(Ctx::OnFoot), "foot")];
    if edit { plan = vec![(0, Some(Ctx::Ship), "edit")] } else {
        plan.extend([(0, None, "wait"), (0, None, "wait"), (0, None, "wait"), (0, None, "ship")]);
        if w > 1200 { plan.extend([(1, None, "session"), (2, None, "history"), (3, None, "overlay"), (4, None, "brands"), (7, None, "settings")]) }
    }
    let o = eframe::NativeOptions { viewport: ViewportBuilder::default().with_inner_size([w as f32, h as f32]), ..Default::default() };
    let r = eframe::run_native("ui_shot", o, Box::new(move |cc| Ok(Box::new(Shot { app: ui::App::new(cc, sh, false), dir, plan, n: 0, asked: false, at: Instant::now(), edit }))));
    if let Err(e) = r { let _ = std::fs::write("ui_error.txt", e.to_string()); }
}
