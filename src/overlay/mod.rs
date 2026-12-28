//! Ventanas del overlay: una por monitor, transparentes a los clics salvo al editar.
pub mod capture;
pub mod render;
pub mod tray;

use crate::{
    config::{Config, Placement, View},
    detect,
    hotkeys::{self, Hot},
    modules::{self, Env, Kind},
    state::{accent_of, Cmd, Ctx, Frame, LinkState, Live, Shared},
};
use capture::{Capture, Source};
use render::*;
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{atomic::Ordering::Relaxed, Arc},
    time::{Duration, Instant},
};
use windows::{
    core::{w, Interface, Result, BOOL, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::{
            Direct3D11::ID3D11Texture2D,
            DirectComposition::*,
            Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
            Dxgi::{Common::*, *},
            Gdi::*,
        },
        System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

#[derive(Clone, Copy)]
struct Msg {
    hwnd: isize,
    msg: u32,
    wp: usize,
}
thread_local!(static INBOX: RefCell<Vec<Msg>> = const { RefCell::new(Vec::new()) });

unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONUP | WM_MOUSEWHEEL | WM_KEYDOWN | WM_DISPLAYCHANGE => {
            INBOX.with(|i| i.borrow_mut().push(Msg { hwnd: h.0 as isize, msg: m, wp: wp.0 }));
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_CLOSE => LRESULT(0),
        WM_SETCURSOR => {
            let _ = SetCursor(LoadCursorW(None, IDC_ARROW).ok());
            LRESULT(1)
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

struct Surf {
    hwnd: HWND,
    mon: HMONITOR,
    name: String,
    rc: RECT,
    primary: bool,
    swap: IDXGISwapChain1,
    tg: Target,
    _dc: (IDCompositionDevice, IDCompositionTarget, IDCompositionVisual),
    cap: Option<Capture>,
    cap_retry: Instant,
    bd: Option<Backdrop>,
    shown: bool,
    /// (transparente a clics, fuera de capturas) ya aplicados.
    through: bool,
    hidden_from_cap: bool,
    moving: bool,
    drawn_at: Instant,
    seen: (u64, Instant),
}
impl Surf {
    fn size(&self) -> (f32, f32) {
        ((self.rc.right - self.rc.left) as f32, (self.rc.bottom - self.rc.top) as f32)
    }
    fn ui(&self) -> f32 {
        let (w, h) = self.size();
        w.min(h) / 1080.0
    }
}
impl Drop for Surf {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn monitors() -> Vec<(HMONITOR, RECT, String, bool)> {
    unsafe extern "system" fn cb(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        let v = &mut *(l.0 as *mut Vec<(HMONITOR, RECT, String, bool)>);
        let mut i = MONITORINFOEXW::default();
        i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(m, &mut i.monitorInfo).as_bool() {
            let n = i.szDevice.iter().position(|c| *c == 0).unwrap_or(i.szDevice.len());
            v.push((m, i.monitorInfo.rcMonitor, String::from_utf16_lossy(&i.szDevice[..n]), i.monitorInfo.dwFlags & 1 != 0));
        }
        true.into()
    }
    let mut v = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

const CLASS: PCWSTR = w!("StatsCitizen2Overlay");

fn surface(r: &Renderer, m: (HMONITOR, RECT, String, bool)) -> Result<Surf> {
    unsafe {
        let (mon, rc, name, primary) = m;
        let (w, h) = ((rc.right - rc.left) as u32, (rc.bottom - rc.top) as u32);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP,
            CLASS,
            w!("StatsCitizen Overlay"),
            WS_POPUP,
            rc.left,
            rc.top,
            w as i32,
            h as i32,
            None,
            None,
            Some(GetModuleHandleW(None)?.into()),
            None,
        )?;
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
        let dxgi: IDXGIDevice = r.dev.cast()?;
        let fac: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
        let swap = fac.CreateSwapChainForComposition(
            &r.dev,
            &DXGI_SWAP_CHAIN_DESC1 {
                Width: w,
                Height: h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            },
            None,
        )?;
        let dc: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
        let dt = dc.CreateTargetForHwnd(hwnd, true)?;
        let v = dc.CreateVisual()?;
        v.SetContent(&swap)?;
        dt.SetRoot(&v)?;
        dc.Commit()?;
        let tg = r.target_from(&swap.GetBuffer::<ID3D11Texture2D>(0)?)?;
        let now = Instant::now();
        Ok(Surf { hwnd, mon, name, rc, primary, swap, tg, _dc: (dc, dt, v), cap: None, cap_retry: now, bd: None, shown: false, through: true, hidden_from_cap: false, moving: true, drawn_at: now, seen: (0, now) })
    }
}

pub struct Drag {
    kind: Kind,
    grab: (f32, f32),
    resize: Option<(f32, f32)>,
}

/// Ajusta el centro a bordes, mitades y otros módulos. Regresa las guías usadas.
pub fn snap(c: f32, half: f32, size: f32, margin: f32, others: &[(f32, f32)], tol: f32) -> (f32, Option<f32>) {
    let mut best: Option<(f32, f32, f32)> = None;
    let mut test = |to: f32, line: f32| {
        let d = (to - c).abs();
        if d < tol && best.is_none_or(|b| d < b.0) {
            best = Some((d, to, line));
        }
    };
    test(size / 2.0, size / 2.0);
    test(margin + half, margin);
    test(size - margin - half, size - margin);
    for &(oc, oh) in others {
        test(oc, oc);
        test(oc - oh + half, oc - oh);
        test(oc + oh - half, oc + oh);
        test(oc + oh + half + margin * 0.5, oc + oh);
        test(oc - oh - half - margin * 0.5, oc - oh);
    }
    best.map_or((c, None), |(_, to, l)| (to, Some(l)))
}

pub fn item_rect(p: &Placement, size: (f32, f32), ui: f32, compact: bool) -> ([f32; 4], f32) {
    let s = ui * p.scale;
    let (w, h) = p.kind.size(compact);
    let (w, h) = (w * s, h * s);
    let x = (p.x * size.0 - w / 2.0).clamp(0.0, (size.0 - w).max(0.0)).round();
    let y = (p.y * size.1 - h / 2.0).clamp(0.0, (size.1 - h).max(0.0)).round();
    ([x, y, w, h], s)
}

/// Módulos que tocan en una vista, con su aparición objetivo.
pub fn wanted(p: &Placement, cfg: &Config, live: &Live, editing: bool, acc: [f32; 4]) -> bool {
    if editing {
        return true;
    }
    if cfg.view == View::AlertsOnly && !matches!(p.kind, Kind::Alerts | Kind::Warnings) {
        return false;
    }
    let empty = Frame::default();
    let e = Env { live, f: live.frame.as_deref().unwrap_or(&empty), acc, streamer: cfg.streamer, t: 0.0, hover: false };
    // Los que son avisos siempre se esconden solos.
    if !cfg.auto_hide && !matches!(p.kind, Kind::Alerts | Kind::Warnings | Kind::Landing) {
        return true;
    }
    modules::relevant(p.kind, &e)
}

fn inside(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]
}

fn cursor() -> (POINT, bool) {
    unsafe {
        let mut c = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
        let ok = GetCursorInfo(&mut c).is_ok();
        (c.ptScreenPos, ok && c.flags == CURSOR_SHOWING)
    }
}
fn take_focus(h: HWND) {
    unsafe {
        let fg = GetForegroundWindow();
        let (me, other) = (GetCurrentThreadId(), GetWindowThreadProcessId(fg, None));
        let tied = other != 0 && other != me && AttachThreadInput(me, other, true).as_bool();
        let _ = SetForegroundWindow(h);
        let _ = SetFocus(Some(h));
        if tied {
            let _ = AttachThreadInput(me, other, false);
        }
    }
}

struct Overlay {
    sh: Arc<Shared>,
    r: Renderer,
    surfs: Vec<Surf>,
    game: Option<HWND>,
    game_checked: Instant,
    appear: HashMap<Kind, f32>,
    acc: [f32; 3],
    branded: f32,
    editing: bool,
    before_edit: Option<HWND>,
    edit_ctx: Ctx,
    drag: Option<Drag>,
    guides: (Vec<f32>, Vec<f32>),
    t0: Instant,
    last: Instant,
    saved: u64,
    seen: (u64, Instant),
    tray: tray::Tray,
}

pub fn spawn(sh: Arc<Shared>) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("overlay".into())
        .spawn(move || {
            if let Err(e) = run(sh.clone()) {
                sh.live.write().say(format!("Overlay: {e}"), false);
                let _ = std::fs::write(crate::config::dir().join("error-overlay.txt"), format!("{e:?}"));
            }
        })
        .expect("hilo del overlay")
}

fn run(sh: Arc<Shared>) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let hi = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(wndproc), hInstance: hi.into(), lpszClassName: CLASS, ..Default::default() });
    }
    let r = Renderer::new()?;
    let surfs = monitors().into_iter().map(|m| surface(&r, m)).collect::<Result<Vec<_>>>()?;
    let hot = hotkeys::start();
    let now = Instant::now();
    let rev = sh.cfg_rev.load(Relaxed);
    let mut o = Overlay {
        tray: tray::Tray::new(sh.clone())?,
        sh,
        r,
        surfs,
        game: None,
        game_checked: now - Duration::from_secs(9),
        appear: HashMap::new(),
        acc: [1.0; 3],
        branded: 0.0,
        editing: false,
        before_edit: None,
        edit_ctx: Ctx::Ship,
        drag: None,
        guides: Default::default(),
        t0: now,
        last: now,
        saved: rev,
        seen: (rev, now),
    };
    let timer = unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0)? };
    loop {
        let start = Instant::now();
        unsafe {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        while let Ok(h) = hot.try_recv() {
            o.hot(h);
        }
        for m in INBOX.with(|i| std::mem::take(&mut *i.borrow_mut())) {
            if m.msg == WM_DISPLAYCHANGE {
                o.rebuild()?;
                break;
            }
            o.input(m);
        }
        if o.sh.quit.load(Relaxed) {
            let _ = o.sh.cfg.read().save();
            let _ = o.sh.live.read().real().save();
            o.surfs.clear();
            o.tray.remove();
            std::process::exit(0);
        }
        let active = match o.frame() {
            Ok(a) => a,
            Err(e) if [DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET].contains(&e.code()) => {
                // El driver se reinició: se arma todo de nuevo.
                std::thread::sleep(Duration::from_millis(500));
                o.surfs.clear();
                o.r = Renderer::new()?;
                o.rebuild()?;
                true
            }
            Err(e) => return Err(e),
        };
        o.autosave();
        let hz = o.sh.cfg.read().glass.hz.max(if o.editing { 60 } else { 15 });
        let period = if active { Duration::from_secs_f64(1.0 / hz as f64) } else { Duration::from_millis(80) };
        let left = period.saturating_sub(start.elapsed()).max(Duration::from_millis(1));
        unsafe {
            SetWaitableTimer(timer, &-(left.as_nanos() as i64 / 100), 0, None, None, false)?;
            MsgWaitForMultipleObjects(Some(&[timer]), false, 1000, QS_ALLINPUT);
        }
    }
}

impl Overlay {
    fn rebuild(&mut self) -> Result<()> {
        self.surfs.clear();
        self.drag = None;
        self.surfs = monitors().into_iter().map(|m| surface(&self.r, m)).collect::<Result<Vec<_>>>()?;
        Ok(())
    }
    fn autosave(&mut self) {
        let rev = self.sh.cfg_rev.load(Relaxed);
        if rev != self.seen.0 {
            self.seen = (rev, Instant::now());
        }
        if self.saved != rev && self.seen.1.elapsed() > Duration::from_millis(700) {
            let cfg = self.sh.cfg.read().clone();
            if let Err(e) = cfg.save() {
                self.sh.live.write().say(format!("Could not save: {e}"), false);
            }
            self.saved = rev;
        }
    }
    fn hot(&mut self, h: Hot) {
        match h {
            Hot::Toggle => self.sh.edit(|c| c.overlay_on = !c.overlay_on),
            Hot::Edit => {
                let e = !self.sh.editing.load(Relaxed);
                self.sh.editing.store(e, Relaxed);
            }
            Hot::View => {
                self.sh.edit(|c| c.view = c.view.next());
                let v = self.sh.cfg.read().view.name();
                self.sh.live.write().say(v, true);
            }
            Hot::Done => self.sh.editing.store(false, Relaxed),
            Hot::Stealth => self.sh.send(Cmd::Stealth),
            Hot::Glass(d) => {
                self.sh.edit(|c| c.glass.transparency = ((c.glass.transparency * 20.0).round() / 20.0 + d as f32 * 0.05).clamp(0.0, 1.0));
                let t = self.sh.cfg.read().glass.transparency;
                self.sh.live.write().say(format!("Transparency {:.0}%", t * 100.0), true);
            }
        }
    }

    /// Botones de la tarjeta de edición: (listo, perfil), en píxeles del monitor.
    fn buttons(size: (f32, f32), ui: f32) -> [[f32; 4]; 2] {
        let (x, y) = (size.0 / 2.0, size.1 * 0.5 + 18.0 * ui);
        [[x + 6.0 * ui, y, 150.0 * ui, 38.0 * ui], [x - 206.0 * ui, y, 200.0 * ui, 38.0 * ui]]
    }
    fn next_ctx(&self) {
        let n = Ctx::ALL.iter().position(|c| *c == self.edit_ctx).unwrap_or(0);
        *self.sh.edit_ctx.lock() = Some(Ctx::ALL[(n + 1) % 4]);
    }

    /// Monitor del juego, o el principal.
    fn main(&self) -> usize {
        let by_game = self.game.and_then(|g| {
            let m = unsafe { MonitorFromWindow(g, MONITOR_DEFAULTTONEAREST) };
            self.surfs.iter().position(|s| s.mon == m)
        });
        by_game.or(self.surfs.iter().position(|s| s.primary)).unwrap_or(0)
    }
    fn home(&self, p: &Placement, main: usize) -> usize {
        p.monitor.as_ref().and_then(|n| self.surfs.iter().position(|s| s.name == *n)).unwrap_or(main)
    }
    fn hit(&self, pt: POINT) -> Option<(usize, Kind, [f32; 4], f32)> {
        let cfg = self.sh.cfg.read();
        let main = self.main();
        cfg.profiles[&self.edit_ctx].iter().rev().find_map(|p| {
            let i = self.home(p, main);
            let s = &self.surfs[i];
            let (r, k) = item_rect(p, s.size(), s.ui(), p.compact);
            let (x, y) = ((pt.x - s.rc.left) as f32, (pt.y - s.rc.top) as f32);
            (x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]).then_some((i, p.kind, r, k))
        })
    }

    fn input(&mut self, m: Msg) {
        let (pt, _) = cursor();
        if !self.editing {
            // Fuera de edición la única zona que recibe clics es el botón Stealth.
            if m.msg == WM_LBUTTONDOWN {
                self.sh.send(Cmd::Stealth);
            }
            return;
        }
        let ctx = self.edit_ctx;
        let hit = self.hit(pt);
        let with = |sh: &Shared, k: Kind, f: &mut dyn FnMut(&mut Placement)| {
            sh.edit(|c| {
                if let Some(p) = c.profiles.get_mut(&ctx).and_then(|l| l.iter_mut().find(|p| p.kind == k)) {
                    f(p)
                }
            })
        };
        match m.msg {
            WM_LBUTTONDOWN => {
                let m0 = &self.surfs[self.main()];
                let (px, py) = ((pt.x - m0.rc.left) as f32, (pt.y - m0.rc.top) as f32);
                let on = Self::buttons(m0.size(), m0.ui()).map(|b| inside(b, px, py));
                if on[0] {
                    self.sh.editing.store(false, Relaxed);
                } else if on[1] {
                    self.next_ctx();
                } else if let Some((i, kind, r, s)) = hit {
                    let o = &self.surfs[i].rc;
                    let (x, y) = ((pt.x - o.left) as f32, (pt.y - o.top) as f32);
                    let corner = x > r[0] + r[2] - 26.0 * s && y > r[1] + r[3] - 26.0 * s;
                    self.drag = Some(Drag { kind, grab: (x - r[0] - r[2] / 2.0, y - r[1] - r[3] / 2.0), resize: corner.then_some((r[0], r[1])) });
                    unsafe { SetCapture(HWND(m.hwnd as _)) };
                    // Al frente de los demás.
                    self.sh.edit(|c| {
                        if let Some(l) = c.profiles.get_mut(&ctx) {
                            if let Some(n) = l.iter().position(|p| p.kind == kind) {
                                let p = l.remove(n);
                                l.push(p);
                            }
                        }
                    });
                }
            }
            WM_LBUTTONUP => {
                self.drag = None;
                self.guides = Default::default();
                unsafe {
                    let _ = ReleaseCapture();
                }
            }
            WM_LBUTTONDBLCLK => {
                if let Some((_, k, ..)) = hit.filter(|h| h.1.can_compact()) {
                    with(&self.sh, k, &mut |p| p.compact = !p.compact);
                }
            }
            WM_RBUTTONUP => {
                if let Some((_, k, ..)) = hit {
                    self.sh.edit(|c| {
                        if let Some(l) = c.profiles.get_mut(&ctx) {
                            l.retain(|p| p.kind != k)
                        }
                    });
                    self.sh.live.write().say(format!("{} removed. Add it back in Overlay", k.name()), true);
                }
            }
            WM_MOUSEWHEEL => {
                if let Some((_, k, ..)) = hit {
                    let d = if (m.wp >> 16) as i16 > 0 { 0.05 } else { -0.05 };
                    let g = self.sh.cfg.read().glass.transparency;
                    let mut v = 0.0;
                    with(&self.sh, k, &mut |p| {
                        v = (((p.transparency.unwrap_or(g) + d) * 20.0).round() / 20.0).clamp(0.0, 1.0);
                        p.transparency = Some(v)
                    });
                    self.sh.live.write().say(format!("{}: transparency {:.0}%", k.name(), v * 100.0), true);
                }
            }
            WM_KEYDOWN => match VIRTUAL_KEY(m.wp as u16) {
                VK_ESCAPE | VK_RETURN => self.sh.editing.store(false, Relaxed),
                VK_TAB => self.next_ctx(),
                _ => {}
            },
            _ => {}
        }
    }

    fn drag_step(&mut self) {
        let Some(d) = &self.drag else { return };
        if unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } >= 0 {
            self.drag = None;
            self.guides = Default::default();
            return;
        }
        let (pt, _) = cursor();
        let (kind, grab, resize) = (d.kind, d.grab, d.resize);
        let main = self.main();
        let ctx = self.edit_ctx;
        let cfg = self.sh.cfg.read().clone();
        let Some(p) = cfg.profiles[&ctx].iter().find(|p| p.kind == kind).cloned() else { return };
        let mut q = p.clone();
        let free = unsafe { GetAsyncKeyState(VK_SHIFT.0 as i32) } < 0;
        self.guides = Default::default();
        if let Some((l, t)) = resize {
            let s = &self.surfs[self.home(&p, main)];
            let (w, h) = kind.size(p.compact);
            let (x, y) = ((pt.x - s.rc.left) as f32, (pt.y - s.rc.top) as f32);
            q.scale = (((x - l) / w).max((y - t) / h) / s.ui()).clamp(0.5, 2.5);
            q.scale = (q.scale * 20.0).round() / 20.0;
            let k = q.scale * s.ui();
            q.x = (l + w * k / 2.0) / s.size().0;
            q.y = (t + h * k / 2.0) / s.size().1;
        } else {
            let i = self.surfs.iter().position(|s| pt.x >= s.rc.left && pt.x < s.rc.right && pt.y >= s.rc.top && pt.y < s.rc.bottom).unwrap_or_else(|| self.home(&p, main));
            let s = &self.surfs[i];
            q.monitor = (i != main).then(|| s.name.clone());
            let (sw, sh) = s.size();
            let ui = s.ui();
            let (w, h) = kind.size(p.compact);
            let (hw, hh) = (w * ui * p.scale / 2.0, h * ui * p.scale / 2.0);
            let mut x = ((pt.x - s.rc.left) as f32 - grab.0).clamp(hw, (sw - hw).max(hw));
            let mut y = ((pt.y - s.rc.top) as f32 - grab.1).clamp(hh, (sh - hh).max(hh));
            if !free {
                let others: Vec<_> = cfg.profiles[&ctx].iter().filter(|o| o.kind != kind && self.home(o, main) == i).map(|o| item_rect(o, (sw, sh), ui, o.compact).0).collect();
                let (gx, lx) = snap(x, hw, sw, 24.0 * ui, &others.iter().map(|r| (r[0] + r[2] / 2.0, r[2] / 2.0)).collect::<Vec<_>>(), 9.0 * ui);
                let (gy, ly) = snap(y, hh, sh, 24.0 * ui, &others.iter().map(|r| (r[1] + r[3] / 2.0, r[3] / 2.0)).collect::<Vec<_>>(), 9.0 * ui);
                (x, y) = (gx, gy);
                self.guides = (lx.into_iter().collect(), ly.into_iter().collect());
            }
            q.x = x / sw;
            q.y = y / sh;
        }
        if q != p {
            self.sh.edit(|c| {
                if let Some(o) = c.profiles.get_mut(&ctx).and_then(|l| l.iter_mut().find(|p| p.kind == kind)) {
                    *o = q;
                }
            });
        }
    }

    fn set_editing(&mut self, on: bool) {
        self.editing = on;
        hotkeys::EDITING.store(on, Relaxed);
        if on {
            self.before_edit = Some(unsafe { GetForegroundWindow() });
        } else {
            self.drag = None;
            self.guides = Default::default();
            *self.sh.edit_ctx.lock() = None;
        }
    }

    /// Un paso completo. Regresa si conviene seguir a velocidad normal.
    fn frame(&mut self) -> Result<bool> {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.1);
        self.last = now;
        let want = self.sh.editing.load(Relaxed);
        let entered = want && !self.editing;
        let left = !want && self.editing;
        if want != self.editing {
            self.set_editing(want);
        }
        if now - self.game_checked > Duration::from_secs(1) {
            self.game_checked = now;
            self.game = detect::game_window();
            self.tray.keep();
        }
        // Respaldo del hook: Escape siempre saca del modo edición.
        if self.editing && unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) } as u16 & 0x8000 != 0 {
            self.sh.editing.store(false, Relaxed);
        }
        self.drag_step();
        let sh = self.sh.clone();
        let cfg = sh.cfg.read().clone();
        hotkeys::ENABLED.store(cfg.hotkeys, Relaxed);
        let main = self.main();
        let live = sh.live.read();
        let demo = live.link == LinkState::Demo;
        let pause = live.frame.as_ref().and_then(|f| f.game.as_ref()).is_some_and(|g| g.menu_open);
        let has_data = matches!(live.link, LinkState::Live | LinkState::Stale | LinkState::Demo) && live.frame.is_some();
        let on = self.editing || cfg.overlay_on && has_data && !(cfg.hide_in_menus && !demo && (!live.in_game || pause));
        self.edit_ctx = if self.editing { sh.edit_ctx.lock().unwrap_or(live.ctx) } else { live.ctx };
        let ctx = self.edit_ctx;

        // El color viaja suave entre marcas.
        let brand = live.boot.as_ref().filter(|b| b.test && now.saturating_duration_since(b.at).as_secs_f32() < b.secs).map_or(live.brand, |b| b.brand);
        let goal = accent_of(&cfg, brand);
        let k = 1.0 - (-dt * 6.0).exp();
        for (a, g) in self.acc.iter_mut().zip(goal) {
            *a += (g - *a) * k;
        }
        self.branded += ((brand.is_some() && cfg.brand_theme) as u8 as f32 - self.branded) * k;
        let color_moving = self.acc.iter().zip(goal).any(|(a, g)| (a - g).abs() > 0.004);
        let acc4 = [self.acc[0], self.acc[1], self.acc[2], 1.0];

        let list = cfg.profiles.get(&ctx).cloned().unwrap_or_default();
        let mut fading = false;
        for kind in Kind::ALL {
            let goal = match list.iter().find(|p| p.kind == kind) {
                Some(p) if on && wanted(p, &cfg, &live, self.editing, acc4) => 1.0,
                _ => 0.0,
            };
            let a = self.appear.entry(kind).or_insert(0.0);
            *a += (goal - *a) * (1.0 - (-dt * 11.0).exp());
            if (goal - *a).abs() < 0.01 {
                *a = goal;
            } else {
                fading = true;
            }
        }
        let toast = live.toast.as_ref().and_then(|(at, t, ok)| {
            let s = now.saturating_duration_since(*at).as_secs_f32();
            (s < 2.8).then(|| (t.as_str(), *ok, smooth(0.0, 0.15, s) * (1.0 - smooth(2.5, 2.8, s))))
        });
        let boot = live.boot.as_ref().filter(|b| (on || b.test) && !self.editing && now.saturating_duration_since(b.at).as_secs_f32() < b.secs);
        let (pt, cur_on) = cursor();
        let fg = unsafe { GetForegroundWindow() };
        let rev = sh.cfg_rev.load(Relaxed);
        let (guides, editing) = (self.guides.clone(), self.editing);
        let homes: Vec<usize> = list.iter().map(|p| self.home(p, main)).collect();
        let selected = self.drag.as_ref().map(|d| d.kind);
        let mut any = false;

        for (i, s) in self.surfs.iter_mut().enumerate() {
            let is_main = i == main;
            let (size, ui) = (s.size(), s.ui());
            let mut items: Vec<Item> = Vec::new();
            for (p, _) in list.iter().zip(&homes).filter(|(_, h)| **h == i) {
                let compact = (p.compact || cfg.view == View::Minimal && !editing) && p.kind.can_compact();
                let (rect, k) = item_rect(p, size, ui, compact);
                let (x, y) = ((pt.x - s.rc.left) as f32, (pt.y - s.rc.top) as f32);
                let over = (cur_on || editing) && x >= rect[0] && y >= rect[1] && x < rect[0] + rect[2] && y < rect[1] + rect[3];
                items.push(Item { kind: p.kind, rect, s: k, compact, transparency: p.transparency.unwrap_or(cfg.glass.transparency), alpha: self.appear[&p.kind], hover: over && !editing, selected: selected == Some(p.kind) || editing && over && selected.is_none() });
            }
            // En el monitor del juego solo se muestra si el juego está a la vista.
            let game_here = is_main && self.game.is_some();
            let covered = game_here && !editing && !demo && {
                let g = self.game.unwrap();
                let min = unsafe { IsIconic(g) }.as_bool();
                min || fg != g && unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) } == s.mon && !fg.is_invalid() && unsafe { IsWindowVisible(fg) }.as_bool()
            };
            let toast_here = toast.filter(|_| is_main);
            let boot_here = boot.filter(|_| is_main);
            let visible = !covered && (editing || items.iter().any(|i| i.alpha > 0.003) || boot_here.is_some() || toast_here.is_some() && (cfg.overlay_on || editing));
            if !visible {
                if s.shown {
                    unsafe {
                        let _ = ShowWindow(s.hwnd, SW_HIDE);
                    }
                    s.shown = false;
                }
                // Apagado de verdad: se suelta la captura y su memoria.
                s.cap = None;
                s.bd = None;
                continue;
            }
            any = true;

            let use_game = game_here && !unsafe { IsIconic(self.game.unwrap()) }.as_bool();
            let src = cfg.glass.refract.then(|| if use_game { Source::Window(self.game.unwrap().0 as isize) } else { Source::Monitor(s.mon.0 as isize) });
            // Al capturar un monitor entero, el overlay se excluye para no verse a sí mismo.
            let hide = cfg.hide_from_capture || matches!(src, Some(Source::Monitor(_)));
            if hide != s.hidden_from_cap {
                unsafe {
                    let _ = SetWindowDisplayAffinity(s.hwnd, if hide { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE });
                }
                s.hidden_from_cap = hide;
            }
            if s.cap.as_ref().map(|c| c.source) != src {
                s.cap = None;
                s.bd = None;
                s.cap_retry = now;
            }
            if let (None, Some(src), true) = (&s.cap, src, now >= s.cap_retry) {
                s.cap = Capture::start(&self.r.dev, src, cfg.glass.hz).ok();
                s.cap_retry = now + Duration::from_secs(3);
            }
            let mut dirty = false;
            if let Some(c) = &mut s.cap {
                let (r, bd) = (&self.r, &mut s.bd);
                let blur = cfg.glass.blur;
                let got = c.latest(|tex, w, h| {
                    if bd.as_ref().is_none_or(|b| (b.w, b.h) != (w, h)) {
                        *bd = r.backdrop(w, h).ok();
                    }
                    if let Some(b) = bd {
                        r.feed(b, tex, blur);
                    }
                });
                match got {
                    Ok(g) => dirty |= g,
                    Err(_) => s.cap = None,
                }
            }
            if let Some(b) = s.bd.as_mut().filter(|b| self.r.blur_changed(b, cfg.glass.blur)) {
                self.r.reblur(b, cfg.glass.blur);
                dirty = true;
            }

            let stealth_over = !editing && items.iter().any(|i| i.kind == Kind::Stealth && i.hover && i.alpha > 0.5);
            // Fuera del monitor del juego, en edición solo se tapan los módulos: lo demás sigue usable.
            let grab = editing && (is_main && self.game.is_some() || self.drag.is_some() || {
                let (x, y) = ((pt.x - s.rc.left) as f32, (pt.y - s.rc.top) as f32);
                items.iter().any(|i| inside(i.rect, x, y)) || is_main && Overlay::buttons(size, ui).iter().any(|b| inside(*b, x, y))
            });
            let through = !(grab || stealth_over);
            if through != s.through {
                unsafe {
                    let ex = GetWindowLongPtrW(s.hwnd, GWL_EXSTYLE) as u32;
                    let ex = if through { ex | WS_EX_TRANSPARENT.0 } else { ex & !WS_EX_TRANSPARENT.0 };
                    SetWindowLongPtrW(s.hwnd, GWL_EXSTYLE, ex as isize);
                }
                s.through = through;
                dirty = true;
            }
            let tick = (rev, live.at);
            dirty |= tick != s.seen || s.moving || fading || color_moving || editing || boot_here.is_some() || toast_here.is_some() || !s.shown;
            // El reloj de la sesión avanza aunque no llegue nada.
            dirty |= now - s.drawn_at > Duration::from_millis(500);
            if !dirty {
                continue;
            }
            s.seen = tick;
            s.drawn_at = now;
            let org = match s.cap.as_ref().map(|c| c.source) {
                Some(Source::Window(h)) => {
                    let mut r = RECT::default();
                    unsafe {
                        let h = HWND(h as _);
                        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_err() {
                            let _ = GetWindowRect(h, &mut r);
                        }
                    }
                    [(s.rc.left - r.left) as f32, (s.rc.top - r.top) as f32]
                }
                _ => [0.0, 0.0],
            };
            let ev = editing.then(|| EditView {
                guides_x: if self.drag.is_some() && drag_on(&list, &homes, selected, i) { guides.0.clone() } else { vec![] },
                guides_y: if self.drag.is_some() && drag_on(&list, &homes, selected, i) { guides.1.clone() } else { vec![] },
                hint: (is_main && selected.is_none()).then(|| format!("Arranging the overlay\nDrag to move · corner: size · wheel: transparency\nDouble click: compact · right click: remove · Shift: no snapping")),
                buttons: is_main.then(|| (Overlay::buttons(size, ui), format!("Profile: {}", ctx.name()))),
            });
            let scene = Scene {
                items: &items,
                live: &live,
                acc: self.acc,
                branded: self.branded,
                streamer: cfg.streamer,
                glass: &cfg.glass,
                boot: boot_here,
                boot_full: cfg.boot_fullscreen,
                toast: toast_here,
                edit: ev.as_ref(),
                now,
                t: (now - self.t0).as_secs_f32(),
                dt,
                ui,
            };
            s.moving = self.r.draw(&s.tg, s.bd.as_ref().map(|b| (b, org)), &scene)?;
            unsafe {
                s.swap.Present(0, DXGI_PRESENT(0)).ok()?;
                if !s.shown {
                    let _ = SetWindowPos(s.hwnd, Some(HWND_TOPMOST), s.rc.left, s.rc.top, size.0 as i32, size.1 as i32, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                    s.shown = true;
                }
            }
        }
        drop(live);
        if entered {
            take_focus(self.surfs[main].hwnd);
        }
        if left {
            if let Some(g) = self.game.or(self.before_edit.take()) {
                take_focus(g);
            }
            self.before_edit = None;
        }
        Ok(any)
    }
}

fn drag_on(list: &[Placement], homes: &[usize], k: Option<Kind>, i: usize) -> bool {
    list.iter().zip(homes).any(|(p, h)| Some(p.kind) == k && *h == i)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snaps_to_nearest_line() {
        assert_eq!(snap(505.0, 50.0, 1000.0, 20.0, &[], 9.0), (500.0, Some(500.0)));
        assert_eq!(snap(74.0, 50.0, 1000.0, 20.0, &[], 9.0), (70.0, Some(20.0)));
        assert_eq!(snap(300.0, 50.0, 1000.0, 20.0, &[], 9.0), (300.0, None));
        assert_eq!(snap(303.0, 50.0, 1000.0, 20.0, &[(300.0, 80.0)], 9.0).0, 300.0);
    }
    #[test]
    fn modules_stay_inside_every_monitor() {
        for (size, ui) in [((2560.0, 1440.0), 1.333), ((1080.0, 1920.0), 1.0), ((1920.0, 1080.0), 1.0)] {
            for k in Kind::ALL {
                for (x, y) in [(0.0, 0.0), (1.0, 1.0)] {
                    let p = Placement { kind: k, monitor: None, x, y, scale: 1.0, compact: false, transparency: None };
                    let (r, _) = item_rect(&p, size, ui, false);
                    assert!(r[0] >= 0.0 && r[1] >= 0.0 && r[0] + r[2] <= size.0 + 1.0 && r[1] + r[3] <= size.1 + 1.0);
                }
            }
        }
    }
    #[test]
    fn default_layouts_do_not_overlap() {
        for c in Ctx::ALL {
            let rs: Vec<_> = crate::config::default_layout(c).iter().map(|p| (p.kind, item_rect(p, (2560.0, 1440.0), 1.3333, false).0)).collect();
            for (n, a) in rs.iter().enumerate() {
                for b in &rs[n + 1..] {
                    let o = a.1[0] < b.1[0] + b.1[2] && b.1[0] < a.1[0] + a.1[2] && a.1[1] < b.1[1] + b.1[3] && b.1[1] < a.1[1] + a.1[3];
                    assert!(!o, "{c:?}: {:?} {:?} / {:?} {:?}", a.0, a.1, b.0, b.1);
                }
            }
        }
    }
}
