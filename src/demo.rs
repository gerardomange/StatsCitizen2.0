//! Datos simulados para probar sin el juego.
use crate::state::Frame;
use sc_telemetry_proto::v1::{self as pb, vehicle_annunciator::AnnunciatorState as Ann};

fn g(c: f32, m: f32) -> Option<pb::Gauge> {
    Some(pb::Gauge { current: c, max: m })
}
fn av(active: bool) -> Option<pb::Availability> {
    Some(pb::Availability { enabled: true, active })
}
fn loc(id: &str, n: &str) -> pb::LocationName {
    pb::LocationName { id: id.into(), display_name: n.into() }
}

fn base(seq: u64, t: f32, seated: bool) -> Frame {
    Frame {
        header: Some(pb::FrameHeader { sequence: seq, game_time_unix_ms: 0 }),
        game: Some(pb::GameFrame {
            state: pb::GameState::InGame as i32,
            menu_open: false,
            game_mode: "SC_Default".into(),
            debug: Some(pb::GameDebugInfo {
                fps: 92.0 + 9.0 * (t * 0.7).sin(),
                frame_time_ms: 10.9,
                main_thread_ms: 8.4 + (t * 0.9).sin(),
                render_thread_ms: 6.1,
                gpu_ms: Some(9.8 + (t * 0.5).cos()),
                vram: Some(pb::VideoMemory { used_mb: 11240, budget_mb: 15100 }),
                network: Some(pb::NetworkStats { ping_ms: 48.0 + 6.0 * (t * 0.4).sin(), packet_loss_percent: 0.0, bits_per_second_in: 900_000, bits_per_second_out: 120_000 }),
                server: Some(pb::ServerPerformance { fps: 28.5, min_frame_time_ms: 30.0, max_frame_time_ms: 41.0, hitch_count: 0 }),
                universe_time_unix_ms: 0,
                shard_id: Some("demo".into()),
                shard_name: Some("DEMO-01".into()),
            }),
            ..Default::default()
        }),
        actor: Some(pb::ActorFrame {
            vitals: Some(pb::ActorVitals {
                health: g(92.0, 100.0),
                oxygen: g(97.0, 100.0),
                hunger: g(64.0, 100.0),
                thirst: g(48.0, 100.0),
                body_temperature: g(36.8, 45.0),
                heart_rate: 78.0 + 8.0 * (t * 0.6).sin(),
                gravity: 0.35,
                pressure: 0.62,
                intoxication_level: 0,
                ..Default::default()
            }),
            state: Some(pb::ActorState {
                locomotion: if seated { pb::ActorLocomotionState::Seated } else { pb::ActorLocomotionState::OnFoot } as i32,
                crew_role: if seated { pb::ActorCrewRole::Pilot as i32 } else { 0 },
                uec_balance: 1_259_470 + (t as i64 / 40) * 4200,
                location: Some(pb::ActorLocation {
                    hierarchy: vec![loc("s", "Stanton"), loc("p", "Crusader"), loc("m", "Cellin"), loc("l", "Gallete Family Farms")],
                    jurisdiction: Some(loc("j", "Crusader Industries")),
                    armistice_zone: !seated,
                }),
                player_name: "Demo_Pilot".into(),
                ..Default::default()
            }),
            environment: Some(pb::ActorEnvironment { external_temperature: -28.0, ambient_radiation_rate: 0.0, breathable_atmosphere: false }),
        }),
        ..Default::default()
    }
}

pub fn on_foot(seq: u64, t: f32) -> Frame {
    base(seq, t, false)
}

pub fn flying(seq: u64, t: f32) -> Frame {
    ship(seq, t, "ORIG_300i", "Origin 300i", "Origin Jumpworks", pb::VehicleMasterMode::Scm)
}

pub fn ship(seq: u64, t: f32, class: &str, name: &str, maker: &str, mm: pb::VehicleMasterMode) -> Frame {
    let mut f = base(seq, t, true);
    let n = Ann::Nominal as i32;
    f.vehicle = Some(pb::VehicleFrame {
        state: Some(pb::VehicleState {
            name: name.into(),
            class_name: class.into(),
            manufacturer: maker.into(),
            r#type: pb::VehicleType::Spaceship as i32,
            lights_enabled: true,
            doors: Some(pb::VehicleDoorState { open_state: 2, lock_state: 2 }),
            annunciators: Some(pb::VehicleAnnunciator { pwr: n, wpn: n, thr: n, shld: n, cool: n, qdrv: n, radr: n, prox: n, hit: n, misl: n }),
            flight: Some(pb::VehicleFlight {
                state: Some(pb::VehicleFlightState { is_landed: false, gear: Some(1), vtol: Some(1), transformation: None }),
                settings: Some(pb::VehicleFlightSettings {
                    ifcs_coupled: av(true),
                    ifcs_esp: av(true),
                    ifcs_gravity_compensation: av(true),
                    ifcs_g_safe: av(true),
                    ifcs_cruise_mode: av(false),
                    ifcs_speed_limiter: av(false),
                    ifcs_proximity_assist: av(true),
                    ifcs_stability: av(true),
                    ifcs_core: av(true),
                    ifcs_wind_compensation: av(true),
                    ..Default::default()
                }),
                instruments: Some(pb::VehicleFlightInstruments {
                    speed: 214.0 + 38.0 * (t * 0.45).sin(),
                    hydrogen_fuel: (0.81 - t * 0.0006).max(0.3),
                    quantum_fuel: Some(0.64),
                    g_meter: g(1.4 + 1.8 * (t * 0.8).sin(), 5.2),
                    boost: Some(pb::VehicleThrusterBoost { engaged: (t * 0.3).sin() > 0.6, output: (t * 0.3).sin().max(0.0), reserves: 0.72 + 0.25 * (t * 0.2).cos(), critical: false }),
                    altitude: Some(4280.0 + 240.0 * (t * 0.2).sin()),
                    radar_altitude: 1260.0 + 180.0 * (t * 0.2).sin(),
                    vertical_speed_indicator: 36.0 * (t * 0.2).cos(),
                    atmospheric_density: 0.0,
                    heading: (t * 4.0).rem_euclid(360.0),
                }),
            }),
            power: Some(pb::VehiclePowerState { powerplants: true, engines: true, weapons: true, coolers: true, life_support: true, gravity_generators: true, sensors: true, shield_generators: true, shield_emitters: true }),
            shields: Some(pb::VehicleShields { level: 0.86, faces: vec![0.95, 0.78, 0.55 + 0.35 * (t * 0.5).sin(), 1.0] }),
            health: Some(0.94),
            master_mode: Some(pb::VehicleMasterModeState { mode: mm as i32, spooled: true }),
            quantum_travel: Some(pb::VehicleQuantumTravel { state: pb::QuantumTravelState::Idle as i32, ..Default::default() }),
        }),
        ..Default::default()
    });
    f.weapons = Some(pb::WeaponsFrame {
        settings: Some(pb::WeaponsSettings { gimbals_locked: false, ..Default::default() }),
        preset_index: 0,
        preset_name: "All guns".into(),
        weapons: (0..3).map(|i| pb::WeaponState { name: format!("Repetidor {i}"), is_powered: true, ready_to_fire: i != 2, contained_in_preset: true }).collect(),
        countermeasures: vec![pb::Countermeasures { r#type: 1, amount: 24 }, pb::Countermeasures { r#type: 2, amount: 6 }],
    });
    f
}

pub fn contract() -> pb::ContractDetails {
    pb::ContractDetails {
        contract_id: "demo".into(),
        title: "Delivery to Seraphim Station".into(),
        giver_name: "Covalex Shipping".into(),
        current_objective: Some(pb::ContractObjective { text: "Deliver 3/5 boxes to Seraphim Station".into() }),
        objectives_completed: 2,
        objectives_total: 4,
        ends_at_unix_ms: Some(chrono::Utc::now().timestamp_millis() + 41 * 60_000),
    }
}

pub fn session() -> crate::session::Session {
    use crate::session::*;
    let now = now_ms();
    let m = |n: i64| now - n * 60_000;
    let mut s = Session::new(String::new(), m(134));
    s.balance(m(132), 1_140_000);
    let job = |s: &mut Session, id: &str, name: &str, a: i64, z: i64, pay: i64, steps: &[&str]| {
        s.accept(m(a), id, name);
        for (n, t) in steps.iter().enumerate() {
            s.objective(m(a - 1 - n as i64), id, &format!("{id}{n}"), t, Some(if z > 0 || n + 1 < steps.len() { Status::Completed } else { Status::Active }));
        }
        if z > 0 {
            s.finish(m(z), id, name, Status::Completed);
            let b = s.uec.unwrap_or(0);
            s.balance(m(z) + 900, b + pay);
        }
    };
    let buy = |s: &mut Session, at: i64, cost: i64, what: &str| {
        s.bought(m(at), cost, what.into());
        let b = s.uec.unwrap_or(0);
        s.balance(m(at) + 500, b - cost);
    };
    buy(&mut s, 128, 9_650, "Hydrogen refuel");
    job(&mut s, "a", "Bounty: Rook Halvard", 124, 101, 48_500, &["Go to Yela", "Neutralize Rook Halvard"]);
    buy(&mut s, 97, 2_380, "MedPen ×5");
    job(&mut s, "b", "Clear the Outpost", 92, 66, 61_200, &["Travel to Cellin", "Defeat the hostiles"]);
    s.note(m(71), Note::Bad, "You died", "");
    s.deaths = 1;
    buy(&mut s, 63, 14_200, "P4-AR Rifle");
    s.accept(m(60), "c", "Salvage Rights: Drake Caterpillar");
    s.finish(m(41), "c", "", Status::Failed);
    job(&mut s, "d", "Small Cargo Haul to Area18", 38, 14, 36_000, &["Collect 16 SCU", "Deliver at Riker Spaceport"]);
    job(&mut s, "e", "Delivery to Seraphim Station", 12, 0, 0, &["Collect the boxes", "Deliver 3/5 boxes to Seraphim Station"]);
    s.fly("ORIG_300i", "Origin 300i", 3_050.0);
    s.fly("AEGS_Gladius", "Aegis Gladius", 1_720.0);
    s.fly("RSI_Perseus", "RSI Perseus", 940.0);
    s.foot_secs = 1_380.0;
    s.jumps = 6;
    s.top_speed = 1_187.0;
    s.max_g = 9.4;
    s
}

/// Recorrido de 90 s: a pie, Origin, quantum, a pie, Aegis con alarmas y aterrizaje.
pub fn frame(seq: u64, t: f32, stealth: bool) -> Frame {
    use pb::VehicleMasterMode as Mm;
    let p = t.rem_euclid(90.0);
    let mm = |m| if stealth { Mm::Stealth } else { m };
    match p {
        p if p < 5.0 => on_foot(seq, t),
        p if p < 28.0 => ship(seq, t, "ORIG_300i", "Origin 300i", "Origin Jumpworks", mm(Mm::Scm)),
        p if p < 44.0 => {
            let mut f = ship(seq, t, "ORIG_300i", "Origin 300i", "Origin Jumpworks", mm(Mm::Navigation));
            let v = f.vehicle.as_mut().unwrap().state.as_mut().unwrap();
            let align = p < 32.0;
            let k = if align { (p - 28.0) / 4.0 } else { (p - 32.0) / 12.0 };
            v.quantum_travel = Some(pb::VehicleQuantumTravel {
                state: if align { pb::QuantumTravelState::Aligning } else { pb::QuantumTravelState::Traveling } as i32,
                spool_ratio: if align { k } else { 1.0 },
                calibration_ratio: if align { (k * 1.3).min(1.0) } else { 1.0 },
                destination: Some(loc("d", "Seraphim Station")),
                eta_seconds: (!align).then_some((1.0 - k) * 164.0),
                remaining_distance_m: (!align).then_some((1.0 - k as f64) * 38.4e9),
            });
            let i = v.flight.as_mut().unwrap().instruments.as_mut().unwrap();
            i.altitude = None;
            i.radar_altitude = f32::MAX;
            f
        }
        p if p < 49.0 => on_foot(seq, t),
        p => {
            let mut f = ship(seq, t, "AEGS_Gladius", "Aegis Gladius", "Aegis Dynamics", mm(Mm::Scm));
            let v = f.vehicle.as_mut().unwrap().state.as_mut().unwrap();
            if (58.0..68.0).contains(&p) {
                let a = v.annunciators.as_mut().unwrap();
                a.misl = Ann::MajorFlashing as i32;
                a.shld = Ann::MinorOn as i32;
                v.shields = Some(pb::VehicleShields { level: 0.18, faces: vec![0.1, 0.3, 0.06, 0.4] });
                v.health = Some(0.71);
            }
            if p > 72.0 {
                let k = (p - 72.0) / 18.0;
                let fl = v.flight.as_mut().unwrap();
                fl.state.as_mut().unwrap().gear = Some(if k > 0.4 { 3 } else { 1 });
                let i = fl.instruments.as_mut().unwrap();
                i.radar_altitude = 220.0 * (1.0 - k) + 1.0;
                i.vertical_speed_indicator = -12.0 * (1.0 - k) - 0.6;
                i.speed = 30.0 * (1.0 - k) + 2.0;
            }
            f
        }
    }
}
