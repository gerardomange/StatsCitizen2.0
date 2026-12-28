//! El tablero: módulos en columnas que llenan la ventana, sea del tamaño que sea.
use crate::{
    config::{default_dash, Config},
    modules::{self, Env, Kind},
    paint::*,
    state::{Cmd, Ctx, Frame, Live, Shared},
    ui::{card_shape, hot_button, med, pick, DIM},
};
use eframe::egui::{self, *};
use std::{collections::HashMap, time::Instant};

const GAP: f32 = 12.0;

pub struct Tile {
    pub rect: [f32; 4],
    pub k: f32,
}
pub struct Layout {
    pub scale: f32,
    pub height: f32,
    pub tiles: Vec<Tile>,
}

/// Elige cuántas columnas dejan todo a la vista lo más grande posible.
pub fn pack(kinds: &[Kind], w: f32, h: f32) -> Layout {
    let n = kinds.len();
    if n == 0 || w < 50.0 {
        return Layout { scale: 1.0, height: 0.0, tiles: vec![] };
    }
    let place = |cols: usize, s: f32| {
        let cw = (w / s - GAP * (cols - 1) as f32) / cols as f32;
        let mut hs = vec![0.0f32; cols];
        let mut at = Vec::with_capacity(n);
        for k in kinds {
            let c = (0..cols).min_by(|a, b| hs[*a].total_cmp(&hs[*b])).unwrap();
            at.push((c, hs[c]));
            hs[c] += k.size(false).1 + GAP;
        }
        (cw, hs, at)
    };
    let mut best: Option<(usize, f32)> = None;
    for cols in 1..=n.min(9) {
        // La columna más angosta que se lee bien mide 280; la más ancha, 430.
        let most = (w / (cols as f32 * 280.0 + GAP * (cols - 1) as f32)).min(1.9);
        let mut s = most;
        while s >= 0.7 {
            let (cw, hs, _) = place(cols, s);
            if (cw <= 430.0 || cols == n) && hs.iter().cloned().fold(0.0, f32::max) - GAP <= h / s {
                break;
            }
            s -= 0.02;
        }
        if s >= 0.7 && best.is_none_or(|b| s > b.1 + 0.01) {
            best = Some((cols, s));
        }
    }
    // No cabe ni chico: tamaño cómodo y se desplaza.
    let scroll = best.is_none();
    let (cols, s) = best.unwrap_or_else(|| (((w + GAP) / (292.0 * 0.95)).floor().clamp(1.0, n as f32) as usize, 0.95));
    let s = if scroll { s.min(w / (cols as f32 * 280.0 + GAP * (cols - 1) as f32)) } else { s };
    let (cw, hs, at) = place(cols, s);
    let full = if scroll { hs.iter().cloned().fold(0.0, f32::max) - GAP } else { h / s };
    let mut tiles: Vec<Tile> = at.iter().zip(kinds).map(|((c, y), k)| Tile { rect: [*c as f32 * (cw + GAP), *y, cw, k.size(false).1], k: 1.0 }).collect();
    for c in 0..cols {
        let mine: Vec<usize> = (0..n).filter(|i| at[*i].0 == c).collect();
        let left = (full - (hs[c] - GAP)).max(0.0);
        let lists = mine.iter().filter(|i| kinds[**i].grows()).count();
        let mut push = 0.0;
        for i in &mine {
            let extra = if lists == 0 { left / mine.len() as f32 } else if kinds[*i].grows() { left / lists as f32 } else { 0.0 };
            tiles[*i].rect[1] += push;
            tiles[*i].rect[3] += extra;
            push += extra;
            let nat = kinds[*i].size(false);
            if !kinds[*i].grows() {
                tiles[*i].k = (tiles[*i].rect[3] / nat.1).min(cw / nat.0.min(280.0)).clamp(1.0, 1.35);
            }
        }
    }
    Layout { scale: s, height: full * s, tiles }
}

pub struct Dash {
    gfx: Option<Gfx>,
    /// None: sigue lo que haces en el juego.
    pub lock: Option<Ctx>,
    pub edit: bool,
    drag: Option<Kind>,
    pos: HashMap<Kind, Rect>,
    last: Instant,
    t0: Instant,
    pub moving: bool,
}
impl Default for Dash {
    fn default() -> Self {
        Self { gfx: None, lock: None, edit: false, drag: None, pos: HashMap::new(), last: Instant::now(), t0: Instant::now(), moving: false }
    }
}

impl Dash {
    pub fn show(&mut self, ui: &mut Ui, sh: &Shared, cfg: &Config, acc: Color32) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.1);
        self.last = now;
        let ctx = self.lock.unwrap_or(sh.live.read().ctx);
        let mut list = cfg.dash.get(&ctx).cloned().unwrap_or_else(|| default_dash(ctx));
        let before = list.clone();
        if self.edit {
            self.shelf(ui, &mut list, ctx, acc);
        }
        let area = ui.available_rect_before_wrap();
        let lay = pack(&list, area.width(), area.height());
        self.moving = false;
        let mut stealth = false;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let (body, _) = ui.allocate_exact_size(vec2(area.width(), lay.height.max(1.0)), Sense::hover());
            let painter = ui.painter().clone();
            let gfx = self.gfx.get_or_insert_with(|| Gfx::egui(painter.clone()));
            gfx.begin_egui(painter.clone(), dt);
            let s = lay.scale;
            let mouse = ui.input(|i| i.pointer.interact_pos());
            let mut over = None;
            // La demo y el juego escriben en otro hilo: se lee una vez y se suelta al terminar.
            let live = sh.live.read();
            let empty = Frame::default();
            let f = live.frame.as_deref().unwrap_or(&empty);
            let c = [acc.r() as f32 / 255.0, acc.g() as f32 / 255.0, acc.b() as f32 / 255.0, 1.0];
            for (k, t) in list.iter().zip(&lay.tiles) {
                let goal = Rect::from_min_size(body.min + vec2(t.rect[0], t.rect[1]) * s, vec2(t.rect[2], t.rect[3]) * s);
                let cur = self.pos.entry(*k).or_insert(goal);
                // Al mover módulos se deslizan; al cambiar de tamaño la ventana, no.
                if self.edit && (cur.min - goal.min).length() > 0.5 {
                    *cur = cur.lerp_towards(&goal, 1.0 - (-dt * 16.0).exp());
                    self.moving = true;
                } else {
                    *cur = goal;
                }
                let held = self.drag == Some(*k);
                let mut r = *cur;
                if let (true, Some(m)) = (held, mouse) {
                    r = Rect::from_center_size(m, cur.size());
                }
                if mouse.is_some_and(|m| goal.contains(m)) {
                    over = Some(*k);
                }
                let resp = ui.interact(r, ui.id().with(("tile", *k)), if self.edit { Sense::click_and_drag() } else if *k == Kind::Stealth { Sense::click() } else { Sense::hover() });
                if self.edit && resp.drag_started() {
                    self.drag = Some(*k);
                }
                card_shape(&painter, r, 18.0 * s.min(1.3), if held { 1.6 } else { 1.0 });
                let (nw, nh) = k.size(false);
                let _ = nw;
                let (lw, lh) = if k.grows() { (t.rect[2], t.rect[3]) } else { (t.rect[2] / t.k, nh) };
                let slack = if k.grows() { 0.0 } else { (t.rect[3] - nh * t.k) / 2.0 * s };
                gfx.place(*k as u64, r.min.x, r.min.y + slack, s * t.k, if live.link == crate::state::LinkState::Stale { 0.5 } else { 1.0 });
                let e = Env { live: &live, f, acc: c, streamer: cfg.streamer, t: (now - self.t0).as_secs_f32(), hover: resp.hovered() && !self.edit };
                modules::draw(*k, false, (lw, lh), gfx, &e);
                if *k == Kind::Stealth && resp.clicked() && !self.edit {
                    stealth = true;
                }
                if self.edit {
                    let x = Rect::from_center_size(r.right_top() + vec2(-14.0, 14.0), vec2(26.0, 26.0));
                    let b = ui.interact(x, ui.id().with(("off", *k)), Sense::click()).on_hover_text("Remove");
                    painter.circle_filled(x.center(), 12.0, if b.hovered() { Color32::from_rgb(220, 70, 65) } else { Color32::from_rgb(58, 62, 72) });
                    for d in [vec2(4.0, 4.0), vec2(4.0, -4.0)] {
                        painter.line_segment([x.center() - d, x.center() + d], Stroke::new(1.6_f32, Color32::WHITE));
                    }
                    if b.clicked() {
                        self.drag = None;
                        self.pos.remove(k);
                        ui.data_mut(|d| d.insert_temp(Id::new("remove"), Some(*k)));
                    }
                }
            }
            self.moving |= gfx.moving;
            drop(live);
            if let Some(k) = ui.data_mut(|d| d.remove_temp::<Option<Kind>>(Id::new("remove"))).flatten() {
                list.retain(|x| *x != k);
            }
            if let Some(k) = self.drag {
                if let Some(o) = over.filter(|o| *o != k) {
                    if let (Some(a), Some(b)) = (list.iter().position(|x| *x == k), list.iter().position(|x| *x == o)) {
                        list.swap(a, b);
                    }
                }
                if !ui.input(|i| i.pointer.primary_down()) {
                    self.drag = None;
                }
                self.moving = true;
            }
        });
        if stealth {
            sh.send(Cmd::Stealth);
        }
        if list != before {
            sh.edit(|c| {
                c.dash.insert(ctx, list);
            });
        }
    }

    fn shelf(&mut self, ui: &mut Ui, list: &mut Vec<Kind>, ctx: Ctx, acc: Color32) {
        egui::Frame::new().fill(Color32::from_rgb(25, 27, 32)).corner_radius(16).inner_margin(14).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(med(format!("Editing: {}", ctx.name()), 15.0));
                ui.label(RichText::new("Drag tiles to reorder. Click a module to add it.").color(DIM).size(12.5));
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if hot_button(ui, "Done", acc).clicked() {
                        self.edit = false;
                    }
                    if ui.button("Reset").clicked() {
                        *list = default_dash(ctx);
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for k in Kind::ALL.into_iter().filter(|k| !list.contains(k)).collect::<Vec<_>>() {
                    if ui.button(format!("+ {}", k.name())).on_hover_text(k.hint()).clicked() {
                        list.push(k);
                    }
                }
            });
        });
        ui.add_space(4.0);
    }

    /// Selector de perfil: automático o fijo.
    pub fn tabs(&mut self, ui: &mut Ui, acc: Color32) {
        let mut v = self.lock;
        let mut items = vec![(None, "Auto")];
        items.extend(Ctx::ALL.map(|c| (Some(c), c.name())));
        if pick(ui, &mut v, &items, acc) {
            self.lock = v;
            self.pos.clear();
        }
    }

    /// Pantalla de arranque de la nave sobre el tablero.
    pub fn boot(&mut self, ui: &Ui, area: Rect, live: &Live, acc: Color32) -> bool {
        let Some(b) = &live.boot else { return false };
        let p = Instant::now().saturating_duration_since(b.at).as_secs_f32() / b.secs;
        if p >= 1.0 {
            return false;
        }
        let sm = |a: f32, b: f32| {
            let t = ((p - a) / (b - a)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let a = sm(0.0, 0.10) * (1.0 - sm(0.84, 1.0));
        let pt = ui.painter().clone().with_layer_id(LayerId::new(Order::Foreground, Id::new("boot"))).with_clip_rect(area);
        pt.rect_filled(area, 0.0, Color32::from_rgb(9, 10, 12).gamma_multiply(a));
        let c = [acc.r() as f32 / 255.0, acc.g() as f32 / 255.0, acc.b() as f32 / 255.0, 1.0];
        let k = (area.width() / 700.0).min(area.height() / 420.0).clamp(0.6, 2.4);
        let gfx = self.gfx.get_or_insert_with(|| Gfx::egui(pt.clone()));
        gfx.begin_egui(pt, 0.016);
        gfx.place(9000, area.center().x - 240.0 * k, area.center().y - 150.0 * k, k, a);
        let ink = sm(0.08, 0.5);
        if let Some(br) = b.brand {
            gfx.logo(br, 90.0, 24.0, 300.0, 166.0, 1.0, white(0.10));
            gfx.logo(br, 90.0, 24.0, 300.0, 166.0, ink, c);
        } else {
            gfx.text(240.0, 128.0, "StatsCitizen", 30.0, W::Med, Al::C, white(ink));
        }
        gfx.text(240.0, 234.0, &fit(&b.ship, 20.0, 460.0), 20.0, W::Med, Al::C, white(sm(0.30, 0.55)));
        gfx.rect(180.0, 262.0, 120.0, 4.0, 2.0, white(0.16));
        gfx.rect(180.0, 262.0, 120.0 * sm(0.05, 0.8), 4.0, 2.0, c);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fills_every_monitor_without_overlap() {
        for (w, h) in [(1880.0, 980.0), (1040.0, 1800.0), (2500.0, 1350.0), (900.0, 600.0), (380.0, 700.0)] {
            for c in Ctx::ALL {
                let kinds = default_dash(c);
                let l = pack(&kinds, w, h);
                assert_eq!(l.tiles.len(), kinds.len());
                assert!(l.scale > 0.5, "{w}x{h} {c:?}: {}", l.scale);
                if w > 1000.0 {
                    assert!((l.height - h).abs() < 1.0, "{w}x{h} {c:?} no cabe");
                }
                for (i, a) in l.tiles.iter().enumerate() {
                    let a = a.rect;
                    assert!(a[0] >= -0.1 && (a[0] + a[2]) * l.scale <= w + 1.0 && (a[1] + a[3]) * l.scale <= l.height + 1.0);
                    for b in &l.tiles[i + 1..] {
                        let b = b.rect;
                        let o = a[0] + 0.1 < b[0] + b[2] && b[0] + 0.1 < a[0] + a[2] && a[1] + 0.1 < b[1] + b[3] && b[1] + 0.1 < a[1] + a[3];
                        assert!(!o, "{a:?} {b:?}");
                    }
                }
            }
        }
    }
}
