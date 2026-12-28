//! Atajos Ctrl+Alt+tecla. El juego se traga los atajos globales normales, así que se usa
//! un hook de teclado que solo mira estas combinaciones; lo demás pasa sin tocarse.
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{channel, Receiver, Sender},
    OnceLock,
};
use windows::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hot {
    Toggle,
    Edit,
    View,
    Stealth,
    /// Escape durante la edición.
    Done,
    /// Sube o baja la transparencia del vidrio.
    Glass(i32),
}
static TX: OnceLock<Sender<Hot>> = OnceLock::new();
pub static ENABLED: AtomicBool = AtomicBool::new(true);
/// Mientras se acomoda, Escape es nuestro sin importar qué ventana tenga el teclado.
pub static EDITING: AtomicBool = AtomicBool::new(false);
static HELD: AtomicBool = AtomicBool::new(false);

pub fn map(vk: u32) -> Option<Hot> {
    Some(match VIRTUAL_KEY(vk as u16) {
        VK_O => Hot::Toggle,
        VK_E => Hot::Edit,
        VK_M => Hot::View,
        VK_S => Hot::Stealth,
        VK_UP => Hot::Glass(1),
        VK_DOWN => Hot::Glass(-1),
        _ => return None,
    })
}

/// # Safety
/// `lp` debe apuntar a un `KBDLLHOOKSTRUCT` cuando `code` es `HC_ACTION`.
pub unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && EDITING.load(Ordering::Relaxed) {
        let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        if k.vkCode == VK_ESCAPE.0 as u32 {
            if let (WM_KEYDOWN | WM_SYSKEYDOWN, Some(t)) = (wp.0 as u32, TX.get()) {
                let _ = t.send(Hot::Done);
            }
            return LRESULT(1);
        }
    }
    if code == HC_ACTION as i32 && ENABLED.load(Ordering::Relaxed) {
        let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        if let Some(h) = map(k.vkCode) {
            let down = |v: VIRTUAL_KEY| GetAsyncKeyState(v.0 as i32) < 0;
            match wp.0 as u32 {
                // Alt izquierdo: AltGr también llega como Ctrl+Alt y sirve para escribir símbolos.
                WM_KEYDOWN | WM_SYSKEYDOWN if down(VK_CONTROL) && down(VK_LMENU) && !down(VK_RMENU) => {
                    let first = !HELD.swap(true, Ordering::Relaxed);
                    if first || matches!(h, Hot::Glass(_)) {
                        if let Some(t) = TX.get() {
                            let _ = t.send(h);
                        }
                    }
                    return LRESULT(1);
                }
                WM_KEYUP | WM_SYSKEYUP => HELD.store(false, Ordering::Relaxed),
                _ => {}
            }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

pub fn start() -> Receiver<Hot> {
    let (tx, rx) = channel();
    let _ = TX.set(tx);
    std::thread::Builder::new()
        .name("hotkeys".into())
        .spawn(|| unsafe {
            let Ok(h) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) else { return };
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {}
            let _ = UnhookWindowsHookEx(h);
        })
        .expect("hilo de atajos");
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escape_leaves_arranging_and_is_swallowed() {
        let (tx, rx) = channel();
        let _ = TX.set(tx);
        let k = KBDLLHOOKSTRUCT { vkCode: VK_ESCAPE.0 as u32, ..Default::default() };
        let press = || unsafe { hook(HC_ACTION as i32, WPARAM(WM_KEYDOWN as usize), LPARAM(&k as *const _ as isize)) };
        EDITING.store(true, Ordering::Relaxed);
        assert_eq!(press().0, 1);
        assert_eq!(rx.try_recv(), Ok(Hot::Done));
        EDITING.store(false, Ordering::Relaxed);
        press();
        assert!(rx.try_recv().is_err());
    }
}
