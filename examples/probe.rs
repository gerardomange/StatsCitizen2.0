//! Consulta de solo lectura: estado y acciones que ofrece el juego. No manda ninguna acción.
use sc_telemetry_client::{stream, Passphrase};
use std::time::Duration;
#[tokio::main]
async fn main() {
    let dirs = statscitizen::detect::installs(None);
    println!("instalaciones: {dirs:?}");
    println!("opciones: {:?}", dirs.first().and_then(|d| statscitizen::detect::options(d)));
    let Some(p) = dirs.iter().find_map(|d| statscitizen::detect::game_passphrase(d)) else { return println!("sin passphrase") };
    let (tx, rx) = stream::channels();
    let task = stream::spawn(stream::Dial { addr: "127.0.0.1:2942".into(), passphrase: Passphrase::parse(&p).unwrap(), after_rejection: false, fast_until: None }, tx);
    tokio::time::sleep(Duration::from_secs(4)).await;
    println!("estado: {:?}", *rx.status.borrow());
    if let Some(a) = &*rx.actions.borrow() {
        println!("{} acciones", a.len());
        for x in a.iter().filter(|x| ["power", "master", "cool", "stealth", "engineer"].iter().any(|k| x.action_name.contains(k) || x.category.contains(k))) {
            println!("  {} [{}]", x.action_name, x.category);
        }
    }
    if let Some(f) = &*rx.frames.borrow() {
        println!("contexto: {:?}", statscitizen::state::context(f));
        if let Some(v) = statscitizen::state::vehicle(f) {
            println!("nave: {} / {} / {}", v.name, v.class_name, v.manufacturer);
        }
        println!("partes: vehicle={} weapons={} actor={} debug={}", f.vehicle.is_some(), f.weapons.is_some(), f.actor.is_some(), f.game.as_ref().is_some_and(|g| g.debug.is_some()));
    }
    task.abort();
}
