//! Game.log: contratos, objetivos y compras. Solo se lee; nada sale de la PC.
use crate::{
    detect,
    session::{self, Note, Session, Status},
    state::Shared,
};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{atomic::Ordering::Relaxed, Arc},
    time::{Duration, Instant},
};

fn stamp(l: &str) -> Option<i64> {
    let t = l.strip_prefix('<')?.split('>').next()?;
    if t.len() < 20 {
        return None;
    }
    chrono::DateTime::parse_from_rfc3339(t).ok().map(|d| d.timestamp_millis())
}
/// `name[valor]` o `Name: [valor]`.
fn field<'a>(l: &'a str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(i) = l[from..].find(name) {
        let r = l[from + i + name.len()..].trim_start_matches([':', ' ']);
        if let Some(r) = r.strip_prefix('[') {
            return Some(r.split(']').next()?.trim().trim_matches(['<', '>'])).filter(|s| !s.is_empty());
        }
        from += i + name.len();
    }
    None
}
fn real(id: &str) -> bool {
    id.chars().any(|c| c.is_ascii_alphanumeric() && c != '0')
}
/// Quita las marcas del juego: `<EM4>[800 Rep]</EM4>`, `~mission(x)` y espacios de más.
fn clean(s: &str) -> String {
    let mut o = String::new();
    let mut r = s;
    while let Some(i) = r.find('<') {
        o.push_str(&r[..i]);
        let Some(e) = r[i..].find('>') else {
            r = &r[i..];
            break;
        };
        let tag = &r[i + 1..i + e];
        r = &r[i + e + 1..];
        if tag.starts_with("EM") {
            if let Some(c) = r.find("</EM") {
                r = r[c..].split_once('>').map_or("", |x| x.1);
            }
        }
    }
    o.push_str(r);
    while let Some(i) = o.find('~') {
        let Some(e) = o[i..].find(')') else { break };
        o.replace_range(i..=i + e, "");
    }
    o.split_whitespace().collect::<Vec<_>>().join(" ").trim_end_matches(':').trim().to_owned()
}
pub fn nice(raw: &str) -> String {
    raw.trim_start_matches("SCShop_").split(['_', ' ']).filter(|s| !s.is_empty() && !(s.len() > 5 && s.bytes().all(|b| b.is_ascii_digit()))).map(|w| { let mut c = w.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) }).collect::<Vec<_>>().join(" ")
}

/// Junta los avisos que el juego parte en varios renglones.
#[derive(Default)]
pub struct Reader {
    half: Option<(String, u8)>,
}
impl Reader {
    pub fn line(&mut self, l: &str, s: &mut Session) {
        if let Some((mut j, n)) = self.half.take() {
            let rest = if l.starts_with("<20") { l.split_once('>').map_or("", |x| x.1) } else { l };
            j.push(' ');
            j.push_str(rest.trim());
            if l.contains("to queue") || n >= 3 {
                parse(&j, s);
            } else {
                self.half = Some((j, n + 1));
            }
            return;
        }
        if l.contains("Added notification \"") && !l.contains("to queue") {
            self.half = Some((l.to_owned(), 1));
            return;
        }
        parse(l, s);
    }
}

fn parse(l: &str, s: &mut Session) {
    let Some(at) = stamp(l) else { return };
    s.touch(at);
    let mid = || field(l, "MissionId").or_else(|| field(l, "mission_id")).filter(|i| real(i));
    if let Some(i) = l.find("Added notification \"") {
        let t = &l[i + 20..];
        let t = clean(&t[..t.find("\" [").unwrap_or(t.len())]);
        let (head, body) = t.split_once(':').map_or((t.as_str(), ""), |(a, b)| (a, b.trim()));
        let obj = || field(l, "ObjectiveId").filter(|i| real(i));
        match (head, mid()) {
            ("Contract Accepted", Some(m)) => s.accept(at, m, body),
            ("Contract Complete", Some(m)) => s.finish(at, m, body, Status::Completed),
            ("Contract Failed", Some(m)) => s.finish(at, m, body, Status::Failed),
            ("New Objective", Some(m)) => { obj().map(|o| s.objective(at, m, o, body, Some(Status::Active))); }
            ("Objective Complete", Some(m)) => { obj().map(|o| s.objective(at, m, o, body, Some(Status::Completed))); }
            ("Objective Failed", Some(m)) => { obj().map(|o| s.objective(at, m, o, body, Some(Status::Failed))); }
            ("Objective Withdrawn", Some(m)) => { obj().map(|o| s.objective(at, m, o, body, None)); }
            _ => {
                if let Some(j) = t.strip_prefix("Entered ").and_then(|t| t.strip_suffix(" Jurisdiction")) {
                    let (j, dup) = (j.to_owned(), s.feed.iter().rev().find(|e| e.note == Note::Place).is_some_and(|e| e.text == j));
                    if !dup {
                        s.note(at, Note::Place, j, "Jurisdiction");
                    }
                }
            }
        }
    } else if l.contains("<EndMission>") {
        let how = field(l, "CompletionType").unwrap_or("").to_lowercase();
        let st = if ["abandon", "cancel", "deactivate"].iter().any(|x| how.contains(x)) {
            Status::Abandoned
        } else if how.contains("fail") {
            Status::Failed
        } else if how.contains("complete") || how.contains("success") {
            Status::Completed
        } else {
            return;
        };
        if let Some(m) = mid() {
            s.finish(at, m, "", st);
        }
    } else if l.contains("<ObjectiveUpserted>") {
        let part = |a: &str| l.split(a).nth(1).and_then(|r| r.split(" - ").next()).map(str::trim);
        let (Some(m), Some(o), Some(st)) = (part("mission_id "), part("objective_id "), part("state ")) else { return };
        let st = st.trim_start_matches("MISSION_OBJECTIVE_STATE_");
        let hidden = l.split("flags=").nth(1).is_some_and(|f| f.split(|c: char| !c.is_ascii_alphabetic() && c != '|').next().is_some_and(|f| f.split('|').any(|f| f == "Hidden" || f == "HiddenInUI")));
        if st.starts_with("COMPLETED") {
            s.objective_state(m, o, Some(Status::Completed));
        } else if st.starts_with("FAILED") {
            s.objective_state(m, o, Some(Status::Failed));
        } else if st.starts_with("INPROGRESS") || st.starts_with("IN_PROGRESS") {
            s.objective_state(m, o, (!hidden).then_some(Status::Active));
        }
    } else if l.contains("SendShopBuyRequest") {
        let (Some(k), Some(p)) = (field(l, "kioskId"), field(l, "client_price").and_then(|p| p.parse::<f64>().ok())) else { return };
        let n = field(l, "quantity").and_then(|q| q.parse::<i64>().ok()).unwrap_or(1).max(1);
        let item = nice(field(l, "itemName").unwrap_or("Item"));
        s.orders.push((k.into(), (p * n as f64).round() as i64, if n > 1 { format!("{item} ×{n}") } else { item }));
    } else if l.contains("RmShopFlowResponse") {
        let Some(k) = field(l, "kioskId") else { return };
        if let Some(i) = s.orders.iter().position(|o| o.0 == k) {
            let (_, cost, item) = s.orders.remove(i);
            if field(l, "result").is_some_and(|r| r.eq_ignore_ascii_case("success")) {
                s.bought(at, cost, item);
            }
        }
    } else if l.contains("<FatalCollision>") {
        let v = l.split("for vehicle ").nth(1).and_then(|v| v.split([' ', '[']).next()).unwrap_or("");
        s.note(at, Note::Bad, "Fatal collision", nice(v));
    }
}

/// Lee completo un log viejo.
pub fn read_file(p: &Path) -> Option<Session> {
    let b = std::fs::read(p).ok()?;
    let t = String::from_utf8_lossy(&b);
    let first = t.lines().find_map(stamp)?;
    let mut s = Session::new(first.to_string(), first);
    let mut r = Reader::default();
    t.lines().for_each(|l| r.line(l, &mut s));
    s.log_pos = b.len() as u64;
    Some(s)
}

struct Tail {
    path: PathBuf,
    id: String,
    pos: u64,
    rest: Vec<u8>,
    rd: Reader,
}

fn first_stamp(p: &Path) -> Option<i64> {
    let mut b = vec![0; 16 * 1024];
    let n = File::open(p).ok()?.read(&mut b).ok()?;
    String::from_utf8_lossy(&b[..n]).lines().find_map(stamp)
}

fn import_old(sh: &Shared, channel: &Path) {
    let known: Vec<String> = session::all().into_iter().map(|s| s.id).collect();
    for e in std::fs::read_dir(channel.join("logbackups")).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "log") && first_stamp(&p).is_some_and(|t| !known.contains(&t.to_string())) {
            if let Some(s) = read_file(&p) {
                let _ = s.save();
            }
        }
    }
    *sh.history.write() = session::all();
}

pub fn spawn(sh: Arc<Shared>) {
    let _ = std::thread::Builder::new().name("gamelog".into()).spawn(move || {
        *sh.history.write() = session::all();
        let (mut tail, mut looked, mut saved, mut imported): (Option<Tail>, Option<Instant>, Instant, Option<PathBuf>) = (None, None, Instant::now(), None);
        loop {
            if sh.quit.load(Relaxed) {
                return;
            }
            if looked.is_none_or(|t| t.elapsed() > Duration::from_secs(if tail.is_some() { 20 } else { 5 })) {
                looked = Some(Instant::now());
                let dir = sh.cfg.read().game_dir.clone();
                if let Some(ch) = detect::installs(dir.as_deref()).into_iter().next() {
                    if imported.as_ref() != Some(&ch) {
                        import_old(&sh, &ch);
                        imported = Some(ch.clone());
                    }
                    let path = ch.join("Game.log");
                    if let Some(t) = first_stamp(&path) {
                        let id = t.to_string();
                        if tail.as_ref().is_none_or(|x| x.id != id || x.path != path) {
                            let s = Session::load(&id).unwrap_or_else(|| Session::new(id.clone(), t));
                            tail = Some(Tail { path, id, pos: s.log_pos, rest: vec![], rd: Reader::default() });
                            let old = std::mem::replace(sh.live.write().real_mut(), s);
                            let _ = old.save();
                            *sh.history.write() = session::all();
                        }
                    }
                }
            }
            if let Some(t) = &mut tail {
                step(&sh, t);
            }
            if saved.elapsed() > Duration::from_secs(10) {
                saved = Instant::now();
                let s = sh.live.read().real().clone();
                let _ = s.save();
            }
            std::thread::sleep(Duration::from_millis(400));
        }
    });
}

fn step(sh: &Shared, t: &mut Tail) {
    let Ok(mut f) = File::open(&t.path) else { return };
    if f.metadata().map_or(0, |m| m.len()) < t.pos || f.seek(SeekFrom::Start(t.pos)).is_err() {
        // Se recortó: la búsqueda de cada 20 s decide si es otra sesión.
        return;
    }
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).unwrap_or(0);
        if n == 0 {
            return;
        }
        t.rest.extend_from_slice(&buf[..n]);
        t.pos += n as u64;
        let Some(end) = t.rest.iter().rposition(|b| *b == b'\n') else { continue };
        let text: Vec<u8> = t.rest.drain(..=end).collect();
        let text = String::from_utf8_lossy(&text);
        let mut l = sh.live.write();
        let s = l.real_mut();
        text.lines().for_each(|x| t.rd.line(x, s));
        s.log_pos = t.pos - t.rest.len() as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(t: &str) -> Session {
        let mut s = Session::new("t".into(), 0);
        let mut r = Reader::default();
        t.lines().for_each(|l| r.line(l, &mut s));
        s
    }
    #[test]
    fn contract_life() {
        let s = run(r#"<2026-11-21T10:00:00.000Z> [Notice] <SHUDEvent> Added notification "Contract Accepted:  People's Bounty <EM4>[800 Rep]</EM4>: " [71] to queue. New queue size: 1, MissionId: [ab-1], ObjectiveId: [] [Team]
<2026-11-21T10:01:00.000Z> [Notice] <SHUDEvent> Added notification "New Objective: Go to Glaciem Ring: " [72] to queue. New queue size: 1, MissionId: [ab-1], ObjectiveId: [o1] [Team]
<2026-11-21T10:02:00.000Z> [Notice] <ObjectiveUpserted> x mission_id ab-1 - objective_id o1 - state MISSION_OBJECTIVE_STATE_INPROGRESS - flags=Hidden|X
<2026-11-21T10:05:00.000Z> [Notice] <SHUDEvent> Added notification "Contract Complete: People's
<2026-11-21T10:05:00.000Z>  Bounty: " [73] to queue. New queue size: 1, MissionId: [ab-1], ObjectiveId: [] [Team]
<2026-11-21T10:05:01.000Z> [Notice] <EndMission> Ending mission MissionId[ab-1] CompletionType[Complete]
<2026-11-21T10:06:00.000Z> [Notice] <EndMission> Ending mission MissionId[zz-9] CompletionType[Abandon]"#);
        assert_eq!(s.contracts.len(), 1);
        let c = &s.contracts[0];
        assert_eq!((c.name.as_str(), c.status), ("People's Bounty", Status::Completed));
        assert!(c.objectives[0].hidden && c.objectives[0].text == "Go to Glaciem Ring");
        assert_eq!(s.secs(), 0.0 + (s.end - s.start) as f32 / 1000.0);
    }
    #[test]
    fn shop_and_places() {
        let s = run(r#"<2026-12-28T02:11:15.321Z> [Notice] <C::SendShopBuyRequest> Sending SShopBuyRequest - playerId[1] shopId[2] shopName[SCShop_X] kioskId[3] client_price[952.000000] itemClassGUID[3b] itemName[crlf_medpen_01] quantity[2]  [Team]
<2026-12-28T02:11:16.246Z> [Notice] <C::RmShopFlowResponse> Received ShopFlowResponse - playerId[1] shopId[2] shopName[X] kioskId[3] kioskState[Y] result[Success] type[Buying]
<2026-12-28T02:11:17.000Z> [Notice] <C::RmShopFlowResponse> Received ShopFlowResponse - playerId[1] shopId[2] shopName[X] kioskId[3] kioskState[Y] result[Success] type[Buying]
<2026-12-28T02:12:00.000Z> [Notice] <S> Added notification "Entered UEE Jurisdiction: " [8] to queue. New queue size: 1, MissionId: [00000000-0000], ObjectiveId: []"#);
        assert_eq!((s.spent, s.money.len(), s.money[0].label.as_str()), (1904, 1, "Crlf Medpen 01 ×2"));
        assert_eq!(s.feed[0].text, "UEE");
    }
}
