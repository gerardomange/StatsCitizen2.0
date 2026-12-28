//! Entra al modo de acomodo y sale por el mismo camino que un Escape real. edit_exit <salida.txt>
use statscitizen::{config::Config, hotkeys, overlay, state::Shared, telemetry};
use std::{fmt::Write, sync::atomic::Ordering::Relaxed, time::Duration};
use windows::{core::w, Win32::{Foundation::*, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};
fn visible() -> usize {
    let (mut n, mut last) = (0, None);
    while let Ok(h) = unsafe { FindWindowExW(None, last, w!("StatsCitizen2Overlay"), None) } {
        n += unsafe { IsWindowVisible(h) }.as_bool() as usize;
        last = Some(h);
    }
    n
}
fn main() {
    let (sh, rx) = Shared::new(Config { ver: 2, boot: false, ..Default::default() });
    let s = sh.clone();
    std::thread::spawn(move || tokio::runtime::Runtime::new().unwrap().block_on(telemetry::run(s, rx, true)));
    let _t = overlay::spawn(sh.clone());
    let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
    let mut o = String::new();
    wait(1500);
    for way in ["escape", "window key"] {
        sh.editing.store(true, Relaxed);
        wait(900);
        let _ = writeln!(o, "{way}: arranging, {} windows up", visible());
        if way == "escape" {
            let k = KBDLLHOOKSTRUCT { vkCode: VK_ESCAPE.0 as u32, ..Default::default() };
            let r = unsafe { hotkeys::hook(HC_ACTION as i32, WPARAM(WM_KEYDOWN as usize), LPARAM(&k as *const _ as isize)) };
            let _ = writeln!(o, "  swallowed {}", r.0 == 1);
        } else if let Ok(h) = unsafe { FindWindowW(w!("StatsCitizen2Overlay"), None) } {
            let _ = unsafe { PostMessageW(Some(h), WM_KEYDOWN, WPARAM(VK_ESCAPE.0 as usize), LPARAM(0)) };
        }
        wait(900);
        let _ = writeln!(o, "  editing {}, {} windows up", sh.editing.load(Relaxed), visible());
    }
    std::fs::write(std::env::args().nth(1).unwrap(), o).unwrap();
    std::process::exit(0);
}
