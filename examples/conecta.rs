//! Lee la telemetría y el Game.log reales 12 s, sin ventanas ni acciones. Solo imprime conteos.
use statscitizen::{config::Config, gamelog, session::Status, state::*, telemetry};
use std::time::Duration;
fn main() {
    let (sh, rx) = Shared::new(Config::default());
    let s = sh.clone();
    std::thread::spawn(move || tokio::runtime::Runtime::new().unwrap().block_on(telemetry::run(s, rx, false)));
    gamelog::spawn(sh.clone());
    for _ in 0..2 {
        std::thread::sleep(Duration::from_secs(6));
        let l = sh.live.read();
        let s = &l.session;
        println!("{:?} | {:?} | {:.0} min | contracts {} done {} | money rows {} earned {} spent {} | ships {:?} | feed {} | log {} | history {}", l.link, l.ctx, s.secs() / 60.0, s.contracts.len(), s.count(Status::Completed), s.money.len(), s.earned, s.spent, s.ships.iter().map(|x| (x.name.clone(), x.secs as i32)).collect::<Vec<_>>(), s.feed.len(), s.log_pos, sh.history.read().len());
    }
}
