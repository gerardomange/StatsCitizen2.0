//! Configuración persistente (TOML en %APPDATA%\StatsCitizen2).
use crate::{modules::Kind, state::Ctx};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum View {
    Full,
    Minimal,
    AlertsOnly,
}
impl View {
    pub const ALL: [View; 3] = [View::Full, View::Minimal, View::AlertsOnly];
    pub fn name(self) -> &'static str {
        match self {
            View::Full => "Full",
            View::Minimal => "Minimal",
            View::AlertsOnly => "Alerts only",
        }
    }
    pub fn next(self) -> View {
        match self {
            View::Full => View::Minimal,
            View::Minimal => View::AlertsOnly,
            View::AlertsOnly => View::Full,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct Glass {
    /// Refracta lo que hay detrás. Apagado: panel liso, sin captura.
    pub refract: bool,
    /// 0 = vidrio sólido, 1 = sin fondo.
    pub transparency: f32,
    pub blur: f32,
    pub refraction: f32,
    pub tint: f32,
    pub chroma: f32,
    pub content: f32,
    pub hz: u32,
}
impl Default for Glass {
    fn default() -> Self {
        Self { refract: true, transparency: 0.10, blur: 0.35, refraction: 0.60, tint: 0.45, chroma: 0.35, content: 1.0, hz: 60 }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Placement {
    pub kind: Kind,
    /// None = monitor del juego.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monitor: Option<String>,
    /// Centro del módulo, en fracción del monitor.
    pub x: f32,
    pub y: f32,
    #[serde(default = "one")]
    pub scale: f32,
    #[serde(default)]
    pub compact: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transparency: Option<f32>,
}
fn one() -> f32 {
    1.0
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Config {
    /// Versión del archivo.
    pub ver: u32,
    /// Módulos del tablero, en orden.
    pub dash: BTreeMap<Ctx, Vec<Kind>>,
    /// Izquierda, arriba, derecha, abajo de la ventana.
    pub win: Option<[i32; 4]>,
    pub maximized: bool,
    pub fullscreen: bool,
    pub overlay_on: bool,
    pub view: View,
    pub streamer: bool,
    pub hide_from_capture: bool,
    pub hide_in_menus: bool,
    pub auto_hide: bool,
    pub boot: bool,
    pub boot_fullscreen: bool,
    pub boot_secs: f32,
    pub brand_theme: bool,
    pub hotkeys: bool,
    pub addr: String,
    pub game_dir: Option<String>,
    pub glass: Glass,
    pub brand_colors: BTreeMap<String, [u8; 3]>,
    pub profiles: BTreeMap<Ctx, Vec<Placement>>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            ver: 0,
            dash: Ctx::ALL.iter().map(|c| (*c, default_dash(*c))).collect(),
            win: None,
            maximized: true,
            fullscreen: false,
            overlay_on: false,
            view: View::Full,
            streamer: false,
            hide_from_capture: false,
            hide_in_menus: true,
            auto_hide: true,
            boot: true,
            boot_fullscreen: false,
            boot_secs: 2.2,
            brand_theme: true,
            hotkeys: true,
            addr: "127.0.0.1:2942".into(),
            game_dir: None,
            glass: Glass::default(),
            brand_colors: BTreeMap::new(),
            profiles: Ctx::ALL.iter().map(|c| (*c, default_layout(*c))).collect(),
        }
    }
}

pub fn default_dash(ctx: Ctx) -> Vec<Kind> {
    use Kind::*;
    match ctx {
        Ctx::Ship => vec![Ship, Speed, Shields, Contracts, Altitude, Fuel, Quantum, Money, Weapons, Location, Warnings, Activity],
        Ctx::OnFoot => vec![Vitals, Money, Contracts, Location, Environment, Session, Ships, Ledger, Activity],
        Ctx::Ground => vec![Speed, Fuel, Shields, Contracts, Heading, Location, Warnings, Money, Vitals, Activity],
        Ctx::Crew => vec![Vitals, Weapons, Money, Contracts, Location, Session, Ledger, Activity],
    }
}

pub fn default_layout(ctx: Ctx) -> Vec<Placement> {
    use Kind::*;
    let p = |kind, x: f32, y: f32| Placement { kind, monitor: None, x, y, scale: 1.0, compact: false, transparency: None };
    match ctx {
        Ctx::Ship => vec![
            p(Alerts, 0.5, 0.13),
            p(Heading, 0.5, 0.055),
            p(Speed, 0.085, 0.56),
            p(Altitude, 0.085, 0.69),
            p(Fuel, 0.085, 0.82),
            p(Shields, 0.915, 0.78),
            p(Ship, 0.915, 0.55),
            p(Quantum, 0.5, 0.88),
            p(Landing, 0.69, 0.80),
            p(Warnings, 0.915, 0.36),
            p(Contract, 0.10, 0.10),
            p(Stealth, 0.915, 0.93),
        ],
        Ctx::OnFoot => vec![
            p(Alerts, 0.5, 0.13),
            p(Vitals, 0.085, 0.82),
            p(Environment, 0.085, 0.64),
            p(Location, 0.10, 0.10),
            p(Contract, 0.90, 0.10),
            p(Money, 0.915, 0.84),
        ],
        Ctx::Ground => vec![
            p(Alerts, 0.5, 0.13),
            p(Heading, 0.5, 0.055),
            p(Speed, 0.085, 0.70),
            p(Fuel, 0.085, 0.83),
            p(Shields, 0.915, 0.78),
            p(Location, 0.10, 0.10),
            p(Warnings, 0.915, 0.36),
        ],
        Ctx::Crew => vec![
            p(Alerts, 0.5, 0.13),
            p(Vitals, 0.085, 0.82),
            p(Weapons, 0.915, 0.84),
            p(Location, 0.10, 0.10),
            p(Contract, 0.90, 0.10),
        ],
    }
}

pub fn dir() -> PathBuf {
    let base = std::env::var_os("STATSCITIZEN_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("StatsCitizen2")))
        .unwrap_or_else(|| PathBuf::from("."));
    let _ = std::fs::create_dir_all(&base);
    base
}

impl Config {
    pub fn load() -> Self {
        let path = dir().join("config.toml");
        let Ok(text) = std::fs::read_to_string(&path) else { return Self { ver: 2, ..Self::default() } };
        match toml::from_str::<Config>(&text) {
            Ok(mut c) => {
                c.sanitize();
                c
            }
            Err(_) => {
                // No se pierde lo que tenía: queda una copia junto al archivo nuevo.
                let _ = std::fs::rename(&path, path.with_extension("toml.roto"));
                Self::default()
            }
        }
    }
    pub fn sanitize(&mut self) {
        let u = |v: &mut f32, d: f32| *v = if v.is_finite() { v.clamp(0.0, 1.0) } else { d };
        let g = &mut self.glass;
        u(&mut g.transparency, 0.1);
        u(&mut g.blur, 0.35);
        u(&mut g.refraction, 0.6);
        u(&mut g.tint, 0.45);
        u(&mut g.chroma, 0.35);
        u(&mut g.content, 1.0);
        g.content = g.content.max(0.2);
        g.hz = g.hz.clamp(15, 144);
        self.boot_secs = if self.boot_secs.is_finite() { self.boot_secs.clamp(1.0, 6.0) } else { 2.2 };
        // La versión 1 prendía el overlay sola; desde la 2 es opcional.
        if self.ver < 2 {
            self.overlay_on = false;
        }
        self.ver = 2;
        for c in Ctx::ALL {
            let mut seen = Vec::new();
            self.dash.entry(c).or_insert_with(|| default_dash(c)).retain(|k| !seen.contains(k) && { seen.push(*k); true });
            let list = self.profiles.entry(c).or_insert_with(|| default_layout(c));
            let mut seen = Vec::new();
            list.retain(|p| !seen.contains(&p.kind) && { seen.push(p.kind); true });
            for p in list {
                u(&mut p.x, 0.5);
                u(&mut p.y, 0.5);
                p.scale = if p.scale.is_finite() { p.scale.clamp(0.5, 2.5) } else { 1.0 };
                if let Some(t) = &mut p.transparency {
                    u(t, 0.1)
                }
            }
        }
    }
    pub fn save(&self) -> anyhow::Result<()> {
        let path = dir().join("config.toml");
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, toml::to_string_pretty(self)?)?;
        std::fs::rename(tmp, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let mut c = Config::default();
        c.glass.transparency = 0.73;
        c.brand_colors.insert("origin".into(), [1, 2, 3]);
        let t = toml::to_string_pretty(&c).unwrap();
        let mut b: Config = toml::from_str(&t).unwrap();
        b.sanitize();
        assert_eq!(b.glass, c.glass);
        assert_eq!(b.profiles, c.profiles);
        assert_eq!(b.brand_colors, c.brand_colors);
    }
    #[test]
    fn sanitizes_bad_values_and_duplicates() {
        let mut c = Config::default();
        c.glass.transparency = f32::NAN;
        c.glass.hz = 9999;
        let l = c.profiles.get_mut(&Ctx::Ship).unwrap();
        let n = l.len();
        let mut d = l[0].clone();
        d.x = 7.0;
        l.push(d);
        l[1].scale = 99.0;
        c.sanitize();
        assert_eq!(c.glass.transparency, 0.1);
        assert_eq!(c.glass.hz, 144);
        assert_eq!(c.profiles[&Ctx::Ship].len(), n);
        assert_eq!(c.profiles[&Ctx::Ship][1].scale, 2.5);
    }
}
