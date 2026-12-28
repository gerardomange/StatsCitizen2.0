//! Estado vivo: último cuadro, contexto, alertas y métricas de la sesión.
use crate::{
    brand,
    config::Config,
    session::{now_ms, Note, Session},
};
use parking_lot::{Mutex, RwLock};
use sc_telemetry_proto::v1::{self as pb, vehicle_annunciator::AnnunciatorState as Ann};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

pub type Frame = pb::TelemetryStreamResponse;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Debug, Hash)]
pub enum Ctx {
    Ship,
    OnFoot,
    Ground,
    Crew,
}
impl Ctx {
    pub const ALL: [Ctx; 4] = [Ctx::Ship, Ctx::OnFoot, Ctx::Ground, Ctx::Crew];
    pub fn name(self) -> &'static str {
        match self {
            Ctx::Ship => "Pilot",
            Ctx::OnFoot => "On foot",
            Ctx::Ground => "Vehicle",
            Ctx::Crew => "Crew",
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum LinkState {
    Searching(String),
    NeedPass,
    BadPass,
    Live,
    Stale,
    Demo,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Sev {
    Warn,
    Danger,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Alert {
    pub id: &'static str,
    pub title: String,
    pub detail: String,
    pub sev: Sev,
}

#[derive(Clone)]
pub struct Boot {
    pub at: Instant,
    pub brand: Option<&'static brand::Brand>,
    pub ship: String,
    /// Prueba pedida desde la app: se ve aunque no haya datos.
    pub test: bool,
    pub secs: f32,
}

pub struct Live {
    pub frame: Option<Arc<Frame>>,
    pub at: Instant,
    pub link: LinkState,
    pub contract: Option<Arc<pb::ContractDetails>>,
    pub actions: Option<Arc<[pb::TriggerableAction]>>,
    pub ctx: Ctx,
    pub in_game: bool,
    pub brand: Option<&'static brand::Brand>,
    pub boot: Option<Boot>,
    pub alerts: Vec<Alert>,
    pub speed: VecDeque<f32>,
    pub g: VecDeque<f32>,
    pub fps: VecDeque<f32>,
    pub session: Session,
    /// La sesión de verdad, guardada mientras corre la demo.
    parked: Option<Session>,
    seen: Option<Instant>,
    uec_seen: i64,
    /// Fracción de hidrógeno por segundo, suavizada.
    pub h2_burn: f32,
    pub toast: Option<(Instant, String, bool)>,
    pub stealth_busy: bool,
    fuel_mark: Option<(Instant, f32)>,
    last_ship: Option<(String, Instant)>,
    qt_was: i32,
    seq: Option<u64>,
}
impl Default for Live {
    fn default() -> Self {
        Self {
            frame: None,
            at: Instant::now(),
            link: LinkState::Searching("Looking for the game".into()),
            contract: None,
            actions: None,
            ctx: Ctx::OnFoot,
            in_game: false,
            brand: None,
            boot: None,
            alerts: vec![],
            speed: VecDeque::new(),
            g: VecDeque::new(),
            fps: VecDeque::new(),
            session: Session::default(),
            parked: None,
            seen: None,
            uec_seen: 0,
            h2_burn: 0.0,
            toast: None,
            stealth_busy: false,
            fuel_mark: None,
            last_ship: None,
            qt_was: 0,
            seq: None,
        }
    }
}

fn push(q: &mut VecDeque<f32>, v: f32, cap: usize) {
    if q.len() >= cap {
        q.pop_front();
    }
    q.push_back(if v.is_finite() { v } else { 0.0 });
}

pub fn vehicle(f: &Frame) -> Option<&pb::VehicleState> {
    f.vehicle.as_ref()?.state.as_ref()
}
pub fn instruments(f: &Frame) -> Option<&pb::VehicleFlightInstruments> {
    vehicle(f)?.flight.as_ref()?.instruments.as_ref()
}
pub fn flight_state(f: &Frame) -> Option<&pb::VehicleFlightState> {
    vehicle(f)?.flight.as_ref()?.state.as_ref()
}
pub fn actor_state(f: &Frame) -> Option<&pb::ActorState> {
    f.actor.as_ref()?.state.as_ref()
}
pub fn vitals(f: &Frame) -> Option<&pb::ActorVitals> {
    f.actor.as_ref()?.vitals.as_ref()
}
pub fn mode(f: &Frame) -> Option<pb::VehicleMasterMode> {
    Some(vehicle(f)?.master_mode.as_ref()?.mode())
}
/// Fracción de un medidor; `None` si el máximo no sirve.
pub fn ratio(g: Option<&pb::Gauge>) -> Option<f32> {
    let g = g?;
    (g.max > 0.0).then(|| (g.current / g.max).clamp(0.0, 1.0))
}
/// El juego manda valores enormes cuando no hay suelo cerca.
pub fn sane_alt(v: f32) -> Option<f32> {
    (v.is_finite() && v.abs() < 1_000_000.0).then_some(v)
}

pub fn context(f: &Frame) -> Ctx {
    if let Some(v) = vehicle(f) {
        return match v.r#type() {
            pb::VehicleType::Spaceship | pb::VehicleType::Unspecified => Ctx::Ship,
            _ => Ctx::Ground,
        };
    }
    let seated = actor_state(f).is_some_and(|a| a.locomotion() == pb::ActorLocomotionState::Seated);
    if f.turret.is_some() || seated {
        Ctx::Crew
    } else {
        Ctx::OnFoot
    }
}

pub fn ann_sev(s: i32) -> Option<Sev> {
    match Ann::try_from(s) {
        Ok(Ann::MajorFlashing | Ann::MajorOn) => Some(Sev::Danger),
        Ok(Ann::MinorFlashing | Ann::MinorOn) => Some(Sev::Warn),
        _ => None,
    }
}

pub fn alerts(f: &Frame) -> Vec<Alert> {
    let mut out = Vec::new();
    let mut add = |id, title: &str, detail: String, sev| out.push(Alert { id, title: title.into(), detail, sev });
    if let Some(v) = vehicle(f) {
        if let Some(a) = &v.annunciators {
            if ann_sev(a.misl).is_some() {
                add("misl", "Incoming missile", String::new(), Sev::Danger);
            }
            if ann_sev(a.hit).is_some() {
                add("hit", "Taking hits", String::new(), Sev::Danger);
            }
            if let Some(s) = ann_sev(a.prox) {
                add("prox", "Proximity", String::new(), s);
            }
        }
        if let Some(s) = &v.shields {
            // Sin escudos por estar apagados no es una emergencia.
            let on = v.power.as_ref().is_none_or(|p| p.shield_generators);
            if on && s.level < 0.25 {
                add("shield", "Shields low", format!("{:.0}%", s.level * 100.0), if s.level < 0.08 { Sev::Danger } else { Sev::Warn });
            }
        }
        if let Some(h) = v.health.filter(|h| *h < 0.5) {
            add("hull", "Hull damaged", format!("{:.0}%", h * 100.0), if h < 0.25 { Sev::Danger } else { Sev::Warn });
        }
        if let Some(i) = instruments(f) {
            if v.r#type() != pb::VehicleType::Ground && i.hydrogen_fuel < 0.2 {
                add("h2", "Hydrogen low", format!("{:.0}%", i.hydrogen_fuel * 100.0), if i.hydrogen_fuel < 0.08 { Sev::Danger } else { Sev::Warn });
            }
            let fs = flight_state(f);
            let landed = fs.is_some_and(|s| s.is_landed);
            // Radar en 0 exacto también puede significar "sin lectura".
            if let (Some(r), false) = (sane_alt(i.radar_altitude).filter(|r| *r > 0.0), landed) {
                if r < 300.0 && i.vertical_speed_indicator < -20.0 {
                    add("sink", "Sink rate", format!("{:.0} m/s", i.vertical_speed_indicator), Sev::Danger);
                } else if r < 60.0 && i.speed < 40.0 && i.vertical_speed_indicator < -0.5 && fs.and_then(|s| s.gear).is_some_and(|g| g == pb::VehicleComponentDeploymentState::Retracted as i32) {
                    add("gear", "Gear up", format!("{r:.0} m"), Sev::Warn);
                }
            }
        }
    }
    if let Some(v) = vitals(f) {
        if let Some(o) = ratio(v.oxygen.as_ref()).filter(|o| *o < 0.3) {
            add("o2", "Oxygen low", format!("{:.0}%", o * 100.0), if o < 0.12 { Sev::Danger } else { Sev::Warn });
        }
        if let Some(h) = ratio(v.health.as_ref()).filter(|h| *h < 0.35) {
            add("hp", "Health low", format!("{:.0}%", h * 100.0), if h < 0.15 { Sev::Danger } else { Sev::Warn });
        }
    }
    out.sort_by(|a, b| b.sev.cmp(&a.sev));
    out
}

impl Live {
    pub fn fresh(&self) -> bool {
        matches!(self.link, LinkState::Live | LinkState::Demo) && self.frame.is_some()
    }

    pub fn ingest(&mut self, f: Arc<Frame>, now: Instant, cfg: &Config) {
        // Un número de secuencia repetido es el mismo cuadro: no cuenta como dato fresco.
        let seq = f.header.as_ref().map(|h| h.sequence);
        if seq.is_some() && seq == self.seq {
            return;
        }
        self.seq = seq;
        self.at = now;
        self.in_game = f.game.as_ref().is_none_or(|g| g.state() == pb::GameState::InGame);
        let prev = self.ctx;
        self.ctx = context(&f);
        self.alerts = alerts(&f);
        let ms = now_ms();
        let dt = self.seen.replace(now).map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f64().min(2.0));
        if self.in_game {
            self.session.touch(ms);
            match vehicle(&f) {
                Some(v) if !v.class_name.is_empty() => self.session.fly(&v.class_name, &v.name, dt),
                _ if self.ctx == Ctx::OnFoot => self.session.foot_secs += dt,
                _ => {}
            }
        }

        if let Some(v) = vehicle(&f) {
            let b = brand::find(&v.class_name, &v.manufacturer);
            let new_ship = self.last_ship.as_ref().is_none_or(|(c, t)| *c != v.class_name || now.duration_since(*t) > Duration::from_secs(120));
            let boarded = !matches!(prev, Ctx::Ship | Ctx::Ground) || self.frame.as_ref().is_none_or(|p| vehicle(p).is_none_or(|p| p.class_name != v.class_name));
            let danger = self.alerts.iter().any(|a| matches!(a.id, "misl" | "hit"));
            if boarded && self.in_game && !v.class_name.is_empty() {
                if new_ship {
                    self.session.note(ms, Note::Ship, v.name.clone(), "Boarded");
                }
                if cfg.boot && !danger {
                    let secs = if new_ship { cfg.boot_secs } else { 0.8 };
                    self.boot = Some(Boot { at: now, brand: b, ship: v.name.clone(), secs, test: false });
                }
            } else if danger {
                self.boot = None;
            }
            self.brand = b;
            self.last_ship = Some((v.class_name.clone(), now));
        } else {
            self.brand = None;
            self.boot = None;
            self.h2_burn = 0.0;
            self.fuel_mark = None;
        }

        if let Some(i) = instruments(&f) {
            push(&mut self.speed, i.speed, 200);
            self.session.top_speed = self.session.top_speed.max(i.speed);
            if let Some(g) = &i.g_meter {
                push(&mut self.g, g.current, 200);
                self.session.max_g = self.session.max_g.max(g.current.abs());
            }
            match self.fuel_mark {
                Some((t, v)) if i.hydrogen_fuel <= v + 0.0005 => {
                    let dt = now.duration_since(t).as_secs_f32();
                    if dt >= 5.0 {
                        let rate = ((v - i.hydrogen_fuel) / dt).max(0.0);
                        self.h2_burn = if self.h2_burn == 0.0 { rate } else { self.h2_burn * 0.7 + rate * 0.3 };
                        self.fuel_mark = Some((now, i.hydrogen_fuel));
                    }
                }
                _ => {
                    self.fuel_mark = Some((now, i.hydrogen_fuel));
                    self.h2_burn = 0.0;
                }
            }
        }
        if let Some(d) = f.game.as_ref().and_then(|g| g.debug.as_ref()) {
            push(&mut self.fps, d.fps, 200);
        }
        let q = vehicle(&f).and_then(|v| v.quantum_travel.as_ref());
        let qt = q.map_or(0, |q| q.state);
        let travel = pb::QuantumTravelState::Traveling as i32;
        if qt == travel && self.qt_was != travel {
            self.session.jumps += 1;
            let to = q.and_then(|q| q.destination.as_ref()).map_or("Quantum travel", |d| &d.display_name).to_owned();
            self.session.note(ms, Note::Travel, to, "Quantum jump");
        }
        self.qt_was = qt;
        for e in f.events.iter().flat_map(|e| &e.events) {
            use pb::game_event::GameEventType as G;
            match e.r#type() {
                G::ActorDead => {
                    self.session.deaths += 1;
                    self.session.note(ms, Note::Bad, "You died", "");
                }
                G::ActorDowned => self.session.note(ms, Note::Bad, "You went down", ""),
                _ => {}
            }
        }
        // Fuera de partida el saldo puede venir a medias.
        if let Some(u) = actor_state(&f).map(|a| a.uec_balance).filter(|u| *u > 0 && self.in_game) {
            // Un valor suelto entre dos cuadros no es un movimiento.
            if u == self.uec_seen {
                self.session.balance(ms, u);
            }
            self.uec_seen = u;
        }
        self.frame = Some(f);
    }

    pub fn real(&self) -> &Session {
        self.parked.as_ref().unwrap_or(&self.session)
    }
    pub fn real_mut(&mut self) -> &mut Session {
        self.parked.as_mut().unwrap_or(&mut self.session)
    }
    pub fn demo(&mut self, on: bool) {
        if on && self.parked.is_none() {
            self.parked = Some(std::mem::replace(&mut self.session, crate::demo::session()));
        } else if !on {
            if let Some(s) = self.parked.take() {
                self.session = s;
            }
        }
    }
    pub fn drop_frame(&mut self) {
        self.seen = None;
        self.uec_seen = 0;
        self.frame = None;
        self.seq = None;
        self.alerts.clear();
        self.brand = None;
        self.boot = None;
        self.contract = None;
        self.in_game = false;
        self.ctx = Ctx::OnFoot;
    }
    pub fn say(&mut self, text: impl Into<String>, ok: bool) {
        self.toast = Some((Instant::now(), text.into(), ok));
    }
}

pub enum Cmd {
    /// Una pulsación del usuario = una acción. Solo la UI, el atajo o el botón la mandan.
    Trigger(String),
    Stealth,
    Reconnect,
    Demo(bool),
}

pub struct Shared {
    pub cfg: RwLock<Config>,
    pub cfg_rev: AtomicU64,
    pub live: RwLock<Live>,
    pub editing: AtomicBool,
    /// Perfil que se edita; None = el de lo que estás haciendo.
    pub edit_ctx: Mutex<Option<Ctx>>,
    pub quit: AtomicBool,
    pub open_ui: AtomicBool,
    pub pass: Mutex<Option<String>>,
    pub tx: tokio::sync::mpsc::UnboundedSender<Cmd>,
    pub ui_ctx: Mutex<Option<eframe::egui::Context>>,
    pub ui_hwnd: AtomicU64,
    /// Sesiones guardadas, la más nueva primero.
    pub history: RwLock<Vec<Session>>,
}
impl Shared {
    pub fn new(cfg: Config) -> (Arc<Self>, tokio::sync::mpsc::UnboundedReceiver<Cmd>) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        (
            Arc::new(Self {
                cfg: RwLock::new(cfg),
                cfg_rev: AtomicU64::new(1),
                live: RwLock::new(Live::default()),
                editing: AtomicBool::new(false),
                edit_ctx: Mutex::new(None),
                quit: AtomicBool::new(false),
                open_ui: AtomicBool::new(false),
                pass: Mutex::new(None),
                tx,
                ui_ctx: Mutex::new(None),
                ui_hwnd: AtomicU64::new(0),
                history: RwLock::new(vec![]),
            }),
            rx,
        )
    }
    pub fn edit(&self, f: impl FnOnce(&mut Config)) {
        f(&mut self.cfg.write());
        self.touch();
    }
    pub fn touch(&self) {
        self.cfg_rev.fetch_add(1, Ordering::Relaxed);
        if let Some(c) = &*self.ui_ctx.lock() {
            c.request_repaint();
        }
    }
    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }
    pub fn accent(&self) -> brand::Rgb {
        let brand = self.live.read().brand;
        accent_of(&self.cfg.read(), brand)
    }
}
pub fn accent_of(cfg: &Config, b: Option<&brand::Brand>) -> brand::Rgb {
    match b {
        Some(b) if cfg.brand_theme => brand::legible(cfg.brand_colors.get(b.id).copied().unwrap_or(b.color)),
        _ => [1.0, 1.0, 1.0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    fn ids(f: &Frame) -> Vec<&'static str> {
        alerts(f).iter().map(|a| a.id).collect()
    }
    #[test]
    fn boards_ship_once_and_takes_brand() {
        let cfg = Config::default();
        let mut l = Live::default();
        let t = Instant::now();
        l.ingest(Arc::new(demo::on_foot(1, 0.0)), t, &cfg);
        assert_eq!((l.ctx, l.brand.is_none(), l.boot.is_none()), (Ctx::OnFoot, true, true));
        l.ingest(Arc::new(demo::flying(2, 1.0)), t, &cfg);
        assert_eq!(l.brand.unwrap().id, "origin");
        let first = l.boot.clone().unwrap();
        l.ingest(Arc::new(demo::flying(3, 1.1)), t + Duration::from_millis(50), &cfg);
        assert_eq!(l.boot.as_ref().unwrap().at, first.at);
        l.ingest(Arc::new(demo::on_foot(4, 2.0)), t + Duration::from_secs(1), &cfg);
        assert!(l.brand.is_none());
        l.ingest(Arc::new(demo::flying(5, 3.0)), t + Duration::from_secs(2), &cfg);
        assert!(l.boot.unwrap().secs < 1.0);
    }
    #[test]
    fn missile_skips_boot() {
        let mut f = demo::flying(1, 0.0);
        f.vehicle.as_mut().unwrap().state.as_mut().unwrap().annunciators.as_mut().unwrap().misl = Ann::MajorFlashing as i32;
        assert_eq!(ids(&f), ["misl"]);
        let mut l = Live::default();
        l.ingest(Arc::new(f), Instant::now(), &Config::default());
        assert!(l.boot.is_none() && l.brand.is_some());
    }
    #[test]
    fn empty_frame_has_no_alerts() {
        assert!(alerts(&Frame::default()).is_empty());
        assert_eq!(context(&Frame::default()), Ctx::OnFoot);
    }
    #[test]
    fn repeated_sequence_is_not_fresh() {
        let mut l = Live::default();
        let t = Instant::now();
        l.ingest(Arc::new(demo::flying(9, 0.0)), t, &Config::default());
        l.ingest(Arc::new(demo::flying(9, 0.0)), t + Duration::from_secs(9), &Config::default());
        assert_eq!(l.at, t);
    }
}
