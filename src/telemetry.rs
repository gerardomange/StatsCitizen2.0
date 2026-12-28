//! Hilo de telemetría: conexión con el SDK de CIG, acciones y demo.
use crate::{
    demo, detect,
    state::{mode, vehicle, Cmd, LinkState, Shared},
};
use sc_telemetry_client::{stream, trigger_game_action, ConnectionStatus, Passphrase};
use sc_telemetry_proto::v1::{TriggerGameActionStatus as St, VehicleMasterMode as Mm};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::mpsc::UnboundedReceiver;

pub const STEALTH_ON: &str = "v_master_mode_set_stealth";
pub const STEALTH_OFF: &str = "v_master_mode_set_scm";
const STALE: Duration = Duration::from_secs(5);

struct Conn {
    task: stream::GameTask,
    rx: stream::Receivers,
    pass: String,
}

/// La del juego manda; la pegada a mano solo entra si el juego no tiene o si la rechaza.
fn find_pass(sh: &Shared) -> Option<String> {
    let manual = sh.pass.lock().clone();
    if manual.is_some() {
        return manual;
    }
    let dir = sh.cfg.read().game_dir.clone();
    detect::installs(dir.as_deref()).iter().find_map(|d| detect::game_passphrase(d))
}

fn dial(sh: &Shared, pass: &str, after_rejection: bool) -> Option<Conn> {
    let parsed = Passphrase::parse(pass).ok()??;
    let (tx, rx) = stream::channels();
    let task = stream::spawn(
        stream::Dial { addr: sh.cfg.read().addr.clone(), passphrase: Some(parsed), after_rejection, fast_until: None },
        tx,
    );
    Some(Conn { task, rx, pass: pass.to_owned() })
}

pub fn status_text(s: St) -> &'static str {
    match s {
        St::Ok => "Done",
        St::UnknownAction => "The game does not know that action",
        St::MapInactive => "Not available right now",
        St::RateLimited => "Too fast, wait a moment",
        St::HoldNotAllowed => "That action cannot be held",
        St::Filtered => "Blocked by the game (menu or cutscene)",
        _ => "The game could not do it",
    }
}

pub async fn run(sh: Arc<Shared>, mut cmds: UnboundedReceiver<Cmd>, mut demo_on: bool) {
    let mut conn: Option<Conn> = None;
    let mut rejected: Option<String> = None;
    let mut next_try = Instant::now();
    let t0 = Instant::now();
    if demo_on {
        sh.live.write().demo(true);
    }
    let mut seq = 0u64;
    let mut demo_stealth = false;
    let mut tick = tokio::time::interval(Duration::from_millis(25));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = tick.tick() => {}
            c = cmds.recv() => match c {
                None => return,
                Some(Cmd::Demo(on)) => {
                    demo_on = on;
                    if let Some(c) = conn.take() { c.task.abort(); }
                    let mut l = sh.live.write();
                    l.drop_frame();
                    l.demo(on);
                    l.link = LinkState::Searching("Looking for the game".into());
                    l.actions = None;
                    next_try = Instant::now();
                }
                Some(Cmd::Reconnect) => {
                    if let Some(c) = conn.take() { c.task.abort(); }
                    rejected = None;
                    next_try = Instant::now();
                }
                Some(Cmd::Stealth) => stealth(&sh, conn.as_ref(), demo_on, &mut demo_stealth),
                Some(Cmd::Trigger(a)) => {
                    if demo_on { sh.live.write().say(format!("Demo: {a}"), true); } else { trigger(&sh, conn.as_ref(), a); }
                }
            }
        }
        let now = Instant::now();
        if demo_on {
            seq += 1;
            if seq % 2 == 0 {
                let f = demo::frame(seq, t0.elapsed().as_secs_f32(), demo_stealth);
                let cfg = sh.cfg.read().clone();
                let mut l = sh.live.write();
                l.link = LinkState::Demo;
                l.contract = Some(Arc::new(demo::contract()));
                l.ingest(Arc::new(f), now, &cfg);
            }
            continue;
        }
        let Some(c) = conn.as_mut() else {
            if now >= next_try {
                next_try = now + Duration::from_secs(3);
                let s2 = sh.clone();
                let pass = tokio::task::spawn_blocking(move || find_pass(&s2)).await.ok().flatten();
                match pass {
                    None => sh.live.write().link = LinkState::NeedPass,
                    Some(p) if rejected.as_deref() == Some(p.as_str()) => sh.live.write().link = LinkState::BadPass,
                    Some(p) => {
                        conn = dial(&sh, &p, rejected.is_some());
                        if conn.is_none() {
                            sh.live.write().link = LinkState::BadPass;
                        }
                    }
                }
            }
            continue;
        };
        if c.rx.actions.has_changed().unwrap_or(false) {
            sh.live.write().actions = c.rx.actions.borrow_and_update().clone();
        }
        let status = c.rx.status.borrow_and_update().clone();
        match status {
            ConnectionStatus::Unauthenticated => {
                rejected = Some(c.pass.clone());
                c.task.abort();
                conn = None;
                next_try = now + Duration::from_secs(1);
                let mut l = sh.live.write();
                l.drop_frame();
                l.link = LinkState::BadPass;
                continue;
            }
            ConnectionStatus::Connected => {
                if c.rx.frames.has_changed().unwrap_or(false) {
                    let f = c.rx.frames.borrow_and_update().clone();
                    let contract = c.rx.contract.borrow().current().and_then(|t| t.details.clone());
                    if let Some(f) = f {
                        let cfg = sh.cfg.read().clone();
                        let mut l = sh.live.write();
                        l.contract = contract;
                        l.ingest(f.into(), now, &cfg);
                    }
                }
                let mut l = sh.live.write();
                let has = l.frame.is_some();
                l.link = match has {
                    true if now.duration_since(l.at) > STALE => LinkState::Stale,
                    true => LinkState::Live,
                    false => LinkState::Searching("Connected, waiting for data".into()),
                };
            }
            _ => {
                let mut l = sh.live.write();
                if l.frame.is_some() {
                    l.drop_frame();
                    l.actions = None;
                }
                l.link = LinkState::Searching("The game is closed or telemetry is off".into());
            }
        }
    }
}

fn trigger(sh: &Arc<Shared>, conn: Option<&Conn>, action: String) {
    let link = conn.and_then(|c| c.rx.channel.borrow().clone());
    let sh = sh.clone();
    let Some(link) = link else {
        sh.live.write().say("Not connected to the game", false);
        return;
    };
    tokio::spawn(async move {
        let r = trigger_game_action(&link, &action, None).await;
        let stealth = matches!(action.as_str(), STEALTH_ON | STEALTH_OFF);
        let mut l = sh.live.write();
        if stealth {
            l.stealth_busy = false;
        }
        match r {
            Ok(St::Ok) if action == STEALTH_ON => l.say("Stealth requested", true),
            Ok(St::Ok) if action == STEALTH_OFF => l.say("Leaving Stealth", true),
            Ok(s) => l.say(status_text(s), s == St::Ok),
            Err(_) => l.say("The game did not answer", false),
        }
    });
}

/// Una pulsación, una sola acción del juego: entrar a Stealth, o volver a SCM si ya estás.
fn stealth(sh: &Arc<Shared>, conn: Option<&Conn>, demo_on: bool, demo_stealth: &mut bool) {
    if demo_on {
        *demo_stealth = !*demo_stealth;
        sh.live.write().say(if *demo_stealth { "Stealth (demo)" } else { "Leaving Stealth (demo)" }, true);
        return;
    }
    let action = {
        let mut l = sh.live.write();
        if l.stealth_busy {
            return;
        }
        let Some(f) = l.frame.clone().filter(|f| vehicle(f).is_some()) else {
            l.say("Board a ship first", false);
            return;
        };
        let a = if mode(&f) == Some(Mm::Stealth) { STEALTH_OFF } else { STEALTH_ON };
        if l.actions.as_ref().is_some_and(|x| x.is_empty()) {
            l.say("Turn on Game Telemetry Actions in the game", false);
            return;
        }
        if !l.actions.as_ref().is_some_and(|x| x.iter().any(|x| x.action_name == a)) {
            l.say("The game does not offer Stealth to apps", false);
            return;
        }
        l.stealth_busy = true;
        a
    };
    if conn.is_none_or(|c| c.rx.channel.borrow().is_none()) {
        sh.live.write().stealth_busy = false;
    }
    trigger(sh, conn, action.into());
}
