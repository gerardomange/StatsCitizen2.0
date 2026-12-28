//! Icono junto al reloj.
use crate::state::{Cmd, Shared};
use std::sync::{atomic::Ordering::Relaxed, Arc, OnceLock};
use windows::{
    core::{w, Result, PCWSTR},
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

static SH: OnceLock<Arc<Shared>> = OnceLock::new();
const CB: u32 = WM_APP + 1;
/// Otra copia de la app pide abrir la ventana.
pub const SHOW: u32 = WM_APP + 2;
pub const CLASS: PCWSTR = w!("StatsCitizen2Tray");

pub struct Tray {
    hwnd: HWND,
    added: bool,
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(sh) = SH.get() else { return DefWindowProcW(h, m, wp, lp) };
    match m {
        SHOW => crate::ui::show(sh),
        CB => match lp.0 as u32 {
            WM_LBUTTONUP => crate::ui::show(sh),
            WM_RBUTTONUP => menu(h, sh),
            _ => {}
        },
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

unsafe fn menu(h: HWND, sh: &Shared) {
    let Ok(m) = CreatePopupMenu() else { return };
    let on = sh.cfg.read().overlay_on;
    let add = |id: usize, t: PCWSTR, c: bool| {
        let _ = AppendMenuW(m, if c { MF_CHECKED } else { MF_STRING }, id, t);
    };
    add(1, w!("Open StatsCitizen"), false);
    add(2, w!("Overlay\tCtrl+Alt+O"), on);
    add(3, w!("Arrange overlay\tCtrl+Alt+E"), sh.editing.load(Relaxed));
    add(4, w!("Stealth\tCtrl+Alt+S"), false);
    let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
    add(5, w!("Quit"), false);
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    let _ = SetForegroundWindow(h);
    let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_BOTTOMALIGN, p.x, p.y, None, h, None);
    let _ = DestroyMenu(m);
    match r.0 {
        1 => crate::ui::show(sh),
        2 => sh.edit(|c| c.overlay_on = !c.overlay_on),
        3 => sh.editing.store(!sh.editing.load(Relaxed), Relaxed),
        4 => sh.send(Cmd::Stealth),
        5 => sh.quit.store(true, Relaxed),
        _ => {}
    }
}

impl Tray {
    pub fn new(sh: Arc<Shared>) -> Result<Self> {
        let _ = SH.set(sh);
        unsafe {
            let hi = GetModuleHandleW(None)?;
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: CLASS, ..Default::default() });
            let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, w!("StatsCitizen"), WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None)?;
            let mut t = Self { hwnd, added: false };
            t.keep();
            Ok(t)
        }
    }
    fn data(&self) -> NOTIFYICONDATAW {
        let mut d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.hwnd, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: CB, ..Default::default() };
        for (a, b) in d.szTip.iter_mut().zip("StatsCitizen".encode_utf16()) {
            *a = b;
        }
        unsafe {
            d.hIcon = GetModuleHandleW(None).ok().and_then(|h| LoadIconW(Some(h.into()), PCWSTR(1 as _)).ok()).or_else(|| LoadIconW(None, IDI_APPLICATION).ok()).unwrap_or_default();
        }
        d
    }
    /// Vuelve a poner el icono si Explorer se reinició.
    pub fn keep(&mut self) {
        unsafe {
            if !self.added || !Shell_NotifyIconW(NIM_MODIFY, &self.data()).as_bool() {
                self.added = Shell_NotifyIconW(NIM_ADD, &self.data()).as_bool();
            }
        }
    }
    pub fn remove(&self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
        }
    }
}

/// Avisa a la copia que ya está corriendo. `true` si había una.
pub fn wake_other() -> bool {
    unsafe {
        match FindWindowW(CLASS, None) {
            Ok(h) if !h.is_invalid() => {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                PostMessageW(Some(h), SHOW, WPARAM(0), LPARAM(0)).is_ok()
            }
            _ => false,
        }
    }
}
