//! La ventana principal.
use crate::{
    brand::{self, BRANDS},
    config::{default_layout, Glass, Placement, View},
    dash::Dash,
    detect,
    modules::{clock_hm, hhmm, signed, thousands, Kind},
    session::{Session, Source, Status},
    state::{self, Boot, Cmd, Ctx, LinkState, Shared},
};
use eframe::egui::*;
use sc_field_catalog::{format as fmt_field, Surface, FIELDS, NO_DATA};
use std::{
    sync::{atomic::Ordering::Relaxed, Arc},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::*,
};

const BG: Color32 = Color32::from_rgb(14, 15, 18);
const SIDE: Color32 = Color32::from_rgb(19, 20, 24);
const CARD: Color32 = Color32::from_rgb(25, 27, 32);
const CTRL: Color32 = Color32::from_rgb(40, 43, 50);
const LINE: Color32 = Color32::from_rgb(46, 49, 57);
pub const DIM: Color32 = Color32::from_rgb(160, 164, 174);
const AMBER: Color32 = Color32::from_rgb(255, 189, 64);

/// Trae la ventana al frente, aunque esté escondida junto al reloj.
pub fn show(sh: &Shared) {
    let h = sh.ui_hwnd.load(Relaxed);
    if h == 0 {
        return;
    }
    unsafe {
        let h = HWND(h as _);
        let _ = ShowWindow(h, if IsIconic(h).as_bool() { SW_RESTORE } else { SW_SHOW });
        let _ = SetForegroundWindow(h);
    }
    if let Some(c) = &*sh.ui_ctx.lock() {
        c.request_repaint();
    }
}
fn hide(sh: &Shared) {
    let h = sh.ui_hwnd.load(Relaxed);
    if h != 0 {
        unsafe {
            let _ = ShowWindow(HWND(h as _), SW_HIDE);
        }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Live,
    Session,
    History,
    Overlay,
    Brands,
    Actions,
    Data,
    Settings,
}
const PAGES: [(Page, &str); 8] = [
    (Page::Live, "Live"),
    (Page::Session, "Session"),
    (Page::History, "History"),
    (Page::Overlay, "Overlay"),
    (Page::Brands, "Brands"),
    (Page::Actions, "Actions"),
    (Page::Data, "Raw data"),
    (Page::Settings, "Settings"),
];

/// Monitores de izquierda a derecha: (área de trabajo, área completa, principal).
fn monitors() -> Vec<(RECT, RECT, bool)> {
    unsafe extern "system" fn cb(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> windows::core::BOOL {
        let v = &mut *(l.0 as *mut Vec<(RECT, RECT, bool)>);
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(m, &mut i).as_bool() {
            v.push((i.rcWork, i.rcMonitor, i.dwFlags & 1 != 0));
        }
        true.into()
    }
    let mut v: Vec<(RECT, RECT, bool)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut v as *mut _ as isize));
    }
    v.sort_by_key(|m| (m.1.left, m.1.top));
    v
}

pub struct App {
    sh: Arc<Shared>,
    page: Page,
    pub dash: Dash,
    past: Option<String>,
    tab: usize,
    placed: bool,
    full: bool,
    noted: Instant,
    ctx_tab: Option<Ctx>,
    search: String,
    data_search: String,
    pass: String,
    pass_msg: String,
    addr: String,
    folder: String,
    confirm: Option<(String, Instant)>,
    options: Option<detect::GameOptions>,
    options_at: Instant,
    start_hidden: bool,
}

pub fn run(sh: Arc<Shared>, hidden: bool) -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default();
    let opts = eframe::NativeOptions {
        viewport: ViewportBuilder::default().with_title("StatsCitizen").with_inner_size([1280.0, 800.0]).with_min_inner_size([420.0, 420.0]).with_icon(icon),
        centered: true,
        ..Default::default()
    };
    eframe::run_native("StatsCitizen", opts, Box::new(move |cc| Ok(Box::new(App::new(cc, sh, hidden)))))
}

pub fn style(ctx: &Context) {
    let mut f = FontDefinitions::default();
    for (n, b) in [("r", include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf").as_slice()), ("m", include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf")), ("b", include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"))] {
        f.font_data.insert(n.into(), Arc::new(FontData::from_static(b)));
    }
    for fam in [FontFamily::Proportional, FontFamily::Monospace] {
        f.families.entry(fam).or_default().insert(0, "r".into());
    }
    f.families.insert(FontFamily::Name("m".into()), vec!["m".into(), "r".into()]);
    f.families.insert(FontFamily::Name("b".into()), vec!["b".into(), "r".into()]);
    ctx.set_fonts(f);
    ctx.set_theme(Theme::Dark);
    ctx.style_mut_of(Theme::Dark, |s| {
        for (t, z) in [(TextStyle::Body, 13.5), (TextStyle::Button, 13.5), (TextStyle::Small, 12.0), (TextStyle::Heading, 22.0), (TextStyle::Monospace, 13.0)] {
            s.text_styles.insert(t, FontId::proportional(z));
        }
        s.spacing.item_spacing = vec2(10.0, 8.0);
        s.spacing.button_padding = vec2(14.0, 8.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.slider_width = 220.0;
        s.spacing.scroll = style::ScrollStyle::thin();
        let v = &mut s.visuals;
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.extreme_bg_color = Color32::from_rgb(11, 12, 14);
        v.override_text_color = None;
        v.slider_trailing_fill = true;
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(10);
            w.expansion = 0.0;
            w.fg_stroke.color = Color32::from_rgb(238, 240, 244);
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
        v.widgets.inactive.weak_bg_fill = CTRL;
        v.widgets.inactive.bg_fill = CTRL;
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(56, 60, 69);
        v.widgets.hovered.bg_fill = Color32::from_rgb(56, 60, 69);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(70, 75, 86);
        v.widgets.active.bg_fill = Color32::from_rgb(70, 75, 86);
    });
}

pub fn med(t: impl Into<String>, s: f32) -> RichText {
    RichText::new(t).family(FontFamily::Name("m".into())).size(s)
}
fn dim(t: impl Into<String>) -> RichText {
    RichText::new(t).color(DIM).size(12.5)
}
fn col(c: brand::Rgb) -> Color32 {
    Color32::from_rgb((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8)
}
/// Tarjeta de vidrio: relleno tenue y filo de luz arriba.
pub fn card_shape(p: &Painter, r: Rect, rad: f32, k: f32) {
    let cr = CornerRadius::same(rad as u8);
    p.rect_filled(r, cr, Color32::from_white_alpha((13.0 * k) as u8));
    p.rect_stroke(r, cr, Stroke::new(1.0_f32, Color32::from_white_alpha((16.0 * k) as u8)), StrokeKind::Inside);
    p.with_clip_rect(Rect::from_min_max(r.min, pos2(r.max.x, r.min.y + rad * 0.55)).intersect(p.clip_rect())).rect_stroke(r, cr, Stroke::new(1.0_f32, Color32::from_white_alpha((40.0 * k) as u8)), StrokeKind::Inside);
}
/// Luz del color de la marca detrás de las tarjetas.
fn glow(p: &Painter, r: Rect, acc: Color32) {
    for (c, rad, a) in [(r.left_top() + vec2(r.width() * 0.18, -r.height() * 0.05), r.width().max(r.height()) * 0.55, 0.13), (r.right_bottom() - vec2(r.width() * 0.08, 0.0), r.width().max(r.height()) * 0.5, 0.08)] {
        let mut m = Mesh::default();
        m.colored_vertex(c, acc.gamma_multiply(a));
        for ring in 1..=6 {
            let t = ring as f32 / 6.0;
            // Caída suave para que no se note el borde.
            let f = (1.0 - t) * (1.0 - t) * (1.0 + 2.0 * t);
            for n in 0..48 {
                let g = n as f32 / 48.0 * std::f32::consts::TAU;
                m.colored_vertex(c + vec2(g.cos(), g.sin()) * rad * t, acc.gamma_multiply(a * f));
            }
        }
        for n in 0..48u32 {
            let q = (n + 1) % 48;
            m.add_triangle(0, 1 + n, 1 + q);
            for ring in 0..5u32 {
                let (a0, b0, a1, b1) = (1 + ring * 48 + n, 1 + ring * 48 + q, 49 + ring * 48 + n, 49 + ring * 48 + q);
                m.add_triangle(a0, a1, b0);
                m.add_triangle(b0, a1, b1);
            }
        }
        p.add(Shape::mesh(m));
    }
}
pub fn hot_button(ui: &mut Ui, t: &str, acc: Color32) -> Response {
    ui.add(Button::new(RichText::new(t).color(BG).family(FontFamily::Name("m".into()))).fill(acc))
}
fn figure(ui: &mut Ui, l: &str, v: String, c: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(dim(l));
        ui.label(med(v, 21.0).color(c));
    });
    ui.add_space(20.0);
}
fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    Frame::new().fill(CARD).corner_radius(16).inner_margin(18).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    ui.add_space(4.0);
}
fn toggle(ui: &mut Ui, on: &mut bool, label: &str, acc: Color32) -> Response {
    let (r, mut resp) = ui.allocate_exact_size(vec2(44.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *on, label));
    let k = ui.ctx().animate_bool(resp.id, *on);
    let p = ui.painter();
    p.rect_filled(r, 12.0, CTRL.lerp_to_gamma(acc, k));
    p.circle_filled(pos2(lerp(r.left() + 12.0..=r.right() - 12.0, k), r.center().y), 8.5, Color32::from_rgb(200, 203, 210).lerp_to_gamma(BG, k));
    if resp.has_focus() {
        p.rect_stroke(r.expand(2.0), 14.0, Stroke::new(1.5_f32, Color32::WHITE), StrokeKind::Outside);
    }
    resp
}
fn option(ui: &mut Ui, on: &mut bool, title: &str, hint: &str, acc: Color32) -> bool {
    let mut ch = false;
    ui.horizontal(|ui| {
        ch = toggle(ui, on, title, acc).changed();
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(title);
            if !hint.is_empty() {
                ui.label(dim(hint));
            }
        });
    });
    ch
}
pub fn pick<T: PartialEq + Copy>(ui: &mut Ui, cur: &mut T, items: &[(T, &str)], acc: Color32) -> bool {
    let mut ch = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (v, n) in items {
            let on = cur == v;
            let t = RichText::new(*n).color(if on { BG } else { Color32::from_rgb(225, 228, 233) });
            if ui.add(Button::new(t).fill(if on { acc } else { CTRL })).clicked() && !on {
                *cur = *v;
                ch = true;
            }
        }
    });
    ch
}
fn slider(ui: &mut Ui, v: &mut f32, name: &str, hint: &str) -> bool {
    let mut p = (*v * 100.0).round();
    let mut ch = false;
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(vec2(290.0, 36.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(290.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(name);
            ui.label(dim(hint));
        });
        ch = ui.add(Slider::new(&mut p, 0.0..=100.0).suffix("%").step_by(1.0).max_decimals(0)).changed();
    });
    if ch {
        *v = p / 100.0;
    }
    ch
}

impl App {
    pub fn new(cc: &eframe::CreationContext, sh: Arc<Shared>, start_hidden: bool) -> Self {
        style(&cc.egui_ctx);
        *sh.ui_ctx.lock() = Some(cc.egui_ctx.clone());
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(RawWindowHandle::Win32(h)) = cc.window_handle().map(|h| h.as_raw()) {
            sh.ui_hwnd.store(h.hwnd.get() as u64, Relaxed);
        }
        Self::with(sh, start_hidden)
    }
    pub fn with(sh: Arc<Shared>, start_hidden: bool) -> Self {
        let c = sh.cfg.read().clone();
        Self {
            page: Page::Live,
            dash: Dash::default(),
            past: None,
            tab: 0,
            placed: false,
            full: c.fullscreen,
            noted: Instant::now(),
            ctx_tab: None,
            search: String::new(),
            data_search: String::new(),
            pass: String::new(),
            pass_msg: String::new(),
            addr: c.addr,
            folder: c.game_dir.unwrap_or_default(),
            confirm: None,
            options: None,
            options_at: Instant::now() - Duration::from_secs(60),
            start_hidden,
            sh,
        }
    }
    fn acc(&self) -> Color32 {
        col(self.sh.accent())
    }

    fn status(&self) -> (String, String, Color32) {
        let l = self.sh.live.read();
        let green = Color32::from_rgb(120, 220, 150);
        match &l.link {
            LinkState::Live => ("Connected".into(), String::new(), green),
            LinkState::Demo => ("Demo".into(), "Simulated data".into(), AMBER),
            LinkState::Stale => ("No new data".into(), "The game stopped sending data".into(), AMBER),
            LinkState::NeedPass => ("Passphrase missing".into(), "Turn on Game Telemetry in the game, or paste it in Settings".into(), AMBER),
            LinkState::BadPass => ("Passphrase rejected".into(), "Copy it again from the game into Settings".into(), AMBER),
            LinkState::Searching(s) => ("Offline".into(), s.clone(), DIM),
        }
    }

    fn live(&mut self, ui: &mut Ui) {
        let acc = self.acc();
        let sh = self.sh.clone();
        let cfg = sh.cfg.read().clone();
        let area = ui.max_rect();
        let (ship, fresh, demo, alert) = {
            let l = sh.live.read();
            (l.frame.as_ref().and_then(|f| state::vehicle(f)).map(|v| v.name.clone()), l.fresh(), l.link == LinkState::Demo, l.alerts.first().cloned())
        };
        ui.horizontal(|ui| {
            ui.set_height(34.0);
            self.dash.tabs(ui, acc);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(if self.full { "Exit full screen" } else { "Full screen" }).on_hover_text("F11").clicked() {
                    self.toggle_full(ui.ctx());
                }
                if !self.dash.edit && ui.button("Edit").clicked() {
                    self.dash.edit = true;
                }
                if demo && ui.button("Stop demo").clicked() {
                    sh.send(Cmd::Demo(false));
                }
                ui.add_space(6.0);
                if let Some(a) = &alert {
                    let c = if a.sev == state::Sev::Danger { Color32::from_rgb(255, 92, 84) } else { AMBER };
                    ui.label(med(format!("{} {}", a.title, a.detail), 16.0).color(c));
                } else if let Some(s) = ship.filter(|_| ui.available_width() > 160.0) {
                    ui.add(Label::new(med(s, 16.0).color(acc)).truncate());
                }
            });
        });
        ui.add_space(4.0);
        if !fresh {
            let (t, d, c) = self.status();
            Frame::new().fill(CARD).corner_radius(14).inner_margin(Margin::symmetric(16, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(10.0, 20.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 4.0, c);
                    ui.label(med(t, 14.0));
                    ui.label(dim(d));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Try the demo").clicked() {
                            sh.send(Cmd::Demo(true));
                        }
                    });
                });
            });
            ui.add_space(4.0);
        }
        self.dash.show(ui, &sh, &cfg, acc);
        if cfg.boot {
            let l = sh.live.read();
            if self.dash.boot(ui, area.expand(22.0), &l, acc) {
                ui.ctx().request_repaint();
            }
        }
    }

    /// Todo lo de una sesión, con sus listas completas.
    fn detail(&mut self, ui: &mut Ui, s: &Session) {
        let acc = self.acc();
        let hidden = self.sh.cfg.read().streamer;
        let m = |t: String| if hidden { "Hidden".into() } else { t };
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                figure(ui, "Net aUEC", m(signed(s.net())), acc);
                figure(ui, "Earned", m(thousands(s.earned)), Color32::WHITE);
                figure(ui, "Spent", m(thousands(s.spent)), Color32::WHITE);
                figure(ui, "Time", clock_hm(s.secs() as i64), Color32::WHITE);
                figure(ui, "Contracts", s.count(Status::Completed).to_string(), Color32::WHITE);
                figure(ui, "Failed", (s.count(Status::Failed) + s.count(Status::Abandoned)).to_string(), Color32::WHITE);
                figure(ui, "Deaths", s.deaths.to_string(), Color32::WHITE);
                figure(ui, "Jumps", s.jumps.to_string(), Color32::WHITE);
            });
        });
        let mut tab = self.tab;
        pick(ui, &mut tab, &[(0, "Contracts"), (1, "Money"), (2, "Activity"), (3, "Ships")], acc);
        self.tab = tab;
        ui.add_space(4.0);
        let row = |ui: &mut Ui, at: i64, l: &str, r: String, c: Color32| {
            ui.horizontal(|ui| {
                ui.label(dim(hhmm(at)));
                ui.add_space(6.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(med(r, 13.5).color(c));
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(Label::new(l).truncate()));
                });
            });
        };
        let none = |ui: &mut Ui, t: &str| {
            ui.label(dim(t));
        };
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().interact_size.y = 22.0;
            card(ui, |ui| match tab {
                0 => {
                    if s.contracts.is_empty() {
                        none(ui, "No contracts in this session.");
                    }
                    for c in s.contracts.iter().rev() {
                        let (t, k) = match c.status {
                            Status::Active => ("Active".to_string(), acc),
                            Status::Completed => (c.reward.map_or("Completed".into(), |r| m(signed(r))), Color32::WHITE),
                            Status::Failed => ("Failed".into(), Color32::from_rgb(255, 92, 84)),
                            Status::Abandoned => ("Abandoned".into(), DIM),
                        };
                        row(ui, c.accepted, c.title(), t, k);
                        for o in c.objectives.iter().filter(|o| !o.text.is_empty() && !o.hidden) {
                            ui.horizontal(|ui| {
                                ui.add_space(56.0);
                                let mark = match o.status { Status::Completed => "✔", Status::Failed => "✖", _ => "•" };
                                ui.add(Label::new(dim(format!("{mark} {}", o.text))).truncate());
                            });
                        }
                    }
                }
                1 if hidden => none(ui, "Hidden by streamer mode."),
                1 => {
                    if s.money.is_empty() {
                        none(ui, "No balance changes in this session.");
                    }
                    for x in s.money.iter().rev() {
                        let l = if x.source == Source::Contract { format!("Contract: {}", x.label) } else { x.label.clone() };
                        row(ui, x.at, &l, signed(x.amount), if x.amount > 0 { acc } else { Color32::WHITE });
                    }
                }
                2 => {
                    let v = s.timeline(600);
                    if v.is_empty() {
                        none(ui, "Nothing recorded.");
                    }
                    for x in v {
                        let hide = hidden && matches!(x.note, crate::session::Note::Money | crate::session::Note::Place | crate::session::Note::Travel);
                        row(ui, x.at, if hide { "Hidden" } else { &x.text }, if hide { String::new() } else { x.detail.clone() }, DIM);
                    }
                }
                _ => {
                    let mut v: Vec<_> = s.ships.iter().map(|x| (x.name.clone(), x.secs)).collect();
                    v.push(("On foot".into(), s.foot_secs));
                    v.sort_by(|a, b| b.1.total_cmp(&a.1));
                    for (n, t) in v.into_iter().filter(|x| x.1 >= 1.0) {
                        ui.horizontal(|ui| {
                            ui.label(n);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(med(clock_hm(t as i64), 13.5)));
                        });
                    }
                }
            });
        });
    }

    fn history(&mut self, ui: &mut Ui) {
        let all = self.sh.history.read().clone();
        let current = self.sh.live.read().real().id.clone();
        if let Some(s) = self.past.as_ref().and_then(|p| all.iter().find(|s| s.id == *p)) {
            ui.horizontal(|ui| {
                if ui.button("Back").clicked() {
                    self.past = None;
                }
                ui.label(med(day(s.start), 15.0));
            });
            ui.add_space(4.0);
            self.detail(ui, s);
            return;
        }
        let acc = self.acc();
        let hidden = self.sh.cfg.read().streamer;
        let m = |t: String| if hidden { "Hidden".into() } else { t };
        let list: Vec<&Session> = all.iter().filter(|s| s.id != current && s.worth_keeping()).collect();
        if list.is_empty() {
            card(ui, |ui| {
                ui.label(med("No past sessions yet", 16.0));
                ui.label(dim("Each time you play, the session is saved here when the game starts again."));
            });
            return;
        }
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                figure(ui, "Sessions", list.len().to_string(), Color32::WHITE);
                figure(ui, "Time played", clock_hm(list.iter().map(|s| s.secs() as i64).sum()), Color32::WHITE);
                figure(ui, "Net aUEC", m(signed(list.iter().map(|s| s.net()).sum())), acc);
                figure(ui, "Contracts", list.iter().map(|s| s.count(Status::Completed)).sum::<usize>().to_string(), Color32::WHITE);
                figure(ui, "Deaths", list.iter().map(|s| s.deaths).sum::<u32>().to_string(), Color32::WHITE);
            });
        });
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for s in list {
                let r = Frame::new().fill(CARD).corner_radius(14).inner_margin(Margin::symmetric(16, 10)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(day(s.start));
                        ui.label(dim(format!("{} · {} contracts", clock_hm(s.secs() as i64), s.count(Status::Completed))));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(med(m(signed(s.net())), 14.0)));
                    });
                });
                if r.response.interact(Sense::click()).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.past = Some(s.id.clone());
                }
            }
        });
    }

    fn overlay(&mut self, ui: &mut Ui) {
        let acc = self.acc();
        let sh = self.sh.clone();
        card(ui, |ui| {
            let mut c = sh.cfg.read().clone();
            let mut ch = false;
            ui.horizontal(|ui| {
                ch |= toggle(ui, &mut c.overlay_on, "Overlay", acc).changed();
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(med("Show modules over the game", 15.0));
                    ui.label(dim("Optional · Ctrl+Alt+O"));
                });
            });
            ui.add_space(4.0);
            ch |= pick(ui, &mut c.view, &View::ALL.map(|v| (v, v.name())), acc);
            if ch {
                sh.edit(|x| (x.overlay_on, x.view) = (c.overlay_on, c.view));
            }
        });
        self.stealth_card(ui, acc);
        let mut tab = self.tab.min(1);
        pick(ui, &mut tab, &[(0, "Modules"), (1, "Glass")], acc);
        self.tab = tab;
        ui.add_space(4.0);
        if tab == 0 { self.modules(ui) } else { self.glass(ui) }
    }

    fn hwnd(&self) -> Option<HWND> {
        let h = self.sh.ui_hwnd.load(Relaxed);
        (h != 0).then_some(HWND(h as _))
    }
    fn toggle_full(&mut self, ctx: &Context) {
        self.full = !self.full;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.full));
        let f = self.full;
        self.sh.edit(|c| c.fullscreen = f);
    }
    fn move_to(&mut self, ctx: &Context, m: usize) {
        let (Some(h), Some((w, _, _))) = (self.hwnd(), monitors().get(m).copied()) else { return };
        if self.full {
            self.toggle_full(ctx);
        }
        unsafe {
            let _ = ShowWindow(h, SW_RESTORE);
            let (cx, cy) = ((w.right - w.left) * 4 / 5, (w.bottom - w.top) * 4 / 5);
            let _ = SetWindowPos(h, None, w.left + (w.right - w.left - cx) / 2, w.top + (w.bottom - w.top - cy) / 2, cx, cy, SWP_NOZORDER);
            let _ = ShowWindow(h, SW_MAXIMIZE);
        }
    }
    /// Primera vez: a un monitor libre. Después: donde la dejaste.
    fn place(&mut self, ctx: &Context) {
        let Some(h) = self.hwnd() else { return };
        let c = self.sh.cfg.read().clone();
        let ms = monitors();
        let saved = c.win.map(|w| RECT { left: w[0], top: w[1], right: w[2], bottom: w[3] }).filter(|r| unsafe { !MonitorFromRect(r, MONITOR_DEFAULTTONULL).is_invalid() });
        match saved {
            Some(r) => unsafe {
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER);
                if c.maximized {
                    let _ = ShowWindow(h, SW_MAXIMIZE);
                }
            },
            None => {
                let wide = |m: &(RECT, RECT, bool)| m.1.right - m.1.left > m.1.bottom - m.1.top;
                if let Some(i) = ms.iter().position(|m| !m.2 && wide(m)).or(ms.iter().position(|m| !m.2)) {
                    self.full = false;
                    self.move_to(ctx, i);
                }
            }
        }
        if self.full {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
        }
    }
    fn remember(&mut self) {
        let Some(h) = self.hwnd().filter(|_| !self.full && self.noted.elapsed() > Duration::from_secs(2)) else { return };
        self.noted = Instant::now();
        unsafe {
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
                return;
            }
            let max = IsZoomed(h).as_bool();
            let mut r = RECT::default();
            if GetWindowRect(h, &mut r).is_err() {
                return;
            }
            let now = [r.left, r.top, r.right, r.bottom];
            let c = self.sh.cfg.read();
            // Maximizada: se guarda una ventana dentro del mismo monitor, para restaurar ahí.
            let win = if max { [r.left + 80, r.top + 80, r.right - 80, r.bottom - 80] } else { now };
            if c.win != Some(win) || c.maximized != max {
                drop(c);
                self.sh.edit(|c| (c.win, c.maximized) = (Some(win), max));
            }
        }
    }
    fn edit_button(&self, ui: &mut Ui) {
        let e = self.sh.editing.load(Relaxed);
        if ui.button(if e { "Done arranging" } else { "Arrange on screen" }).on_hover_text("Ctrl+Alt+E").clicked() {
            *self.sh.edit_ctx.lock() = if self.page == Page::Overlay { self.ctx_tab } else { None };
            self.sh.editing.store(!e, Relaxed);
        }
    }
    fn stealth_card(&self, ui: &mut Ui, acc: Color32) {
        let (on, ship, offered, demo, busy) = {
            let l = self.sh.live.read();
            let f = l.frame.as_ref();
            (
                f.and_then(|f| state::mode(f)) == Some(sc_telemetry_proto::v1::VehicleMasterMode::Stealth),
                f.is_some_and(|f| state::vehicle(f).is_some()),
                l.actions.as_ref().map(|a| a.iter().any(|a| a.action_name == crate::telemetry::STEALTH_ON)),
                l.link == LinkState::Demo,
                l.stealth_busy,
            )
        };
        card(ui, |ui| {
            ui.horizontal(|ui| {
                let t = med(if on { "Leave Stealth" } else { "Stealth" }, 16.0).color(if on { BG } else { Color32::WHITE });
                let b = Button::new(t).fill(if on { acc } else { CTRL }).min_size(vec2(170.0, 44.0));
                if ui.add_enabled(ship && !busy && (demo || on || offered != Some(false)), b).clicked() {
                    self.sh.send(Cmd::Stealth);
                }
                ui.label(dim(if demo {
                    "Demo: nothing is sent to the game"
                } else if offered == Some(false) {
                    "Your game version does not offer this action to apps"
                } else if !ship {
                    "Board a ship to use it · Ctrl+Alt+S"
                } else {
                    "Sends a single action to the game · Ctrl+Alt+S"
                }));
            });
        });
    }

    fn modules(&mut self, ui: &mut Ui) {
        let acc = self.acc();
        let mut tab = self.ctx_tab.unwrap_or(self.sh.live.read().ctx);
        ui.horizontal(|ui| {
            pick(ui, &mut tab, &Ctx::ALL.map(|c| (c, c.name())), acc);
        });
        self.ctx_tab = Some(tab);
        if self.sh.editing.load(Relaxed) {
            *self.sh.edit_ctx.lock() = Some(tab);
        }
        ui.horizontal(|ui| {
            self.edit_button(ui);
            let ask = self.confirm.as_ref().is_some_and(|(k, t)| k == "reset" && t.elapsed() < Duration::from_secs(4));
            if ui.button(if ask { "Sure? Your layout will be lost" } else { "Reset layout" }).clicked() {
                if ask {
                    self.sh.edit(|c| {
                        c.profiles.insert(tab, default_layout(tab));
                    });
                    self.confirm = None;
                } else {
                    self.confirm = Some(("reset".into(), Instant::now()));
                }
            }
        });
        ui.add_space(4.0);
        let mut list = self.sh.cfg.read().profiles[&tab].clone();
        let global = self.sh.cfg.read().glass.transparency;
        let before = list.clone();
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for k in Kind::ALL.into_iter().filter(|k| k.fits(tab)) {
                Frame::new().fill(CARD).corner_radius(14).inner_margin(Margin::symmetric(16, 10)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.push_id(k, |ui| {
                        ui.horizontal(|ui| {
                            let pos = list.iter().position(|p| p.kind == k);
                            let mut on = pos.is_some();
                            if toggle(ui, &mut on, k.name(), acc).changed() {
                                match pos {
                                    Some(i) => {
                                        list.remove(i);
                                    }
                                    None => list.push(default_layout(tab).into_iter().find(|p| p.kind == k).unwrap_or(Placement { kind: k, monitor: None, x: 0.5, y: 0.5, scale: 1.0, compact: false, transparency: None })),
                                }
                            }
                            ui.add_space(4.0);
                            ui.allocate_ui_with_layout(vec2(270.0, 34.0), Layout::top_down(Align::Min), |ui| {
                                ui.set_width(270.0);
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(k.name());
                                ui.label(dim(k.hint()));
                            });
                            if let Some(p) = list.iter_mut().find(|p| p.kind == k) {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().interact_size.x = 58.0;
                                    let mut t = p.transparency.unwrap_or(global) * 100.0;
                                    if ui.add(DragValue::new(&mut t).range(0.0..=100.0).speed(1.0).max_decimals(0).suffix("%")).on_hover_text("Transparency of this module").changed() {
                                        p.transparency = Some(t / 100.0);
                                    }
                                    ui.label(dim("Transp."));
                                    let mut s = p.scale * 100.0;
                                    if ui.add(DragValue::new(&mut s).range(50.0..=250.0).speed(1.0).max_decimals(0).suffix("%")).changed() {
                                        p.scale = s / 100.0;
                                    }
                                    ui.label(dim("Size"));
                                    if k.can_compact() {
                                        let t = if p.compact { "Compact" } else { "Normal" };
                                        if ui.button(t).clicked() {
                                            p.compact = !p.compact;
                                        }
                                    }
                                });
                            }
                        });
                    });
                });
            }
        });
        if list != before {
            self.sh.edit(|c| {
                c.profiles.insert(tab, list);
            });
        }
    }

    fn glass(&mut self, ui: &mut Ui) {
        let acc = self.acc();
        let mut g = self.sh.cfg.read().glass.clone();
        let old = g.clone();
        card(ui, |ui| {
            slider(ui, &mut g.transparency, "Transparency", "0% full glass, 100% text only · Ctrl+Alt+↑ ↓");
            slider(ui, &mut g.content, "Text opacity", "Text, bars and charts");
            slider(ui, &mut g.tint, "Darken background", "Easier to read over bright scenes");
        });
        card(ui, |ui| {
            option(ui, &mut g.refract, "Liquid glass", "Off uses a flat panel and does not capture the screen", acc);
            ui.add_enabled_ui(g.refract, |ui| {
                slider(ui, &mut g.refraction, "Refraction", "How much the edges bend the image");
                slider(ui, &mut g.blur, "Blur", "0% is clear glass");
                slider(ui, &mut g.chroma, "Edge rainbow", "Color separation");
                ui.horizontal(|ui| {
                    ui.label("Refresh rate");
                    ui.add_space(8.0);
                    pick(ui, &mut g.hz, &[(30, "30 Hz"), (60, "60 Hz"), (120, "120 Hz")], acc);
                    ui.label(dim("Lower is lighter on your GPU"));
                });
            });
        });
        ui.horizontal(|ui| {
            if ui.button("Defaults").clicked() {
                g = Glass::default();
            }
            if !self.sh.live.read().fresh() && ui.button("Preview with the demo").clicked() {
                self.sh.send(Cmd::Demo(true));
            }
        });
        g.content = g.content.max(0.2);
        if g != old {
            self.sh.edit(|c| c.glass = g);
        }
    }

    fn ship(&mut self, ui: &mut Ui) {
        let acc = self.acc();
        let mut c = self.sh.cfg.read().clone();
        let mut ch = false;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            card(ui, |ui| {
                ch |= option(ui, &mut c.brand_theme, "Brand color", "The whole app takes the color of your ship's maker", acc);
                ch |= option(ui, &mut c.boot, "Logo when you board", "Skipped if you are under fire", acc);
                ui.add_enabled_ui(c.boot, |ui| {
                    ch |= option(ui, &mut c.boot_fullscreen, "Full screen in the overlay", "", acc);
                    ui.horizontal(|ui| {
                        ui.label("Duration");
                        ch |= ui.add(Slider::new(&mut c.boot_secs, 1.0..=6.0).suffix(" s").step_by(0.1).max_decimals(1)).changed();
                    });
                });
            });
            card(ui, |ui| {
                ui.label(dim("Change a brand's color or try its logo."));
                Grid::new("brands").num_columns(4).spacing([14.0, 8.0]).show(ui, |ui| {
                    for b in BRANDS {
                        let mut rgb = c.brand_colors.get(b.id).copied().unwrap_or(b.color);
                        if ui.color_edit_button_srgb(&mut rgb).changed() {
                            c.brand_colors.insert(b.id.into(), rgb);
                            ch = true;
                        }
                        ui.label(med(b.name, 13.5).color(col(brand::legible(rgb))));
                        if ui.button("Try").clicked() {
                            self.sh.live.write().boot = Some(Boot { at: Instant::now(), brand: Some(b), ship: b.name.into(), test: true, secs: c.boot_secs });
                        }
                        if c.brand_colors.contains_key(b.id) {
                            if ui.button("Default").clicked() {
                                c.brand_colors.remove(b.id);
                                ch = true;
                            }
                        } else {
                            ui.label("");
                        }
                        ui.end_row();
                    }
                });
            });
        });
        if ch {
            self.sh.edit(|x| {
                x.brand_theme = c.brand_theme;
                x.boot = c.boot;
                x.boot_fullscreen = c.boot_fullscreen;
                x.boot_secs = c.boot_secs;
                x.brand_colors = c.brand_colors;
            });
        }
    }

    fn actions(&mut self, ui: &mut Ui) {
        ui.label(dim("Each click sends a single action to the game."));
        ui.add(TextEdit::singleline(&mut self.search).hint_text("Search: lights, gear, doors…").desired_width(320.0).margin(Margin::symmetric(12, 8)));
        let list = self.sh.live.read().actions.clone();
        let Some(list) = list.filter(|l| !l.is_empty()) else {
            card(ui, |ui| {
                ui.label(med("No actions yet", 16.0));
                ui.label(dim("Connect to the game and turn on Game Telemetry Actions in Options > Comms, FOIP, VR & Head Tracking."));
            });
            return;
        };
        let q = self.search.to_lowercase();
        let mut cats: Vec<&str> = list.iter().map(|a| a.category.as_str()).collect();
        cats.dedup();
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for cat in cats {
                let hits: Vec<_> = list.iter().filter(|a| a.category == cat && (q.is_empty() || a.action_name.to_lowercase().contains(&q) || nice(&a.action_name).contains(&q) || nice(cat).contains(&q))).collect();
                if hits.is_empty() {
                    continue;
                }
                ui.add_space(6.0);
                ui.label(med(cap(&nice(cat)), 15.0));
                ui.horizontal_wrapped(|ui| {
                    for a in hits {
                        let risky = ["eject", "self_destruct", "emergency_exit", "jettison", "v_power_set_off", "v_power_toggle", "thrusters"].iter().any(|r| a.action_name.contains(r));
                        let ask = risky && self.confirm.as_ref().is_some_and(|(k, t)| *k == a.action_name && t.elapsed() < Duration::from_secs(4));
                        let t = if ask { RichText::new(format!("Sure? {}", nice(&a.action_name))).color(AMBER) } else { RichText::new(cap(&nice(&a.action_name))) };
                        if ui.button(t).on_hover_text(&a.action_name).clicked() {
                            if risky && !ask {
                                self.confirm = Some((a.action_name.clone(), Instant::now()));
                            } else {
                                self.confirm = None;
                                self.sh.send(Cmd::Trigger(a.action_name.clone()));
                            }
                        }
                    }
                });
            }
        });
    }

    fn data(&mut self, ui: &mut Ui) {
        ui.add(TextEdit::singleline(&mut self.data_search).hint_text("Search a field").desired_width(320.0).margin(Margin::symmetric(12, 8)));
        let (f, streamer) = (self.sh.live.read().frame.clone(), self.sh.cfg.read().streamer);
        let q = self.data_search.to_lowercase();
        let rows: Vec<_> = FIELDS.iter().filter(|d| q.is_empty() || d.id.contains(&q) || d.long_label.unwrap_or(d.label).to_lowercase().contains(&q)).collect();
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, 24.0, rows.len(), |ui, r| {
            for d in &rows[r] {
                ui.horizontal(|ui| {
                    ui.set_height(24.0);
                    let (r, _) = ui.allocate_exact_size(vec2(300.0, 24.0), Sense::hover());
                    ui.painter().text(r.left_center(), Align2::LEFT_CENTER, d.long_label.unwrap_or(d.label), FontId::proportional(13.0), DIM);
                    let private = streamer && matches!(d.id, "uec" | "player_name" | "location" | "location_system" | "jurisdiction");
                    let v = if private { "Hidden".into() } else { f.as_ref().and_then(|f| d.read(f)).map_or(NO_DATA.to_string(), |v| fmt_field(d, v, Surface::Title)) };
                    ui.label(med(v, 13.5));
                });
            }
        });
    }

    fn settings(&mut self, ui: &mut Ui) {
        let acc = self.acc();
        if self.options_at.elapsed() > Duration::from_secs(10) {
            let dir = self.sh.cfg.read().game_dir.clone();
            self.options = detect::installs(dir.as_deref()).first().and_then(|d| detect::options(d));
            self.options_at = Instant::now();
        }
        let mut c = self.sh.cfg.read().clone();
        let mut ch = false;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            card(ui, |ui| {
                ui.label(med("Connection", 16.0));
                if let Some(o) = &self.options {
                    let y = |b| if b { "on" } else { "off" };
                    ui.label(dim(format!("In your game: telemetry {}, actions {}, debug info {}", y(o.enabled), y(o.actions), y(o.debug))));
                }
                ui.label(dim("The passphrase is read from the game. Paste it here only if asked."));
                ui.horizontal(|ui| {
                    ui.add(TextEdit::singleline(&mut self.pass).password(true).hint_text("Passphrase").desired_width(280.0).margin(Margin::symmetric(12, 8)));
                    if ui.add_enabled(!self.pass.trim().is_empty(), Button::new("Save")).clicked() {
                        let p = self.pass.trim().to_owned();
                        self.pass_msg = match sc_telemetry_client::Passphrase::parse(&p) {
                            Ok(Some(_)) => match detect::save_pass(Some(&p)) {
                                Ok(()) => {
                                    *self.sh.pass.lock() = Some(p);
                                    self.sh.send(Cmd::Reconnect);
                                    self.pass.clear();
                                    "Saved and encrypted on your PC".into()
                                }
                                Err(e) => e.to_string(),
                            },
                            _ => "That passphrase has characters the game does not accept".into(),
                        };
                    }
                    if self.sh.pass.lock().is_some() && ui.button("Use the game's").clicked() {
                        let _ = detect::save_pass(None);
                        *self.sh.pass.lock() = None;
                        self.sh.send(Cmd::Reconnect);
                        self.pass_msg = "It will be read from the game".into();
                    }
                });
                if !self.pass_msg.is_empty() {
                    ui.label(dim(&self.pass_msg));
                }
                ui.horizontal(|ui| {
                    ui.label("Address");
                    ui.add(TextEdit::singleline(&mut self.addr).desired_width(180.0).margin(Margin::symmetric(12, 8)));
                    ui.label("Game folder");
                    ui.add(TextEdit::singleline(&mut self.folder).hint_text("Automatic").desired_width(230.0).margin(Margin::symmetric(12, 8)));
                });
                let folder = (!self.folder.trim().is_empty()).then(|| self.folder.trim().to_owned());
                let addr = self.addr.trim().to_owned();
                if (addr != c.addr || folder != c.game_dir) && !addr.is_empty() && ui.button("Apply and reconnect").clicked() {
                    self.sh.edit(|x| {
                        x.addr = addr.clone();
                        x.game_dir = folder.clone();
                    });
                    (c.addr, c.game_dir) = (addr, folder);
                    self.sh.send(Cmd::Reconnect);
                }
            });
            card(ui, |ui| {
                ui.label(med("Window", 16.0));
                ui.label(dim("Send the dashboard to a monitor."));
                let ms = monitors();
                ui.horizontal_wrapped(|ui| {
                    for (i, (_, f, main)) in ms.iter().enumerate() {
                        let t = format!("{} · {}×{}{}", i + 1, f.right - f.left, f.bottom - f.top, if *main { " · main" } else { "" });
                        if ui.button(t).clicked() {
                            self.move_to(ui.ctx(), i);
                        }
                    }
                });
            });
            card(ui, |ui| {
                ui.label(med("Overlay and privacy", 16.0));
                ch |= option(ui, &mut c.auto_hide, "Show only what applies", "Quantum shows when jumping, landing when descending", acc);
                ch |= option(ui, &mut c.hide_in_menus, "Hide in menus and loading screens", "", acc);
                ch |= option(ui, &mut c.hotkeys, "Keyboard shortcuts", "Only the ones below", acc);
                ch |= option(ui, &mut c.streamer, "Streamer mode", "Hides money, location and name everywhere", acc);
                ch |= option(ui, &mut c.hide_from_capture, "Hide the overlay from OBS and screenshots", "You see it, your stream does not", acc);
            });
            card(ui, |ui| {
                ui.label(med("Shortcuts", 16.0));
                Grid::new("keys").num_columns(2).spacing([24.0, 6.0]).show(ui, |ui| {
                    for (k, d) in [("F11", "Full screen"), ("Ctrl+Alt+O", "Overlay on or off"), ("Ctrl+Alt+E", "Arrange the overlay (Esc to finish)"), ("Ctrl+Alt+M", "Full, minimal or alerts only"), ("Ctrl+Alt+S", "Stealth"), ("Ctrl+Alt+↑ ↓", "Overlay transparency")] {
                        ui.label(med(k, 13.5));
                        ui.label(dim(d));
                        ui.end_row();
                    }
                });
            });
            card(ui, |ui| {
                ui.label(med(format!("StatsCitizen {}", env!("CARGO_PKG_VERSION")), 16.0));
                ui.label(dim("Independent project. Not endorsed or supported by RSI or Cloud Imperium Games."));
                ui.label(dim("Your data stays on this PC. Uses the Star Citizen SDK under its terms for free projects."));
                if ui.button("Quit").clicked() {
                    self.sh.quit.store(true, Relaxed);
                }
            });
        });
        if ch {
            self.sh.edit(|x| {
                x.auto_hide = c.auto_hide;
                x.hide_in_menus = c.hide_in_menus;
                x.hotkeys = c.hotkeys;
                x.streamer = c.streamer;
                x.hide_from_capture = c.hide_from_capture;
            });
        }
    }

    pub fn paint(&mut self, ctx: &Context) {
        let acc = self.acc();
        if !self.placed {
            self.placed = true;
            self.place(ctx);
        }
        self.remember();
        if ctx.input(|i| i.key_pressed(Key::F11)) || self.full && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.toggle_full(ctx);
        }
        ctx.style_mut(|s| {
            s.visuals.selection.bg_fill = acc.gamma_multiply(0.85);
            s.visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
        });
        if !self.full {
        SidePanel::left("nav").exact_width(168.0).resizable(false).show_separator_line(false).frame(Frame::new().fill(SIDE).inner_margin(14)).show(ctx, |ui| {
            ui.add_space(6.0);
            ui.label(med("StatsCitizen", 17.0));
            ui.add_space(14.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            for (p, n) in PAGES {
                let on = self.page == p;
                let t = RichText::new(n).color(if on { Color32::WHITE } else { DIM });
                if ui.add(Button::new(t).fill(if on { CTRL } else { Color32::TRANSPARENT }).min_size(vec2(140.0, 34.0)).right_text("")).clicked() {
                    self.page = p;
                    self.tab = 0;
                }
            }
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                let (t, _, c) = self.status();
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(10.0, 18.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 4.0, c);
                    ui.label(dim(t));
                });
            });
        });
        }
        CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(if self.page == Page::Live { 14 } else { 22 })).show(ctx, |ui| {
            glow(ui.painter(), ui.max_rect().expand(22.0), acc);
            if self.page != Page::Live {
                ui.label(med(PAGES.iter().find(|p| p.0 == self.page).unwrap().1, 22.0));
                ui.add_space(6.0);
            }
            match self.page {
                Page::Live => self.live(ui),
                Page::Session => {
                    let s = self.sh.live.read().session.clone();
                    self.detail(ui, &s)
                }
                Page::History => self.history(ui),
                Page::Overlay => self.overlay(ui),
                Page::Brands => self.ship(ui),
                Page::Actions => self.actions(ui),
                Page::Data => self.data(ui),
                Page::Settings => self.settings(ui),
            }
        });
        // Respuesta del juego, también visible aquí.
        let toast = self.sh.live.read().toast.clone();
        if let Some((at, t, ok)) = toast.filter(|t| t.0.elapsed() < Duration::from_secs(3)) {
            let _ = at;
            Area::new(Id::new("aviso")).anchor(Align2::CENTER_BOTTOM, vec2(80.0, -20.0)).show(ctx, |ui| {
                Frame::new().fill(CTRL).corner_radius(18).inner_margin(Margin::symmetric(18, 10)).show(ui, |ui| {
                    ui.label(RichText::new(t).color(if ok { Color32::WHITE } else { AMBER }));
                });
            });
        }
    }
    pub fn go(&mut self, n: usize) {
        self.page = PAGES[n].0;
    }
}

fn day(ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Local.timestamp_millis_opt(ms).single().map_or(String::new(), |t| t.format("%a %b %-d, %Y · %H:%M").to_string())
}
fn nice(s: &str) -> String {
    s.trim_start_matches("v_").replace('_', " ").to_lowercase()
}
fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if std::mem::take(&mut self.start_hidden) {
            hide(&self.sh);
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            hide(&self.sh);
            self.sh.live.write().say("StatsCitizen is still running next to the clock", true);
        }
        self.paint(ctx);
        if self.sh.quit.load(Relaxed) {
            // Lo normal es que cierre el hilo del overlay; si ese hilo falló, se cierra aquí.
            let _ = self.sh.cfg.read().save();
            let _ = self.sh.live.read().real().save();
            std::process::exit(0);
        }
        let seen = self.hwnd().is_none_or(|h| unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() });
        let ms = if !seen { 1000 } else if self.page == Page::Live && self.dash.moving { 30 } else { 100 };
        ctx.request_repaint_after(Duration::from_millis(ms));
    }
}
