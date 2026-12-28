//! Fabricantes: reconocimiento, color y logo.
pub struct Brand {
    pub id: &'static str,
    pub name: &'static str,
    pub prefixes: &'static [&'static str],
    pub keywords: &'static [&'static str],
    pub color: [u8; 3],
    pub svg: &'static [u8],
}
macro_rules! b {
    ($id:literal,$name:literal,$file:literal,$pre:expr,$key:expr,$c:expr) => {
        Brand { id: $id, name: $name, prefixes: $pre, keywords: $key, color: $c, svg: include_bytes!(concat!("../assets/brands/", $file, ".svg")) }
    };
}
/// Los colores salen del logo; donde el logo es negro, son elección nuestra.
pub static BRANDS: &[Brand] = &[
    b!("aegis", "Aegis Dynamics", "aegis", &["AEGS"], &["aegis"], [0xc2, 0x23, 0x23]),
    b!("anvil", "Anvil Aerospace", "anvil-aerospace", &["ANVL"], &["anvil"], [0x8a, 0x90, 0x5c]),
    b!("aopoa", "Aopoa", "aopoa", &["XIAN", "XNAA"], &["aopoa"], [0x8e, 0xb8, 0x2c]),
    b!("argo", "Argo Astronautics", "argo-astronautics", &["ARGO"], &["argo"], [0xc8, 0x55, 0x20]),
    b!("banu", "Banu", "banu", &["BANU"], &["banu"], [0xd0, 0x8a, 0x4e]),
    b!("cnou", "Consolidated Outland", "consolidated-outland", &["CNOU"], &["consolidated", "outland"], [0x4f, 0xb3, 0xbf]),
    b!("crusader", "Crusader Industries", "crusader", &["CRUS"], &["crusader"], [0x17, 0x72, 0xd5]),
    b!("drake", "Drake Interplanetary", "drake", &["DRAK"], &["drake"], [0xe0, 0x6a, 0x2a]),
    b!("esperia", "Esperia", "esperia", &["ESPR", "VNCL"], &["esperia"], [0xb2, 0x45, 0x35]),
    b!("gatac", "Gatac Manufacture", "gatac", &["GAMA"], &["gatac"], [0x8e, 0x3b, 0x9c]),
    b!("greycat", "Greycat Industrial", "greycat", &["GRIN"], &["greycat"], [0xff, 0xa7, 0x2b]),
    b!("kruger", "Kruger Intergalactic", "kruger-intergalactic", &["KRIG"], &["kruger", "krüger"], [0xe8, 0x4a, 0x5f]),
    b!("mirai", "Mirai", "mirai", &["MRAI", "MIRA"], &["mirai"], [0xea, 0x1d, 0x25]),
    b!("misc", "MISC", "misc", &["MISC"], &["musashi", "misc"], [0x1f, 0x86, 0xb0]),
    b!("origin", "Origin Jumpworks", "origin", &["ORIG"], &["origin"], [0xe3, 0xcf, 0xa6]),
    b!("rsi", "Roberts Space Industries", "rsi", &["RSI"], &["roberts", "rsi"], [0xfb, 0xb8, 0x15]),
    b!("tumbril", "Tumbril Land Systems", "tumbril", &["TMBL"], &["tumbril"], [0xc2, 0xa4, 0x5a]),
];

/// El prefijo de la clase no depende del idioma del juego, así que manda sobre el nombre.
pub fn find(class_name: &str, manufacturer: &str) -> Option<&'static Brand> {
    let prefix = class_name.split('_').next().unwrap_or("");
    if let Some(b) = BRANDS.iter().find(|b| b.prefixes.iter().any(|p| p.eq_ignore_ascii_case(prefix))) {
        return Some(b);
    }
    let m = manufacturer.to_lowercase();
    if m.is_empty() {
        return None;
    }
    BRANDS.iter().find(|b| b.keywords.iter().any(|k| m.contains(k)))
}

pub fn by_id(id: &str) -> Option<&'static Brand> {
    BRANDS.iter().find(|b| b.id == id)
}

pub type Rgb = [f32; 3];

/// Aclara el color hasta que se lea sobre vidrio oscuro, sin cambiar el tono.
pub fn legible(c: [u8; 3]) -> Rgb {
    let mut v = c.map(|x| x as f32 / 255.0);
    let lum = |v: &Rgb| 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
    let max = v.iter().cloned().fold(0.0, f32::max).max(0.001);
    v = v.map(|x| x / max * max.max(0.96));
    for _ in 0..40 {
        if lum(&v) >= 0.42 {
            break;
        }
        v = v.map(|x| x + (1.0 - x) * 0.04);
    }
    v
}

pub struct Mask {
    pub w: u32,
    pub h: u32,
    /// BGRA premultiplicado: blanco con alfa.
    pub bgra: Vec<u8>,
}

/// Logo como máscara blanca recortada a su contenido. Los tonos secundarios quedan más tenues.
pub fn logo_mask(b: &Brand, px: u32) -> Option<Mask> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(b.svg, &usvg::Options::default()).ok()?;
    let s = px as f32 / tree.size().width().max(tree.size().height());
    let mut pm = tiny_skia::Pixmap::new(px, px)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(s, s), &mut pm.as_mut());
    let sat = |p: &tiny_skia::PremultipliedColorU8| {
        let c = p.demultiply();
        c.red().max(c.green()).max(c.blue()) - c.red().min(c.green()).min(c.blue())
    };
    let colored = pm.pixels().iter().filter(|p| p.alpha() > 128 && sat(p) > 60).count();
    let solid = pm.pixels().iter().filter(|p| p.alpha() > 128).count();
    let two_tone = colored > solid / 50;
    let a: Vec<u8> = pm
        .pixels()
        .iter()
        .map(|p| if two_tone && sat(p) <= 60 { (p.alpha() as f32 * 0.6) as u8 } else { p.alpha() })
        .collect();
    let (mut x0, mut y0, mut x1, mut y1) = (px, px, 0, 0);
    for y in 0..px {
        for x in 0..px {
            if a[(y * px + x) as usize] > 8 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
    let mut bgra = Vec::with_capacity((w * h * 4) as usize);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let v = a[(y * px + x) as usize];
            bgra.extend([v, v, v, v]);
        }
    }
    Some(Mask { w, h, bgra })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_by_class_then_name() {
        assert_eq!(find("ORIG_300i", "").unwrap().id, "origin");
        assert_eq!(find("RSI_Aurora_MR", "Roberts Space Industries").unwrap().id, "rsi");
        assert_eq!(find("", "Musashi Industrial & Starflight Concern").unwrap().id, "misc");
        assert!(find("XXXX_Foo", "").is_none());
    }
    #[test]
    fn every_logo_renders_and_color_is_legible() {
        for b in BRANDS {
            let m = logo_mask(b, 256).unwrap_or_else(|| panic!("{} vacío", b.id));
            assert_eq!(m.bgra.len(), (m.w * m.h * 4) as usize);
            let c = legible(b.color);
            assert!(0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] >= 0.4, "{}", b.id);
        }
    }
}
