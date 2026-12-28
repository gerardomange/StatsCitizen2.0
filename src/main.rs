#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use statscitizen::{config::Config, detect, overlay, state::Shared, telemetry, ui};

fn main() {
    std::panic::set_hook(Box::new(|i| {
        let _ = std::fs::write(statscitizen::config::dir().join("error.txt"), format!("{i}\n"));
    }));
    let args: Vec<String> = std::env::args().skip(1).collect();
    if overlay::tray::wake_other() {
        return;
    }
    unsafe {
        use windows::Win32::UI::HiDpi::*;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let (sh, rx) = Shared::new(Config::load());
    *sh.pass.lock() = detect::load_pass();
    let demo = args.iter().any(|a| a == "--demo");
    let s = sh.clone();
    std::thread::Builder::new()
        .name("telemetry".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("tokio");
            rt.block_on(telemetry::run(s, rx, demo));
        })
        .expect("hilo de telemetría");
    statscitizen::gamelog::spawn(sh.clone());
    let _overlay = overlay::spawn(sh.clone());
    if let Err(e) = ui::run(sh, args.iter().any(|a| a == "--oculto")) {
        let _ = std::fs::write(statscitizen::config::dir().join("error.txt"), format!("ventana: {e}\n"));
    }
}
