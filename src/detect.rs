//! Encuentra el juego y su passphrase. Todo de solo lectura.
use std::{
    fs,
    path::{Path, PathBuf},
};
use windows::{
    core::{w, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HLOCAL, HWND, LocalFree},
        Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB},
        System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION},
        UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId, IsWindowVisible},
    },
};

fn exe_of(hwnd: HWND) -> Option<PathBuf> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        r.ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..n as usize])))
    }
}

/// Ventana principal de Star Citizen, si está abierta.
pub fn game_window() -> Option<HWND> {
    let mut last = None;
    loop {
        let h = unsafe { FindWindowExW(None, last, w!("CryENGINE"), None) }.ok()?;
        if h.is_invalid() {
            return None;
        }
        let ours = unsafe { IsWindowVisible(h) }.as_bool()
            && exe_of(h).and_then(|p| p.file_name().map(|n| n.eq_ignore_ascii_case("StarCitizen.exe"))).unwrap_or(false);
        if ours {
            return Some(h);
        }
        last = Some(h);
    }
}

fn channel_of_exe(exe: &Path) -> Option<PathBuf> {
    Some(exe.parent()?.parent()?.to_path_buf())
}

/// Carpetas de canal (LIVE, PTU…), con la que está corriendo primero.
pub fn installs(manual: Option<&str>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut add = |p: PathBuf| {
        if p.join("Bin64").join("StarCitizen.exe").is_file() && !out.iter().any(|o| o.as_os_str().eq_ignore_ascii_case(p.as_os_str())) {
            out.push(p)
        }
    };
    if let Some(p) = game_window().and_then(exe_of).and_then(|e| channel_of_exe(&e)) {
        add(p);
    }
    let mut bases = Vec::new();
    if let Some(m) = manual {
        add(PathBuf::from(m));
        bases.push(PathBuf::from(m));
    }
    if let Some(a) = std::env::var_os("APPDATA") {
        if let Ok(bytes) = fs::read(PathBuf::from(a).join("rsilauncher").join("logs").join("log.log")) {
            let t = String::from_utf8_lossy(&bytes).replace("\\\\", "\\");
            // Los lanzamientos más nuevos van al final.
            for line in t.lines().rev().filter(|l| l.contains("Launching Star Citizen")).take(6) {
                if let Some(p) = line.split("from (").nth(1).and_then(|s| s.rfind(")\"").or(s.rfind(')')).map(|e| &s[..e])) {
                    add(PathBuf::from(p));
                }
            }
        }
    }
    for d in 'C'..='G' {
        for s in [r"Program Files\Roberts Space Industries\StarCitizen", r"Program Files (x86)\StarCitizen", r"Roberts Space Industries\StarCitizen", "StarCitizen", r"Games\StarCitizen"] {
            bases.push(PathBuf::from(format!(r"{d}:\{s}")));
        }
    }
    for b in bases {
        for c in ["LIVE", "PTU", "EPTU", "HOTFIX", "TECH-PREVIEW"] {
            add(b.join(c));
        }
    }
    out
}

fn attr(xml: &str, name: &str) -> Option<String> {
    let tag = xml.split("<Attr ").find(|t| t.contains(&format!("name=\"{name}\"")))?;
    let v = tag.split("value=\"").nth(1)?.split('"').next()?;
    let v = v.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#39;", "'").replace("&amp;", "&");
    (!v.is_empty()).then_some(v)
}

#[derive(Default, Clone, Debug)]
pub struct GameOptions {
    pub enabled: bool,
    pub actions: bool,
    pub debug: bool,
}

fn profile(channel: &Path) -> Option<String> {
    for user in ["user", "USER"] {
        let p = channel.join(user).join("client").join("0").join("Profiles").join("default").join("attributes.xml");
        if let Ok(t) = fs::read(p) {
            return Some(String::from_utf8_lossy(&t).into_owned());
        }
    }
    None
}
pub fn options(channel: &Path) -> Option<GameOptions> {
    let x = profile(channel)?;
    let on = |n| attr(&x, n).as_deref() == Some("1");
    Some(GameOptions { enabled: on("GameTelemetryEnabled"), actions: on("GameTelemetryTriggerActions"), debug: on("GameTelemetryDebugInfo") })
}
pub fn game_passphrase(channel: &Path) -> Option<String> {
    attr(&profile(channel)?, "GameTelemetryPassphrase")
}

fn crypt(data: &[u8], protect: bool) -> Option<Vec<u8>> {
    unsafe {
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB::default();
        if protect {
            CryptProtectData(&input, None, None, None, None, 0, &mut out).ok()?;
        } else {
            CryptUnprotectData(&input, None, None, None, None, 0, &mut out).ok()?;
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        Some(v)
    }
}
fn pass_file() -> PathBuf {
    crate::config::dir().join("passphrase.dpapi")
}
/// Passphrase pegada a mano, cifrada para este usuario de Windows.
pub fn save_pass(p: Option<&str>) -> anyhow::Result<()> {
    match p {
        Some(p) => fs::write(pass_file(), crypt(p.as_bytes(), true).ok_or_else(|| anyhow::anyhow!("Windows no pudo cifrar la passphrase"))?)?,
        None => {
            let _ = fs::remove_file(pass_file());
        }
    }
    Ok(())
}
pub fn load_pass() -> Option<String> {
    String::from_utf8(crypt(&fs::read(pass_file()).ok()?, false)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_attributes() {
        let x = r#"<Attributes><Attr name="A" value="1"/><Attr name="GameTelemetryPassphrase" value="a&amp;b"/><Attr name="E" value=""/></Attributes>"#;
        assert_eq!(attr(x, "GameTelemetryPassphrase").as_deref(), Some("a&b"));
        assert_eq!(attr(x, "E"), None);
        assert_eq!(attr(x, "Nada"), None);
    }
    #[test]
    fn dpapi_roundtrip() {
        let c = crypt(b"hola", true).unwrap();
        assert_ne!(c, b"hola");
        assert_eq!(crypt(&c, false).unwrap(), b"hola");
    }
}
