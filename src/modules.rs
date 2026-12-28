//! Los módulos del overlay.
use crate::{
    paint::*,
    session::{Note, Status},
    state::{self, ann_sev, Ctx, Frame, Live, Sev},
};
use sc_telemetry_proto::v1::{self as pb, VehicleComponentDeploymentState as Dep, VehicleMasterMode as Mm};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Debug)]
pub enum Kind {
    Speed,
    Altitude,
    Heading,
    GForce,
    Shields,
    Fuel,
    Boost,
    Quantum,
    Ship,
    Warnings,
    Power,
    Ifcs,
    Weapons,
    Vitals,
    Environment,
    Location,
    Contract,
    Session,
    Performance,
    Landing,
    Alerts,
    Stealth,
    Money,
    Contracts,
    Ledger,
    Activity,
    Ships,
}
use Kind::*;
impl Kind {
    pub const ALL: [Kind; 27] = [
        Speed, Altitude, Heading, GForce, Shields, Fuel, Boost, Quantum, Ship, Warnings, Power, Ifcs, Weapons, Vitals, Environment, Location, Contract, Session, Performance, Landing, Alerts, Stealth, Money, Contracts, Ledger, Activity, Ships,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Speed => "Speed",
            Altitude => "Altitude",
            Heading => "Heading",
            GForce => "G-Force",
            Shields => "Shields and hull",
            Fuel => "Fuel",
            Boost => "Boost",
            Quantum => "Quantum",
            Ship => "Ship",
            Warnings => "Warnings",
            Power => "Power",
            Ifcs => "Flight assists",
            Weapons => "Weapons",
            Vitals => "Vitals",
            Environment => "Environment",
            Location => "Location",
            Contract => "Tracked contract",
            Session => "Session",
            Performance => "Performance",
            Landing => "Landing",
            Alerts => "Alerts",
            Stealth => "Stealth",
            Money => "Money",
            Contracts => "Contracts",
            Ledger => "Transactions",
            Activity => "Activity",
            Ships => "Time per ship",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Speed => "m/s, trend and boost",
            Altitude => "Altitude, radar and vertical speed",
            Heading => "Compass tape",
            GForce => "Current G, peak and trace",
            Shields => "Shield per face and hull",
            Fuel => "Hydrogen and quantum",
            Boost => "Reserve and output",
            Quantum => "Destination, arrival and distance",
            Ship => "Mode, gear, VTOL, doors and lights",
            Warnings => "Failing systems",
            Power => "Systems that are on",
            Ifcs => "Flight settings",
            Weapons => "Group, ready guns and countermeasures",
            Vitals => "Health, oxygen, food and water",
            Environment => "Air, temperature and gravity",
            Location => "Place, law and armistice",
            Contract => "Objective and time left",
            Session => "Time, contracts, deaths and jumps",
            Performance => "FPS, ping and server",
            Landing => "Height, descent and gear",
            Alerts => "Missile, hits, fuel",
            Stealth => "Stealth mode button",
            Money => "Earned, spent and per hour",
            Contracts => "Accepted, done and failed this session",
            Ledger => "Every balance change and its reason",
            Activity => "What happened, in order",
            Ships => "How long you flew each ship",
        }
    }
    pub fn size(self, compact: bool) -> (f32, f32) {
        if compact && self.can_compact() {
            return (172.0, 66.0);
        }
        match self {
            Speed | Altitude => (256.0, 118.0),
            Heading => (380.0, 70.0),
            GForce => (208.0, 126.0),
            Shields => (216.0, 216.0),
            Fuel => (256.0, 118.0),
            Boost => (256.0, 84.0),
            Quantum => (340.0, 138.0),
            Ship => (256.0, 182.0),
            Warnings => (256.0, 130.0),
            Power => (256.0, 150.0),
            Ifcs => (280.0, 172.0),
            Weapons => (256.0, 138.0),
            Vitals => (256.0, 188.0),
            Environment => (256.0, 138.0),
            Location => (300.0, 116.0),
            Contract => (320.0, 134.0),
            Session => (256.0, 178.0),
            Performance => (256.0, 164.0),
            Landing => (256.0, 154.0),
            Alerts => (340.0, 62.0),
            Stealth => (196.0, 62.0),
            Money => (280.0, 186.0),
            Contracts => (320.0, 190.0),
            Ledger => (320.0, 190.0),
            Activity => (320.0, 190.0),
            Ships => (280.0, 150.0),
        }
    }
    pub fn can_compact(self) -> bool {
        !matches!(self, Heading | Alerts | Stealth | Warnings | Contracts | Ledger | Activity | Ships)
    }
    /// Listas: aprovechan todo el alto que les den.
    pub fn grows(self) -> bool {
        matches!(self, Contracts | Ledger | Activity | Ships | Money)
    }
    pub fn fits(self, c: Ctx) -> bool {
        match self {
            Vitals | Environment | Location | Contract | Session | Performance | Alerts | Money | Contracts | Ledger | Activity | Ships => true,
            Weapons => c != Ctx::OnFoot,
            _ => matches!(c, Ctx::Ship | Ctx::Ground),
        }
    }
}

pub struct Env<'a> {
    pub live: &'a Live,
    pub f: &'a Frame,
    pub acc: Col,
    pub streamer: bool,
    pub t: f32,
    pub hover: bool,
}

/// ¿Tiene algo que decir ahora? Se usa para ocultarlo solo.
pub fn relevant(k: Kind, e: &Env) -> bool {
    let v = state::vehicle(e.f);
    let fl = v.and_then(|v| v.flight.as_ref());
    match k {
        Speed | Altitude | Heading | Fuel | Boost => fl.is_some_and(|f| f.instruments.is_some()),
        GForce => state::instruments(e.f).is_some_and(|i| i.g_meter.is_some()),
        Shields => v.is_some_and(|v| v.shields.is_some() || v.health.is_some()),
        Ship | Stealth => v.is_some(),
        Power => v.is_some_and(|v| v.power.is_some()),
        Ifcs => fl.is_some_and(|f| f.settings.is_some()),
        Weapons => e.f.weapons.is_some(),
        Quantum => v.and_then(|v| v.quantum_travel.as_ref()).is_some_and(|q| matches!(q.state(), pb::QuantumTravelState::Aligning | pb::QuantumTravelState::Traveling | pb::QuantumTravelState::Cooldown)),
        Warnings => !warnings(e.f).is_empty(),
        Vitals => state::vitals(e.f).is_some(),
        Environment => e.f.actor.as_ref().is_some_and(|a| a.environment.is_some()),
        Location => state::actor_state(e.f).is_some_and(|a| a.location.is_some()),
        Contract => e.live.contract.is_some(),
        Session | Money => true,
        Contracts => !e.live.session.contracts.is_empty() || e.live.contract.is_some(),
        Ledger => !e.live.session.money.is_empty(),
        Activity => !e.live.session.feed.is_empty(),
        Ships => !e.live.session.ships.is_empty(),
        Performance => e.f.game.as_ref().is_some_and(|g| g.debug.is_some()),
        Landing => {
            let (Some(i), Some(s)) = (state::instruments(e.f), state::flight_state(e.f)) else { return false };
            let gear = matches!(s.gear.and_then(|g| Dep::try_from(g).ok()), Some(Dep::Deployed | Dep::Deploying));
            !s.is_landed && state::sane_alt(i.radar_altitude).is_some_and(|r| r > 0.0 && r < if gear { 800.0 } else { 250.0 }) && i.speed < 150.0 && (gear || i.vertical_speed_indicator < -1.0)
        }
        Alerts => !e.live.alerts.is_empty(),
    }
}

fn warnings(f: &Frame) -> Vec<(&'static str, Sev)> {
    let Some(a) = state::vehicle(f).and_then(|v| v.annunciators.as_ref()) else { return vec![] };
    [
        ("Power", a.pwr),
        ("Weapons", a.wpn),
        ("Thrusters", a.thr),
        ("Shields", a.shld),
        ("Cooling", a.cool),
        ("Quantum", a.qdrv),
        ("Radar", a.radr),
        ("Proximity", a.prox),
        ("Impact", a.hit),
        ("Missile", a.misl),
    ]
    .into_iter()
    .filter_map(|(n, s)| Some((n, ann_sev(s)?)))
    .collect()
}

pub const NONE: &str = "—";

pub fn thousands(v: i64) -> String {
    let s = v.unsigned_abs().to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            o.push(',');
        }
        o.push(c);
    }
    if v < 0 {
        format!("−{o}")
    } else {
        o
    }
}
pub fn signed(v: i64) -> String {
    if v > 0 {
        format!("+{}", thousands(v))
    } else {
        thousands(v)
    }
}
pub fn dist(m: f64) -> (String, &'static str) {
    let a = m.abs();
    if !m.is_finite() {
        (NONE.into(), "")
    } else if a < 1e4 {
        (thousands(m.round() as i64), "m")
    } else if a < 1e6 {
        (format!("{:.1}", m / 1e3), "km")
    } else if a < 1e9 {
        (format!("{:.1}", m / 1e6), "Mm")
    } else {
        (format!("{:.2}", m / 1e9), "Gm")
    }
}
fn speed_txt(v: f32) -> (String, &'static str) {
    if !v.is_finite() {
        (NONE.into(), "")
    } else if v < 1e4 {
        (format!("{v:.0}"), "m/s")
    } else if v < 1e6 {
        (format!("{:.1}", v / 1e3), "km/s")
    } else {
        (format!("{:.1}", v / 1e6), "Mm/s")
    }
}
pub fn clock(s: f32) -> String {
    if !s.is_finite() {
        return NONE.into();
    }
    let s = s.max(0.0).ceil() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
pub fn clock_hm(s: i64) -> String {
    let m = s.max(0) / 60;
    if m >= 60 { format!("{}h {:02}m", m / 60, m % 60) } else { format!("{m}m") }
}
/// Hora local de un momento UTC.
pub fn hhmm(ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Local.timestamp_millis_opt(ms).single().map_or(NONE.into(), |t| t.format("%H:%M").to_string())
}
fn pct(v: f32) -> String {
    format!("{:.0}", (v * 100.0).clamp(0.0, 100.0))
}
fn level(v: f32, ok: Col) -> Col {
    if v < 0.12 {
        RED
    } else if v < 0.3 {
        AMBER
    } else {
        ok
    }
}
fn mode_name(f: &Frame) -> &'static str {
    match state::mode(f) {
        Some(Mm::Navigation) => "NAV",
        Some(Mm::Scm) => "SCM",
        Some(Mm::Stealth) => "Stealth",
        _ => NONE,
    }
}
fn dep(v: Option<i32>) -> (&'static str, bool) {
    match v.and_then(|v| Dep::try_from(v).ok()) {
        Some(Dep::Deployed) => ("Down", true),
        Some(Dep::Deploying) => ("Lowering", true),
        Some(Dep::Retracting) => ("Raising", false),
        Some(Dep::Retracted) => ("Up", false),
        _ => (NONE, false),
    }
}

const P: f32 = 20.0;
const DIM: Col = white(0.72);

fn head(c: &mut Gfx, w: f32, l: &str, r: Option<(&str, Col)>) {
    c.text(P, 30.0, l, 13.0, W::Reg, Al::L, DIM);
    if let Some((r, col)) = r {
        c.text(w - P, 30.0, r, 13.0, W::Med, Al::R, col);
    }
}
fn big(c: &mut Gfx, x: f32, base: f32, v: &str, u: &str, size: f32, col: Col) -> f32 {
    let w = c.text(x, base, v, size, W::Med, Al::L, col);
    w + 6.0 + c.text(x + w + 6.0, base, u, 15.0, W::Reg, Al::L, DIM)
}
fn row(c: &mut Gfx, w: f32, base: f32, l: &str, v: &str, col: Col) {
    c.text(P, base, l, 13.0, W::Reg, Al::L, DIM);
    c.text(w - P, base, v, 13.0, W::Med, Al::R, col);
}

/// Etiqueta, valor, unidad y fracción para el tamaño compacto.
fn summary(k: Kind, e: &Env) -> (String, String, &'static str, Option<f32>, Col) {
    let i = state::instruments(e.f);
    let v = state::vehicle(e.f);
    let w = white(1.0);
    let none = || (NONE.to_string(), "");
    let mk = |l: &str, t: (String, &'static str), r: Option<f32>, c: Col| (l.to_string(), t.0, t.1, r, c);
    match k {
        Speed => mk("Speed", i.map_or_else(none, |i| speed_txt(i.speed)), None, w),
        Altitude => {
            let a = i.and_then(|i| i.altitude.and_then(state::sane_alt).or(state::sane_alt(i.radar_altitude)));
            mk("Altitude", a.map_or_else(none, |a| dist(a as f64)), None, w)
        }
        GForce => mk("G-Force", i.and_then(|i| i.g_meter.as_ref()).map_or_else(none, |g| (format!("{:.1}", g.current), "G")), None, w),
        Shields => {
            let s = v.and_then(|v| v.shields.as_ref()).map(|s| s.level);
            mk("Shields", s.map_or_else(none, |s| (pct(s), "%")), s, s.map_or(w, |s| level(s, e.acc)))
        }
        Fuel => {
            let h = i.map(|i| i.hydrogen_fuel);
            mk("Hydrogen", h.map_or_else(none, |s| (pct(s), "%")), h, h.map_or(w, |s| level(s, e.acc)))
        }
        Boost => {
            let h = i.and_then(|i| i.boost.as_ref()).map(|b| b.reserves);
            mk("Boost", h.map_or_else(none, |s| (pct(s), "%")), h, h.map_or(w, |s| level(s, e.acc)))
        }
        Quantum => {
            let q = v.and_then(|v| v.quantum_travel.as_ref());
            let r = q.map(|q| q.spool_ratio);
            mk("Quantum", q.and_then(|q| q.eta_seconds).map_or_else(|| r.map_or_else(none, |r| (pct(r), "%")), |s| (clock(s), "")), r, e.acc)
        }
        Ship => mk("Mode", (mode_name(e.f).into(), ""), None, w),
        Power => {
            let n = v.and_then(|v| v.power.as_ref()).map(|p| power(p).iter().filter(|p| p.1).count());
            mk("Power", n.map_or_else(none, |n| (format!("{n}/9"), "")), None, w)
        }
        Ifcs => {
            let s = v.and_then(|v| v.flight.as_ref()?.settings.as_ref()?.ifcs_coupled.as_ref());
            mk("Flight", (s.map_or(NONE, |s| if s.active { "Coupled" } else { "Decoupled" }).into(), ""), None, w)
        }
        Weapons => {
            let x = e.f.weapons.as_ref();
            mk("Weapons", x.map_or_else(none, |x| (format!("{}/{}", x.weapons.iter().filter(|w| w.ready_to_fire).count(), x.weapons.len()), "")), None, w)
        }
        Vitals => {
            let h = state::vitals(e.f).and_then(|v| state::ratio(v.health.as_ref()));
            mk("Health", h.map_or_else(none, |s| (pct(s), "%")), h, h.map_or(w, |s| level(s, e.acc)))
        }
        Environment => mk("Outside", e.f.actor.as_ref().and_then(|a| a.environment.as_ref()).map_or_else(none, |x| (format!("{:.0}", x.external_temperature), "°C")), None, w),
        Location => mk("Place", (place(e).map_or(NONE.into(), |p| fit(&p.0, 22.0, 132.0)), ""), None, w),
        Contract => {
            let x = e.live.contract.as_ref();
            mk("Tracked contract", x.map_or_else(none, |x| (format!("{}/{}", x.objectives_completed, x.objectives_total), "")), None, w)
        }
        Session => mk("Session", (clock(e.live.session.secs().floor()), ""), None, w),
        Money => mk("Net", (net(e).map_or(NONE.into(), |n| if e.streamer { "Hidden".into() } else { signed(n) }), ""), None, w),
        Performance => mk("FPS", e.f.game.as_ref().and_then(|g| g.debug.as_ref()).map_or_else(none, |d| (format!("{:.0}", d.fps), "")), None, w),
        Landing => mk("Radar", i.and_then(|i| state::sane_alt(i.radar_altitude)).map_or_else(none, |r| dist(r as f64)), None, w),
        _ => mk(k.name(), none(), None, w),
    }
}

fn net(e: &Env) -> Option<i64> {
    let s = &e.live.session;
    (s.uec.is_some() || !s.money.is_empty()).then(|| s.net())
}
/// (lugar, ruta)
fn place(e: &Env) -> Option<(String, String)> {
    let h = &state::actor_state(e.f)?.location.as_ref()?.hierarchy;
    if e.streamer {
        return Some(("Hidden".into(), "Streamer mode".into()));
    }
    let last = h.last()?;
    let path = h[..h.len() - 1].iter().map(|l| l.display_name.as_str()).collect::<Vec<_>>().join(" › ");
    Some((last.display_name.clone(), path))
}
fn power(p: &pb::VehiclePowerState) -> [(&'static str, bool); 9] {
    [
        ("Reactor", p.powerplants),
        ("Engines", p.engines),
        ("Weapons", p.weapons),
        ("Coolers", p.coolers),
        ("Shields", p.shield_generators),
        ("Emitters", p.shield_emitters),
        ("Radar", p.sensors),
        ("Life sup.", p.life_support),
        ("Gravity", p.gravity_generators),
    ]
}

pub fn draw(k: Kind, compact: bool, (w, h): (f32, f32), c: &mut Gfx, e: &Env) {
    let acc = e.acc;
    let full = white(1.0);
    if compact && k.can_compact() {
        let (l, v, u, r, col) = summary(k, e);
        c.text(16.0, 25.0, &l, 12.0, W::Reg, Al::L, DIM);
        let x = c.text(16.0, 50.0, &v, 22.0, W::Med, Al::L, if r.is_some() { full } else { col });
        c.text(16.0 + x + 5.0, 50.0, u, 12.0, W::Reg, Al::L, DIM);
        if let Some(r) = r {
            let r = c.ease("sum", r);
            c.arc(w - 32.0, h / 2.0, 14.0, 0.0, 360.0, 4.0, white(0.16));
            if r > 0.01 {
                c.arc(w - 32.0, h / 2.0, 14.0, 0.0, 360.0 * r, 4.0, col);
            }
        }
        return;
    }
    let ins = state::instruments(e.f);
    let veh = state::vehicle(e.f);
    match k {
        Speed => {
            let boost = ins.and_then(|i| i.boost.as_ref());
            let on = boost.is_some_and(|b| b.engaged);
            head(c, w, "Speed", on.then_some(("Boost", acc)));
            let (v, u) = ins.map_or((NONE.into(), ""), |i| speed_txt(i.speed));
            big(c, P, 78.0, &v, u, 42.0, full);
            c.spark(w - 88.0, 48.0, 64.0, 28.0, &e.live.speed, None, fade(acc, 0.85));
            let r = boost.map_or(0.0, |b| b.reserves);
            let r = c.ease("b", r);
            c.bar(P, 95.0, w - P * 2.0, 4.0, r, if boost.is_some_and(|b| b.critical) { RED } else { level(r, acc) });
        }
        Altitude => {
            let sea = ins.and_then(|i| i.altitude).and_then(state::sane_alt);
            let rad = ins.and_then(|i| state::sane_alt(i.radar_altitude)).filter(|r| *r > 0.0);
            let (l, a) = if sea.is_some() { ("Altitude", sea) } else { ("Radar", rad) };
            head(c, w, l, None);
            let (v, u) = a.map_or((NONE.into(), ""), |a| dist(a as f64));
            big(c, P, 75.0, &v, u, 42.0, full);
            if let Some(i) = ins {
                let vs = i.vertical_speed_indicator;
                let y = c.ease("vs", (vs / 60.0).clamp(-1.0, 1.0));
                c.rect(w - 26.0, 24.0, 3.0, 70.0, 1.5, white(0.16));
                c.rect(w - 26.0, if y > 0.0 { 59.0 - 35.0 * y } else { 59.0 }, 3.0, 35.0 * y.abs(), 1.5, acc);
                if sea.is_some() {
                    let (r, ru) = rad.map_or((NONE.into(), ""), |r| dist(r as f64));
                    c.text(P, 103.0, &format!("Radar {r} {ru}"), 12.0, W::Reg, Al::L, DIM);
                }
                let vs = if vs.abs() < 0.05 { 0.0 } else { vs };
                c.text(w - 36.0, 103.0, &format!("{vs:+.0} m/s"), 12.0, W::Med, Al::R, white(0.85));
            }
        }
        Heading => {
            let Some(i) = ins else { return };
            let hd = c.ease_angle("hd", i.heading);
            let span = 70.0;
            let first = ((hd - span) / 10.0).ceil() as i32;
            let last = ((hd + span) / 10.0).floor() as i32;
            for n in first..=last {
                let d = n as f32 * 10.0 - hd;
                let x = w / 2.0 + d / span * (w / 2.0 - 8.0);
                let a = (1.0 - (d.abs() / span).powi(2)).max(0.0);
                let deg = (n * 10).rem_euclid(360);
                let major = deg % 30 == 0;
                c.line(x, 14.0, x, if major { 24.0 } else { 20.0 }, 1.4, white(a * if major { 0.8 } else { 0.35 }));
                if major && d.abs() > 13.0 {
                    let s = match deg {
                        0 => "N".into(),
                        90 => "E".into(),
                        180 => "S".into(),
                        270 => "W".into(),
                        d => format!("{d}"),
                    };
                    c.text(x, 46.0, &s, 13.0, if deg % 90 == 0 { W::Bold } else { W::Reg }, Al::C, white(a * 0.75));
                }
            }
            c.poly(&[(w / 2.0 - 5.0, 9.0), (w / 2.0 + 5.0, 9.0), (w / 2.0, 16.0)], 0.0, acc, Some(acc));
            c.text(w / 2.0, 53.0, &format!("{:03}", (i.heading.round() as i32).rem_euclid(360)), 22.0, W::Med, Al::C, full);
        }
        GForce => {
            let g = ins.and_then(|i| i.g_meter.as_ref());
            let peak = g.map_or(String::new(), |g| format!("peak {:.1}", g.max));
            head(c, w, "G-Force", Some((&peak, DIM)));
            let v = g.map(|g| g.current);
            big(c, P, 76.0, &v.map_or(NONE.into(), |v| format!("{v:.1}")), "G", 40.0, v.map_or(full, |v| if v.abs() > 8.0 { RED } else if v.abs() > 5.5 { AMBER } else { full }));
            c.spark(P, 88.0, w - P * 2.0, 20.0, &e.live.g, Some(0.0), fade(acc, 0.85));
        }
        Shields => {
            let (cx, cy, r) = (w / 2.0, h / 2.0, 84.0);
            let s = veh.and_then(|v| v.shields.as_ref());
            let faces: &[f32] = s.map_or(&[], |s| &s.faces);
            // Orden del juego: frente, atrás, izquierda, derecha.
            let slots: &[(usize, f32, f32)] = match faces.len() {
                1 => &[(0, 0.0, 178.0)],
                2 => &[(0, 0.0, 84.0), (1, 180.0, 84.0)],
                4 => &[(0, 0.0, 40.0), (3, 90.0, 40.0), (1, 180.0, 40.0), (2, 270.0, 40.0)],
                _ => &[],
            };
            if slots.is_empty() {
                c.arc(cx, cy, r, 0.0, 360.0, 7.0, white(0.12));
            }
            const KEY: [&str; 4] = ["f0", "f1", "f2", "f3"];
            for &(n, mid, half) in slots {
                c.arc(cx, cy, r, mid - half, mid + half, 7.0, white(0.14));
                let v = c.ease(KEY[n], faces[n]).clamp(0.0, 1.0);
                if v > 0.01 {
                    c.arc(cx, cy, r, mid - half * v, mid + half * v, 7.0, level(v, acc));
                }
            }
            let hull = veh.and_then(|v| v.health);
            c.text(cx, cy - 22.0, "Hull", 12.0, W::Reg, Al::C, DIM);
            c.text(cx, cy + 16.0, &hull.map_or(NONE.into(), pct), 40.0, W::Med, Al::C, hull.map_or(full, |h| level(h, full)));
            c.text(cx, cy + 40.0, &s.map_or("No shield".into(), |s| format!("Shield {}", pct(s.level))), 12.0, W::Med, Al::C, s.map_or(DIM, |s| level(s.level, acc)));
        }
        Fuel => {
            let h2 = ins.map(|i| i.hydrogen_fuel);
            let left = h2.filter(|_| e.live.h2_burn > 1e-6).map(|h| h / e.live.h2_burn).filter(|s| *s < 36_000.0);
            let note = left.map(|s| format!("~{}", if s > 5400.0 { format!("{:.1} h", s / 3600.0) } else { format!("{:.0} min", s / 60.0) }));
            head(c, w, "Fuel", note.as_deref().map(|n| (n, DIM)));
            for (n, (l, v, key)) in [("Hydrogen", h2, "h2"), ("Quantum", ins.and_then(|i| i.quantum_fuel), "qt")].into_iter().enumerate() {
                let y = 56.0 + n as f32 * 32.0;
                c.text(P, y, l, 13.0, W::Reg, Al::L, white(0.85));
                c.text(w - P, y, &v.map_or(NONE.into(), |v| format!("{}%", pct(v))), 13.0, W::Med, Al::R, v.map_or(DIM, |v| level(v, full)));
                let b = c.ease(key, v.unwrap_or(0.0));
                c.bar(P, y + 7.0, w - P * 2.0, 5.0, b, level(b, acc));
            }
        }
        Boost => {
            let b = ins.and_then(|i| i.boost.as_ref());
            let st = b.map_or((NONE, DIM), |b| if b.critical { ("Depleted", RED) } else if b.engaged { ("Active", acc) } else { ("Ready", DIM) });
            head(c, w, "Boost", Some(st));
            let r = c.ease("r", b.map_or(0.0, |b| b.reserves));
            c.bar(P, 46.0, w - P * 2.0, 8.0, r, level(r, acc));
            let o = c.ease("o", b.map_or(0.0, |b| b.output));
            c.bar(P, 61.0, w - P * 2.0, 3.0, o, white(0.8));
        }
        Quantum => {
            let q = veh.and_then(|v| v.quantum_travel.as_ref());
            let st = q.map(|q| q.state());
            use pb::QuantumTravelState as Q;
            let name = match st {
                Some(Q::Aligning) => "Aligning",
                Some(Q::Traveling) => "Traveling",
                Some(Q::Cooldown) => "Cooldown",
                Some(Q::Idle) => "Ready",
                Some(Q::Off) => "Off",
                _ => NONE,
            };
            head(c, w, "Quantum", Some((name, if st == Some(Q::Traveling) { acc } else { DIM })));
            let d = q.and_then(|q| q.destination.as_ref()).map_or(NONE, |d| &d.display_name);
            let d = if e.streamer && d != NONE { "Hidden" } else { d };
            c.text(P, 58.0, &fit(d, 18.0, w - P * 2.0), 18.0, W::Med, Al::L, full);
            let Some(q) = q else { return };
            if let Some(eta) = q.eta_seconds {
                c.text(P, 104.0, &clock(eta), 34.0, W::Med, Al::L, full);
                let (v, u) = q.remaining_distance_m.map_or((NONE.into(), ""), dist);
                c.text(w - P, 104.0, &format!("{v} {u}"), 15.0, W::Med, Al::R, white(0.85));
                let x = P + (e.t * 0.35).fract() * (w - P * 2.0);
                c.line(P, 118.0, w - P, 118.0, 2.0, white(0.16));
                c.line((x - 46.0).max(P), 118.0, x, 118.0, 2.0, acc);
                c.dot(x, 118.0, 3.0, acc);
                c.moving = true;
            } else {
                for (n, (l, v, key)) in [("Spool", q.spool_ratio, "sp"), ("Calibration", q.calibration_ratio, "ca")].into_iter().enumerate() {
                    let y = 82.0 + n as f32 * 26.0;
                    c.text(P, y, l, 12.0, W::Reg, Al::L, DIM);
                    let v = c.ease(key, v);
                    c.bar(P + 96.0, y - 7.0, w - P * 2.0 - 140.0, 5.0, v, acc);
                    c.text(w - P, y, &format!("{}%", pct(v)), 12.0, W::Med, Al::R, full);
                }
            }
        }
        Ship => {
            let name = veh.map_or(NONE, |v| &v.name);
            c.text(P, 34.0, &fit(name, 16.0, w - P * 2.0), 16.0, W::Med, Al::L, full);
            let spool = veh.and_then(|v| v.master_mode.as_ref()).is_some_and(|m| !m.spooled);
            row(c, w, 62.0, "Mode", &if spool { format!("{}…", mode_name(e.f)) } else { mode_name(e.f).into() }, acc);
            let fs = state::flight_state(e.f);
            let (g, gd) = dep(fs.and_then(|f| f.gear));
            row(c, w, 86.0, "Gear", g, if gd { acc } else { full });
            let (g, gd) = dep(fs.and_then(|f| f.vtol));
            row(c, w, 110.0, "VTOL", match g { "Down" => "On", "Up" => "Off", "Lowering" | "Raising" => "Moving", g => g }, if gd { acc } else { full });
            let d = veh.and_then(|v| v.doors.as_ref()).map_or(NONE, |d| match (d.open_state, d.lock_state) {
                (1, _) => "Open",
                (2, 2) => "Locked",
                (2, _) => "Closed",
                _ => NONE,
            });
            row(c, w, 134.0, "Doors", d, if d == "Open" { AMBER } else { full });
            let l = veh.map(|v| v.lights_enabled);
            row(c, w, 158.0, "Lights", l.map_or(NONE, |l| if l { "On" } else { "Off" }), if l == Some(true) { acc } else { full });
        }
        Warnings => {
            let ws = warnings(e.f);
            head(c, w, "Warnings", None);
            if ws.is_empty() {
                c.text(P, 62.0, "All good", 15.0, W::Med, Al::L, full);
            }
            let extra = ws.len().saturating_sub(3);
            for (n, (l, s)) in ws.iter().take(3).enumerate() {
                let y = 58.0 + n as f32 * 26.0;
                let col = if *s == Sev::Danger { RED } else { AMBER };
                c.poly(&[(P, y), (P + 12.0, y), (P + 6.0, y - 11.0)], 1.0, col, Some(col));
                c.text(P + 22.0, y, l, 15.0, W::Med, Al::L, full);
            }
            if extra > 0 {
                c.text(w - P, 30.0, &format!("+{extra}"), 13.0, W::Med, Al::R, AMBER);
            }
        }
        Power => {
            head(c, w, "Power", None);
            let Some(p) = veh.and_then(|v| v.power.as_ref()) else { return };
            for (n, (l, on)) in power(p).into_iter().enumerate() {
                let (x, y) = (P + (n % 3) as f32 * ((w - P * 2.0) / 3.0 + 2.0), 60.0 + (n / 3) as f32 * 32.0);
                if on {
                    c.dot(x + 3.0, y - 15.0, 3.0, acc);
                } else {
                    c.ring(x + 3.0, y - 15.0, 2.6, 1.0, white(0.5));
                }
                c.text(x, y + 2.0, l, 12.0, W::Reg, Al::L, if on { white(0.95) } else { white(0.45) });
            }
        }
        Ifcs => {
            let s = veh.and_then(|v| v.flight.as_ref()?.settings.as_ref());
            let cp = s.and_then(|s| s.ifcs_coupled.as_ref()).map(|a| a.active);
            head(c, w, "Flight assists", Some((cp.map_or(NONE, |a| if a { "Coupled" } else { "Decoupled" }), if cp == Some(false) { AMBER } else { acc })));
            let Some(s) = s else { return };
            let list = [
                ("G-Safe", &s.ifcs_g_safe),
                ("ESP", &s.ifcs_esp),
                ("Gravity", &s.ifcs_gravity_compensation),
                ("Wind", &s.ifcs_wind_compensation),
                ("Proximity", &s.ifcs_proximity_assist),
                ("Stability", &s.ifcs_stability),
                ("Cruise", &s.ifcs_cruise_mode),
                ("Limiter", &s.ifcs_speed_limiter),
            ];
            for (n, (l, a)) in list.into_iter().enumerate() {
                let (x, y) = (P + (n % 2) as f32 * ((w - P * 2.0) / 2.0 + 6.0), 62.0 + (n / 2) as f32 * 28.0);
                let (has, on) = a.as_ref().map_or((false, false), |a| (a.enabled, a.active));
                if on {
                    c.dot(x + 4.0, y - 4.5, 4.0, acc);
                } else {
                    c.ring(x + 4.0, y - 4.5, 3.4, 1.2, white(if has { 0.55 } else { 0.2 }));
                }
                c.text(x + 16.0, y, l, 13.0, W::Reg, Al::L, white(if on { 1.0 } else if has { 0.6 } else { 0.3 }));
            }
        }
        Weapons => {
            let x = e.f.weapons.as_ref();
            let preset = x.map_or(NONE.into(), |x| fit(&x.preset_name, 13.0, 140.0));
            head(c, w, "Weapons", Some((&preset, DIM)));
            let Some(x) = x else { return };
            let ready = x.weapons.iter().filter(|w| w.ready_to_fire).count();
            big(c, P, 76.0, &format!("{ready}/{}", x.weapons.len()), "ready", 36.0, full);
            let sum = |t: i32| -> Option<u32> {
                let v: Vec<_> = x.countermeasures.iter().filter(|c| c.r#type == t).map(|c| c.amount).collect();
                (!v.is_empty()).then(|| v.iter().sum())
            };
            let show = |v: Option<u32>| v.map_or(NONE.to_string(), |v| v.to_string());
            c.text(P, 114.0, &format!("Decoy {}", show(sum(1))), 13.0, W::Med, Al::L, if sum(1) == Some(0) { RED } else { white(0.9) });
            c.text(w - P, 114.0, &format!("Noise {}", show(sum(2))), 13.0, W::Med, Al::R, if sum(2) == Some(0) { RED } else { white(0.9) });
            if x.settings.as_ref().is_some_and(|s| s.gimbals_locked) {
                c.text(w - P, 76.0, "Fixed", 13.0, W::Reg, Al::R, DIM);
            }
        }
        Vitals => {
            let v = state::vitals(e.f);
            let bpm = v.filter(|v| v.heart_rate > 0.0).map_or(NONE.into(), |v| format!("{:.0} bpm", v.heart_rate));
            head(c, w, "Vitals", Some((&bpm, full)));
            let Some(v) = v else { return };
            for (n, (l, g, key)) in [("Health", &v.health, "hp"), ("Oxygen", &v.oxygen, "o2"), ("Food", &v.hunger, "fo"), ("Water", &v.thirst, "wa")].into_iter().enumerate() {
                let y = 60.0 + n as f32 * 27.0;
                let r = state::ratio(g.as_ref());
                c.text(P, y, l, 13.0, W::Reg, Al::L, white(0.85));
                let b = c.ease(key, r.unwrap_or(0.0));
                c.bar(P + 72.0, y - 7.0, w - P * 2.0 - 112.0, 5.0, b, level(b, acc));
                c.text(w - P, y, &r.map_or(NONE.into(), pct), 13.0, W::Med, Al::R, r.map_or(DIM, |r| level(r, full)));
            }
            let t = v.body_temperature.as_ref().map_or(NONE.into(), |t| format!("{:.1} °C", t.current));
            row(c, w, 168.0, "Body temp.", &t, full);
        }
        Environment => {
            let x = e.f.actor.as_ref().and_then(|a| a.environment.as_ref());
            let air = x.map(|x| x.breathable_atmosphere);
            head(c, w, "Environment", Some((air.map_or(NONE, |a| if a { "Breathable" } else { "No air" }), if air == Some(false) { AMBER } else { acc })));
            big(c, P, 76.0, &x.map_or(NONE.into(), |x| format!("{:.0}", x.external_temperature)), "°C", 36.0, full);
            if let Some(v) = state::vitals(e.f) {
                c.text(P, 114.0, &format!("{:.2} G", v.gravity), 13.0, W::Med, Al::L, white(0.9));
                c.text(w / 2.0, 114.0, &format!("{:.2} atm", v.pressure), 13.0, W::Med, Al::C, white(0.9));
            }
            let r = x.map_or(0.0, |x| x.ambient_radiation_rate);
            c.text(w - P, 114.0, &format!("Rad {r:.1}"), 13.0, W::Med, Al::R, if r > 0.0 { AMBER } else { white(0.9) });
        }
        Location => {
            let a = state::actor_state(e.f);
            let l = a.and_then(|a| a.location.as_ref());
            let arm = l.is_some_and(|l| l.armistice_zone);
            head(c, w, "Location", arm.then_some(("Armistice", acc)));
            let (n, p) = place(e).unwrap_or((NONE.into(), String::new()));
            c.text(P, 58.0, &fit(&n, 18.0, w - P * 2.0), 18.0, W::Med, Al::L, full);
            c.text(P, 78.0, &fit(&p, 12.0, w - P * 2.0), 12.0, W::Reg, Al::L, DIM);
            let cs = a.map_or(0, |a| a.crime_stat);
            let j = l.and_then(|l| l.jurisdiction.as_ref()).map_or("No jurisdiction", |j| &j.display_name);
            let j = if e.streamer { "" } else { j };
            c.text(P, 98.0, &fit(j, 12.0, w - P * 2.0 - if cs > 0 { 90.0 } else { 0.0 }), 12.0, W::Reg, Al::L, DIM);
            if cs > 0 {
                c.text(w - P, 98.0, &format!("CrimeStat {cs}"), 12.0, W::Bold, Al::R, RED);
            }
        }
        Contract => {
            let Some(x) = &e.live.contract else {
                head(c, w, "Tracked contract", None);
                c.text(P, 58.0, "No tracked contract", 15.0, W::Med, Al::L, full);
                return;
            };
            let left = x.ends_at_unix_ms.map(|m| (m - chrono::Utc::now().timestamp_millis()) as f32 / 1000.0);
            let lt = left.map(clock);
            head(c, w, "Tracked contract", lt.as_deref().map(|t| (t, if left.unwrap_or(1e9) < 300.0 { AMBER } else { full })));
            c.text(P, 55.0, &fit(&x.title, 15.0, w - P * 2.0), 15.0, W::Med, Al::L, full);
            let o = x.current_objective.as_ref().map_or("", |o| &o.text);
            for (n, l) in wrap(o, 12.0, w - P * 2.0, 2).iter().enumerate() {
                c.text(P, 77.0 + n as f32 * 17.0, l, 12.0, W::Reg, Al::L, white(0.8));
            }
            let t = x.objectives_total.clamp(1, 24);
            let gap = 4.0;
            let sw = (w - P * 2.0 - gap * (t - 1) as f32) / t as f32;
            for n in 0..t {
                c.rect(P + n as f32 * (sw + gap), 111.0, sw, 4.0, 2.0, if n < x.objectives_completed { acc } else { white(0.18) });
            }
        }
        Session => {
            let s = &e.live.session;
            head(c, w, "Session", None);
            big(c, P, 72.0, &clock(s.secs().floor()), "", 34.0, full);
            let failed = s.count(Status::Failed);
            row(c, w, 98.0, "Contracts done", &s.count(Status::Completed).to_string(), full);
            row(c, w, 119.0, "Failed / deaths", &format!("{failed} / {}", s.deaths), if failed > 0 || s.deaths > 0 { AMBER } else { full });
            row(c, w, 140.0, "Quantum jumps", &s.jumps.to_string(), full);
            row(c, w, 161.0, "Top speed", &if s.top_speed > 0.0 { let (v, u) = speed_txt(s.top_speed); format!("{v} {u}") } else { NONE.into() }, full);
        }
        Money => {
            let s = &e.live.session;
            let hide = |t: String| if e.streamer { "Hidden".to_string() } else { t };
            // La gráfica se queda con el alto que sobra.
            let more = (h - 186.0).max(0.0);
            let bal = hide(s.uec.map_or(NONE.into(), thousands));
            head(c, w, "This session", Some((&bal, DIM)));
            big(c, P, 72.0, &hide(net(e).map_or(NONE.into(), signed)), if e.streamer { "" } else { "aUEC" }, 32.0, full);
            if !e.streamer {
                let q: std::collections::VecDeque<f32> = s.curve.iter().map(|p| p.1 as f32).collect();
                c.spark(P, 86.0, w - P * 2.0, 24.0 + more, &q, Some(0.0), fade(acc, 0.85));
            }
            let has = net(e).is_some();
            row(c, w, more + 132.0, "Earned", &hide(if has { thousands(s.earned) } else { NONE.into() }), acc);
            row(c, w, more + 151.0, "Spent", &hide(if has { thousands(s.spent) } else { NONE.into() }), full);
            row(c, w, more + 170.0, "Per hour", &hide(s.per_hour().map_or(NONE.into(), signed)), full);
        }
        Contracts => {
            let s = &e.live.session;
            let done = s.count(Status::Completed);
            head(c, w, "Contracts", Some((&format!("{done} done"), DIM)));
            let mut y = 58.0;
            // El que rastreas puede venir de antes de esta sesión, y entonces el log no lo tiene.
            if let Some(t) = e.live.contract.as_ref().filter(|t| !s.contracts.iter().any(|c| c.status == Status::Active && c.name == t.title)) {
                c.dot(P + 5.0, y - 5.0, 4.0, acc);
                c.text(P + 20.0, y, &fit(&t.title, 14.0, w - P * 2.0 - 20.0), 14.0, W::Med, Al::L, full);
                if let Some(o) = &t.current_objective {
                    y += 18.0;
                    c.text(P + 20.0, y, &fit(&o.text, 12.0, w - P * 2.0 - 20.0), 12.0, W::Reg, Al::L, DIM);
                }
                y += 26.0;
            } else if s.contracts.is_empty() {
                c.text(P, y, "None yet this session", 14.0, W::Med, Al::L, full);
                return;
            }
            let mut v: Vec<_> = s.contracts.iter().rev().collect();
            v.sort_by_key(|x| x.status != Status::Active);
            for x in v {
                let live = x.status == Status::Active;
                let sub = x.current().filter(|_| live);
                if y + if sub.is_some() { 18.0 } else { 0.0 } > h - 12.0 {
                    break;
                }
                let (cx, cy) = (P + 5.0, y - 5.0);
                match x.status {
                    Status::Active => c.dot(cx, cy, 4.0, acc),
                    Status::Completed => c.poly(&[(cx - 4.5, cy), (cx - 1.2, cy + 3.4), (cx + 5.0, cy - 3.8)], 1.8, acc, None),
                    _ => {
                        let k = if x.status == Status::Failed { RED } else { white(0.5) };
                        c.line(cx - 3.5, cy - 3.5, cx + 3.5, cy + 3.5, 1.6, k);
                        c.line(cx - 3.5, cy + 3.5, cx + 3.5, cy - 3.5, 1.6, k);
                    }
                }
                let right = match x.status {
                    Status::Active => clock_hm((s.end - x.accepted) / 1000),
                    Status::Completed => x.reward.map_or("Done".into(), |r| if e.streamer { "Hidden".into() } else { signed(r) }),
                    Status::Failed => "Failed".into(),
                    Status::Abandoned => "Dropped".into(),
                };
                c.text(w - P, y, &right, 13.0, W::Med, Al::R, match x.status { Status::Failed => RED, Status::Completed => full, _ => DIM });
                c.text(P + 20.0, y, &fit(x.title(), 14.0, w - P * 2.0 - 32.0 - width(&right, 13.0)), 14.0, W::Med, Al::L, if live { full } else { white(0.8) });
                if let Some(o) = sub {
                    y += 18.0;
                    c.text(P + 20.0, y, &fit(&o.text, 12.0, w - P * 2.0 - 20.0), 12.0, W::Reg, Al::L, DIM);
                }
                y += 26.0;
            }
        }
        Ledger => {
            let s = &e.live.session;
            head(c, w, "Transactions", None);
            if e.streamer || s.money.is_empty() {
                c.text(P, 58.0, if e.streamer { "Hidden" } else { "No balance changes yet" }, 14.0, W::Med, Al::L, full);
                return;
            }
            for (n, m) in s.money.iter().rev().take(((h - 46.0) / 24.0) as usize).enumerate() {
                let y = 58.0 + n as f32 * 24.0;
                let a = signed(m.amount);
                c.text(P, y, &hhmm(m.at), 12.0, W::Reg, Al::L, DIM);
                c.text(P + 48.0, y, &fit(&m.label, 13.0, w - P * 2.0 - 60.0 - width(&a, 13.0)), 13.0, W::Reg, Al::L, white(0.9));
                c.text(w - P, y, &a, 13.0, W::Med, Al::R, if m.amount > 0 { acc } else { full });
            }
        }
        Activity => {
            head(c, w, "Activity", None);
            let v = e.live.session.timeline(((h - 46.0) / 24.0) as usize);
            if v.is_empty() {
                c.text(P, 58.0, "Nothing yet", 14.0, W::Med, Al::L, full);
            }
            for (n, x) in v.iter().enumerate() {
                let y = 58.0 + n as f32 * 24.0;
                let hide = e.streamer && matches!(x.note, Note::Money | Note::Place | Note::Travel);
                let d = if hide { "" } else { &x.detail };
                c.text(P, y, &hhmm(x.at), 12.0, W::Reg, Al::L, DIM);
                c.text(w - P, y, d, 12.0, W::Med, Al::R, match x.note { Note::Bad => RED, Note::Good => acc, Note::Money if d.starts_with('+') => acc, Note::Money => full, _ => DIM });
                let t = if hide { "Hidden" } else { &x.text };
                c.text(P + 48.0, y, &fit(t, 13.0, w - P * 2.0 - 60.0 - width(d, 12.0)), 13.0, W::Reg, Al::L, white(0.9));
            }
        }
        Ships => {
            let s = &e.live.session;
            head(c, w, "Time per ship", None);
            let mut v: Vec<(&str, f64)> = s.ships.iter().map(|x| (x.name.as_str(), x.secs)).collect();
            if s.foot_secs > 0.0 {
                v.push(("On foot", s.foot_secs));
            }
            if v.is_empty() {
                c.text(P, 58.0, "Nothing yet", 14.0, W::Med, Al::L, full);
            }
            v.sort_by(|a, b| b.1.total_cmp(&a.1));
            let top = v.first().map_or(1.0, |x| x.1.max(1.0));
            for (n, (name, secs)) in v.iter().take(((h - 40.0) / 34.0) as usize).enumerate() {
                let y = 58.0 + n as f32 * 34.0;
                let t = clock_hm(*secs as i64);
                c.text(P, y, &fit(name, 13.0, w - P * 2.0 - 12.0 - width(&t, 13.0)), 13.0, W::Reg, Al::L, white(0.9));
                c.text(w - P, y, &t, 13.0, W::Med, Al::R, full);
                c.bar(P, y + 7.0, w - P * 2.0, 4.0, (secs / top) as f32, fade(acc, 0.9));
            }
        }
        Performance => {
            let d = e.f.game.as_ref().and_then(|g| g.debug.as_ref());
            head(c, w, "Performance", None);
            let Some(d) = d else {
                c.text(P, 60.0, "Turn on Debug Info", 14.0, W::Med, Al::L, full);
                c.text(P, 82.0, "in the game options", 12.0, W::Reg, Al::L, DIM);
                return;
            };
            big(c, P, 72.0, &format!("{:.0}", d.fps), "fps", 36.0, if d.fps < 30.0 { AMBER } else { full });
            c.spark(w - 100.0, 44.0, 76.0, 26.0, &e.live.fps, None, fade(acc, 0.85));
            let sv = d.server.as_ref();
            row(c, w, 100.0, "Server", &sv.map_or(NONE.into(), |s| format!("{:.0} fps", s.fps)), sv.map_or(DIM, |s| if s.fps < 10.0 { RED } else if s.fps < 20.0 { AMBER } else { full }));
            row(c, w, 122.0, "Ping", &d.network.as_ref().map_or(NONE.into(), |n| format!("{:.0} ms", n.ping_ms)), full);
            row(c, w, 144.0, "CPU / GPU", &format!("{:.1} / {} ms", d.main_thread_ms, d.gpu_ms.map_or(NONE.into(), |g| format!("{g:.1}"))), full);
        }
        Landing => {
            let gear = state::flight_state(e.f).and_then(|s| s.gear);
            let (g, down) = dep(gear);
            let rad = ins.and_then(|i| state::sane_alt(i.radar_altitude));
            let near = rad.is_some_and(|r| r < 60.0);
            head(c, w, "Landing", Some((&if gear.is_some() { format!("Gear {}", g.to_lowercase()) } else { String::new() }, if down { acc } else if near { AMBER } else { DIM })));
            let (v, u) = rad.map_or((NONE.into(), ""), |r| if r < 100.0 { (format!("{r:.1}"), "m") } else { dist(r as f64) });
            big(c, P, 78.0, &v, u, 42.0, full);
            let vs = ins.map_or(0.0, |i| i.vertical_speed_indicator);
            // Referencia propia: bajar en metros por segundo a más de ~1/8 de la altura es rápido.
            let lim = rad.map_or(20.0, |r| (r / 8.0).clamp(4.0, 25.0));
            let col = if vs < -lim * 1.6 { RED } else if vs < -lim { AMBER } else { acc };
            row(c, w, 108.0, "Descent", &format!("{vs:+.1} m/s"), if col == acc { full } else { col });
            let k = c.ease("ld", (-vs / (lim * 2.0)).clamp(0.0, 1.0));
            c.bar(P, 122.0, w - P * 2.0, 5.0, k, col);
        }
        Alerts => {
            let Some(a) = e.live.alerts.first() else {
                c.text(w / 2.0, 37.0, "No alerts", 15.0, W::Reg, Al::C, DIM);
                return;
            };
            let danger = a.sev == Sev::Danger;
            let col = if danger { RED } else { AMBER };
            let blink = if danger { 0.45 + 0.55 * (e.t * 9.0).sin().abs() } else { 1.0 };
            c.moving |= danger;
            c.poly(&[(20.0, 42.0), (44.0, 42.0), (32.0, 20.0)], 2.0, fade(col, blink), Some(fade(col, blink)));
            c.line(32.0, 27.5, 32.0, 34.0, 2.0, [0.05, 0.05, 0.06, 1.0]);
            c.dot(32.0, 38.2, 1.3, [0.05, 0.05, 0.06, 1.0]);
            c.text(58.0, 37.5, &a.title, 18.0, W::Bold, Al::L, full);
            let more = e.live.alerts.len() - 1;
            let r = if more > 0 && a.detail.is_empty() { format!("+{more}") } else { a.detail.clone() };
            c.text(w - P, 37.0, &r, 15.0, W::Med, Al::R, col);
        }
        Stealth => {
            let on = state::mode(e.f) == Some(Mm::Stealth);
            let busy = e.live.stealth_busy;
            if e.hover {
                c.rect(4.0, 4.0, w - 8.0, h - 8.0, 20.0, white(0.10));
            }
            let (cx, cy) = (34.0, h / 2.0);
            if on {
                c.dot(cx, cy, 9.0, acc);
                c.ring(cx, cy, 13.5, 1.6, fade(acc, 0.5));
            } else {
                c.ring(cx, cy, 9.0, 2.0, white(0.8));
            }
            c.text(60.0, 29.0, "Stealth", 16.0, W::Med, Al::L, full);
            c.text(60.0, 46.0, if busy { "Requesting…" } else if on { "Active" } else { "Ctrl+Alt+S" }, 12.0, W::Reg, Al::L, if on { acc } else { DIM });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        assert_eq!(thousands(-1234567), "−1,234,567");
        assert_eq!(signed(5), "+5");
        assert_eq!(clock(3661.0), "1:01:01");
        assert_eq!(clock(59.2), "1:00");
        assert_eq!(dist(38.4e9), ("38.40".into(), "Gm"));
        assert_eq!(dist(9999.6).0, "10,000");
        assert_eq!(speed_txt(f32::NAN).0, NONE);
    }
    #[test]
    fn default_layouts_only_use_fitting_modules() {
        for c in Ctx::ALL {
            for p in crate::config::default_layout(c) {
                assert!(p.kind.fits(c), "{:?} en {c:?}", p.kind);
            }
        }
    }
}
