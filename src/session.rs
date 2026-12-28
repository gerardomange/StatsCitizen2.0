//! Una sesión de juego: dinero, contratos, naves y lo que fue pasando. Se guarda en disco.
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Status {
    Active,
    Completed,
    Failed,
    Abandoned,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Objective {
    pub id: String,
    pub text: String,
    pub status: Status,
    /// Abierto, pero el juego ya no lo muestra.
    #[serde(default)]
    pub hidden: bool,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Contract {
    pub id: String,
    pub name: String,
    pub accepted: i64,
    pub ended: Option<i64>,
    pub status: Status,
    pub reward: Option<i64>,
    pub objectives: Vec<Objective>,
}
impl Contract {
    pub fn title(&self) -> &str {
        if self.name.is_empty() { "Unnamed contract" } else { &self.name }
    }
    pub fn current(&self) -> Option<&Objective> {
        self.objectives.iter().rev().find(|o| o.status == Status::Active && !o.hidden)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Source {
    Unknown,
    Contract,
    Shop,
    Away,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Money {
    pub at: i64,
    pub amount: i64,
    pub label: String,
    pub source: Source,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct ShipTime {
    pub class: String,
    pub name: String,
    pub secs: f64,
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Note {
    Contract,
    Good,
    Bad,
    Money,
    Travel,
    Ship,
    Place,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Entry {
    pub at: i64,
    pub note: Note,
    pub text: String,
    #[serde(default)]
    pub detail: String,
}

#[derive(Clone, Debug)]
struct Cause {
    at: i64,
    /// Con signo. `None`: se sabe que entra dinero, pero no cuánto.
    amount: Option<i64>,
    label: String,
    source: Source,
    contract: Option<String>,
}

#[derive(Clone, Default, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Session {
    pub id: String,
    pub start: i64,
    pub end: i64,
    pub uec: Option<i64>,
    pub earned: i64,
    pub spent: i64,
    /// (momento, neto) para la gráfica.
    pub curve: Vec<(i64, i64)>,
    pub money: Vec<Money>,
    pub contracts: Vec<Contract>,
    pub ships: Vec<ShipTime>,
    pub foot_secs: f64,
    pub feed: Vec<Entry>,
    pub deaths: u32,
    pub jumps: u32,
    pub top_speed: f32,
    pub max_g: f32,
    /// Hasta dónde se leyó el Game.log.
    pub log_pos: u64,
    #[serde(skip)]
    synced: bool,
    #[serde(skip)]
    causes: Vec<Cause>,
    #[serde(skip)]
    pub orders: Vec<(String, i64, String)>,
}

const WINDOW: i64 = 30_000;

impl Session {
    pub fn new(id: String, start: i64) -> Self {
        Self { id, start, end: start, ..Default::default() }
    }
    pub fn net(&self) -> i64 {
        self.earned - self.spent
    }
    pub fn secs(&self) -> f32 {
        (self.end - self.start).max(0) as f32 / 1000.0
    }
    /// Neto por hora desde que se ve el saldo. Antes de cinco minutos sería ruido.
    pub fn per_hour(&self) -> Option<i64> {
        let ms = self.end - self.curve.first()?.0;
        (ms > 300_000).then(|| (self.net() as f64 / ms as f64 * 3_600_000.0) as i64)
    }
    pub fn count(&self, s: Status) -> usize {
        self.contracts.iter().filter(|c| c.status == s).count()
    }
    pub fn touch(&mut self, at: i64) {
        if self.start == 0 {
            self.start = at;
        }
        self.end = self.end.max(at);
    }
    pub fn note(&mut self, at: i64, note: Note, text: impl Into<String>, detail: impl Into<String>) {
        self.feed.push(Entry { at, note, text: text.into(), detail: detail.into() });
        if self.feed.len() > 600 {
            self.feed.remove(0);
        }
    }

    fn book(&mut self, at: i64, amount: i64, label: String, source: Source) {
        if amount > 0 { self.earned += amount } else { self.spent -= amount }
        self.money.push(Money { at, amount, label, source });
        if self.money.len() > 1500 {
            self.money.remove(0);
        }
        self.curve.push((at, self.net()));
        if self.curve.len() > 600 {
            // Se conserva el inicio y se adelgaza lo demás.
            let mut n = 0;
            self.curve.retain(|_| { n += 1; n == 1 || n % 2 == 0 || n > 500 });
        }
    }
    fn reward(&mut self, id: &Option<String>, amount: i64) {
        if let Some(c) = id.as_ref().and_then(|i| self.contracts.iter_mut().find(|c| c.id == *i)) {
            c.reward = Some(amount);
        }
    }

    /// Saldo que manda el juego. 0 es "todavía no llega".
    pub fn balance(&mut self, at: i64, u: i64) {
        if u <= 0 {
            return;
        }
        let first = !std::mem::replace(&mut self.synced, true);
        match self.uec.replace(u) {
            None => self.curve.push((at, self.net())),
            Some(p) if p == u => {}
            Some(p) if first => self.book(at, u - p, "While StatsCitizen was closed".into(), Source::Away),
            Some(p) => {
                let d = u - p;
                self.causes.retain(|c| (at - c.at).abs() < WINDOW);
                let hit = self.causes.iter().position(|c| c.amount.is_some_and(|a| (a - d).abs() <= 1)).or_else(|| self.causes.iter().position(|c| c.amount.is_none() && d > 0));
                match hit.map(|i| self.causes.remove(i)) {
                    Some(c) => {
                        self.reward(&c.contract, d);
                        self.book(at, d, c.label, c.source);
                    }
                    None => self.book(at, d, if d > 0 { "Income" } else { "Expense" }.into(), Source::Unknown),
                }
            }
        }
    }
    /// El log dijo por qué se movió el saldo; puede llegar antes o después del cambio.
    fn cause(&mut self, c: Cause) {
        let hit = self.money.iter().rposition(|m| m.source == Source::Unknown && (m.at - c.at).abs() < WINDOW && c.amount.map_or(m.amount > 0, |a| (m.amount - a).abs() <= 1));
        match hit {
            Some(i) => {
                let m = &mut self.money[i];
                (m.label, m.source) = (c.label, c.source);
                let a = m.amount;
                self.reward(&c.contract, a);
            }
            None => self.causes.push(c),
        }
    }
    pub fn bought(&mut self, at: i64, cost: i64, label: String) {
        if cost <= 0 {
            return;
        }
        if self.synced {
            self.cause(Cause { at, amount: Some(-cost), label, source: Source::Shop, contract: None });
        } else if self.uec.is_none() {
            // Compra de antes de abrir la app: solo el log la conoce.
            self.book(at, -cost, label, Source::Shop);
        }
    }

    fn contract(&mut self, at: i64, id: &str) -> &mut Contract {
        if let Some(i) = self.contracts.iter().position(|c| c.id == id) {
            return &mut self.contracts[i];
        }
        self.contracts.push(Contract { id: id.into(), name: String::new(), accepted: at, ended: None, status: Status::Active, reward: None, objectives: vec![] });
        self.contracts.last_mut().unwrap()
    }
    pub fn accept(&mut self, at: i64, id: &str, name: &str) {
        let c = self.contract(at, id);
        if c.status != Status::Active {
            *c = Contract { id: id.into(), name: c.name.clone(), accepted: at, ended: None, status: Status::Active, reward: None, objectives: vec![] };
        }
        if !name.is_empty() {
            c.name = name.into();
        }
        let t = c.title().to_owned();
        self.note(at, Note::Contract, t, "Accepted");
    }
    pub fn finish(&mut self, at: i64, id: &str, name: &str, st: Status) {
        let known = self.contracts.iter().any(|c| c.id == id);
        // El cierre interno de una misión que nunca se vio no es un contrato del jugador.
        if !known && name.is_empty() {
            return;
        }
        let c = self.contract(at, id);
        if c.name.is_empty() {
            c.name = name.into();
        }
        // El aviso en pantalla y <EndMission> cuentan lo mismo: vale el primero.
        if c.status != Status::Active {
            return;
        }
        c.status = st;
        c.ended = Some(at);
        if st == Status::Completed {
            c.objectives.iter_mut().filter(|o| o.status == Status::Active).for_each(|o| o.status = st);
        }
        let t = c.title().to_owned();
        match st {
            Status::Completed => {
                self.note(at, Note::Good, t.clone(), "Completed");
                if self.synced {
                    self.cause(Cause { at, amount: None, label: t, source: Source::Contract, contract: Some(id.into()) });
                }
            }
            Status::Failed => self.note(at, Note::Bad, t, "Failed"),
            _ => self.note(at, Note::Contract, t, "Abandoned"),
        }
    }
    pub fn objective(&mut self, at: i64, cid: &str, oid: &str, text: &str, st: Option<Status>) {
        let c = self.contract(at, cid);
        let Some(st) = st else {
            c.objectives.retain(|o| o.id != oid);
            return;
        };
        match c.objectives.iter_mut().find(|o| o.id == oid) {
            Some(o) => {
                (o.status, o.hidden) = (st, false);
                if !text.is_empty() {
                    o.text = text.into()
                }
            }
            None => c.objectives.push(Objective { id: oid.into(), text: text.into(), status: st, hidden: false }),
        }
    }
    /// Cambio interno de un objetivo; solo cuenta si ya se había mostrado.
    pub fn objective_state(&mut self, cid: &str, oid: &str, st: Option<Status>) {
        if let Some(o) = self.contracts.iter_mut().find(|c| c.id == cid).and_then(|c| c.objectives.iter_mut().find(|o| o.id == oid)) {
            match st {
                Some(s) => (o.status, o.hidden) = (s, false),
                None => o.hidden = o.status == Status::Active,
            }
        }
    }

    pub fn fly(&mut self, class: &str, name: &str, secs: f64) {
        match self.ships.iter_mut().find(|s| s.class == class) {
            Some(s) => s.secs += secs,
            None => self.ships.push(ShipTime { class: class.into(), name: name.into(), secs }),
        }
    }

    /// Lo más nuevo primero: avisos y dinero juntos.
    pub fn timeline(&self, max: usize) -> Vec<Entry> {
        let mut v: Vec<Entry> = self.feed.iter().rev().take(max).cloned().collect();
        // Un contrato pagado es un solo renglón: su nombre y lo que dejó.
        for e in v.iter_mut().filter(|e| e.note == Note::Good) {
            if let Some(r) = self.contracts.iter().find(|c| c.ended == Some(e.at) && c.title() == e.text).and_then(|c| c.reward) {
                (e.note, e.detail) = (Note::Money, crate::modules::signed(r));
            }
        }
        v.extend(self.money.iter().rev().filter(|m| m.source != Source::Contract).take(max).map(|m| Entry { at: m.at, note: Note::Money, text: m.label.clone(), detail: crate::modules::signed(m.amount) }));
        v.sort_by_key(|e| -e.at);
        v.truncate(max);
        v
    }
    pub fn worth_keeping(&self) -> bool {
        self.secs() > 60.0 || !self.contracts.is_empty() || !self.money.is_empty()
    }
    pub fn save(&self) -> anyhow::Result<()> {
        if self.id.is_empty() || !self.worth_keeping() {
            return Ok(());
        }
        let p = folder().join(format!("{}.json", self.id));
        let tmp = p.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec(self)?)?;
        fs::rename(tmp, p)?;
        Ok(())
    }
    pub fn load(id: &str) -> Option<Self> {
        serde_json::from_slice(&fs::read(folder().join(format!("{id}.json"))).ok()?).ok()
    }
}

pub fn folder() -> PathBuf {
    let d = crate::config::dir().join("sessions");
    let _ = fs::create_dir_all(&d);
    d
}
pub fn all() -> Vec<Session> {
    let mut v: Vec<Session> = fs::read_dir(folder())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_slice(&fs::read(e.path()).ok()?).ok())
        .collect();
    v.sort_by_key(|s| -s.start);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn money_finds_its_reason_in_any_order() {
        let mut s = Session::new("x".into(), 0);
        s.balance(1000, 100_000);
        s.accept(2000, "m1", "Bounty");
        s.finish(60_000, "m1", "", Status::Completed);
        s.balance(61_000, 145_000);
        assert_eq!((s.contracts[0].reward, s.money[0].label.as_str()), (Some(45_000), "Bounty"));
        // El saldo baja antes de que el log se lea.
        s.balance(90_000, 144_048);
        s.bought(90_400, 952, "Medpen".into());
        assert_eq!((s.money[1].label.as_str(), s.money[1].source), ("Medpen", Source::Shop));
        // Un ingreso sin explicación, mucho después.
        s.balance(500_000, 144_148);
        assert_eq!(s.money[2].label, "Income");
        assert_eq!((s.earned, s.spent, s.net()), (45_100, 952, 44_148));
        s.finish(600_000, "m1", "", Status::Failed);
        assert_eq!(s.count(Status::Completed), 1);
    }
    #[test]
    fn purchases_before_opening_count_once() {
        let mut s = Session::new("x".into(), 0);
        s.bought(10, 500, "Ammo".into());
        s.balance(2000, 9_000);
        assert_eq!((s.spent, s.earned), (500, 0));
        // Al reabrir la app, el hueco se junta en un solo movimiento.
        let mut r: Session = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        r.bought(3000, 100, "Water".into());
        r.balance(4000, 8_900);
        assert_eq!((r.spent, r.money.last().unwrap().source), (600, Source::Away));
    }
}
