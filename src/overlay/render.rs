//! Dibuja la escena: vidrio con D3D11 y contenido con Direct2D.
use crate::{
    config::Glass,
    modules::{self, Env, Kind},
    paint::*,
    state::{Boot, Frame, Live},
};
use std::time::Instant;
use windows::{
    core::{s, Interface, Result, PCSTR},
    Win32::{
        Foundation::{HMODULE, RECT},
        Graphics::{
            Direct2D::ID2D1Bitmap1,
            Direct3D::{Fxc::D3DCompile, ID3DBlob, D3D11_SRV_DIMENSION_TEXTURE2D, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP},
            Direct3D11::*,
            Dxgi::{Common::*, IDXGISurface},
        },
    },
};

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GlassCb {
    rect: [f32; 4],
    target: [f32; 2],
    src_org: [f32; 2],
    src_size: [f32; 2],
    radius: f32,
    scale: f32,
    accent: [f32; 4],
    opacity: f32,
    tint: f32,
    refr: f32,
    chroma: f32,
    blur_mix: f32,
    has_bg: f32,
    alpha: f32,
    select: f32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct BlurCb {
    dir: [f32; 2],
    lod: f32,
    pad: f32,
}

pub struct Target {
    pub rtv: ID3D11RenderTargetView,
    pub bmp: ID2D1Bitmap1,
    pub w: u32,
    pub h: u32,
}

struct Tex {
    tex: ID3D11Texture2D,
    srv: ID3D11ShaderResourceView,
    rtv: Option<ID3D11RenderTargetView>,
}
/// Copia de lo que hay detrás, con mips y una versión borrosa a un cuarto.
pub struct Backdrop {
    full: Tex,
    a: Tex,
    b: Tex,
    pub w: u32,
    pub h: u32,
    blur: f32,
}

#[derive(Clone)]
pub struct Item {
    pub kind: Kind,
    pub rect: [f32; 4],
    pub s: f32,
    pub compact: bool,
    pub transparency: f32,
    pub alpha: f32,
    pub hover: bool,
    pub selected: bool,
}
#[derive(Default, Clone)]
pub struct EditView {
    pub guides_x: Vec<f32>,
    pub guides_y: Vec<f32>,
    pub hint: Option<String>,
    /// Rectángulos de Listo y Perfil, y el texto del segundo.
    pub buttons: Option<([[f32; 4]; 2], String)>,
}
pub struct Scene<'a> {
    pub items: &'a [Item],
    pub live: &'a Live,
    pub acc: [f32; 3],
    /// 0 a pie, 1 con marca.
    pub branded: f32,
    pub streamer: bool,
    pub glass: &'a Glass,
    pub boot: Option<&'a Boot>,
    pub boot_full: bool,
    pub toast: Option<(&'a str, bool, f32)>,
    pub edit: Option<&'a EditView>,
    pub now: Instant,
    pub t: f32,
    pub dt: f32,
    pub ui: f32,
}

pub struct Renderer {
    pub dev: ID3D11Device,
    pub ctx: ID3D11DeviceContext,
    pub gfx: Gfx,
    vs_full: ID3D11VertexShader,
    ps_blur: ID3D11PixelShader,
    vs_glass: ID3D11VertexShader,
    ps_glass: ID3D11PixelShader,
    cb: ID3D11Buffer,
    cbb: ID3D11Buffer,
    smp: ID3D11SamplerState,
    blend: ID3D11BlendState,
    raster: ID3D11RasterizerState,
    empty: Frame,
}

fn compile(entry: PCSTR, model: PCSTR) -> Result<ID3DBlob> {
    let src = include_str!("glass.hlsl");
    let (mut out, mut err) = (None, None);
    let r = unsafe { D3DCompile(src.as_ptr() as _, src.len(), None, None, None, entry, model, 1 << 15, 0, &mut out, Some(&mut err)) };
    if let Err(e) = r {
        let msg = err.map(|b: ID3DBlob| unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize())).into_owned() }).unwrap_or_default();
        return Err(windows::core::Error::new(e.code(), msg));
    }
    Ok(out.unwrap())
}
fn bytes(b: &ID3DBlob) -> &[u8] {
    unsafe { std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()) }
}
pub fn device() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let mut last = None;
    for t in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        let (mut d, mut c) = (None, None);
        let r = unsafe { D3D11CreateDevice(None, t, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d), None, Some(&mut c)) };
        match r {
            Ok(()) => return Ok((d.unwrap(), c.unwrap())),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap())
}

impl Renderer {
    pub fn new() -> Result<Self> {
        let (dev, ctx) = device()?;
        unsafe {
            if let Ok(mt) = ctx.cast::<ID3D11Multithread>() {
                let _ = mt.SetMultithreadProtected(true);
            }
            let (mut vf, mut pb, mut vg, mut pg) = (None, None, None, None);
            dev.CreateVertexShader(bytes(&compile(s!("vs_full"), s!("vs_5_0"))?), None, Some(&mut vf))?;
            dev.CreatePixelShader(bytes(&compile(s!("ps_blur"), s!("ps_5_0"))?), None, Some(&mut pb))?;
            dev.CreateVertexShader(bytes(&compile(s!("vs_glass"), s!("vs_5_0"))?), None, Some(&mut vg))?;
            dev.CreatePixelShader(bytes(&compile(s!("ps_glass"), s!("ps_5_0"))?), None, Some(&mut pg))?;
            let buf = |n: usize| -> Result<ID3D11Buffer> {
                let mut b = None;
                dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: n as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut b))?;
                Ok(b.unwrap())
            };
            let mut smp = None;
            dev.CreateSamplerState(
                &D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: D3D11_TEXTURE_ADDRESS_MIRROR, AddressV: D3D11_TEXTURE_ADDRESS_MIRROR, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: f32::MAX, ComparisonFunc: D3D11_COMPARISON_NEVER, MaxAnisotropy: 1, ..Default::default() },
                Some(&mut smp),
            )?;
            let mut bd = D3D11_BLEND_DESC::default();
            bd.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            let mut blend = None;
            dev.CreateBlendState(&bd, Some(&mut blend))?;
            let mut raster = None;
            dev.CreateRasterizerState(&D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, DepthClipEnable: true.into(), ..Default::default() }, Some(&mut raster))?;
            let gfx = Gfx::new(&dev)?;
            Ok(Self {
                cb: buf(size_of::<GlassCb>())?,
                cbb: buf(size_of::<BlurCb>())?,
                vs_full: vf.unwrap(),
                ps_blur: pb.unwrap(),
                vs_glass: vg.unwrap(),
                ps_glass: pg.unwrap(),
                smp: smp.unwrap(),
                blend: blend.unwrap(),
                raster: raster.unwrap(),
                gfx,
                dev,
                ctx,
                empty: Frame::default(),
            })
        }
    }

    fn tex(&self, w: u32, h: u32, mips: u32, rt: bool) -> Result<Tex> {
        unsafe {
            let mut t = None;
            self.dev.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: w.max(1),
                    Height: h.max(1),
                    MipLevels: mips,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
                    MiscFlags: if mips != 1 { D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32 } else { 0 },
                    ..Default::default()
                },
                None,
                Some(&mut t),
            )?;
            let tex: ID3D11Texture2D = t.unwrap();
            let mut srv = None;
            self.dev.CreateShaderResourceView(
                &tex,
                Some(&D3D11_SHADER_RESOURCE_VIEW_DESC { Format: DXGI_FORMAT_B8G8R8A8_UNORM, ViewDimension: D3D11_SRV_DIMENSION_TEXTURE2D, Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_SRV { MostDetailedMip: 0, MipLevels: u32::MAX } } }),
                Some(&mut srv),
            )?;
            let mut rtv = None;
            if rt {
                self.dev.CreateRenderTargetView(&tex, None, Some(&mut rtv))?;
            }
            Ok(Tex { tex, srv: srv.unwrap(), rtv })
        }
    }

    pub fn target_from(&self, tex: &ID3D11Texture2D) -> Result<Target> {
        unsafe {
            let mut d = D3D11_TEXTURE2D_DESC::default();
            tex.GetDesc(&mut d);
            let mut rtv = None;
            self.dev.CreateRenderTargetView(tex, None, Some(&mut rtv))?;
            Ok(Target { rtv: rtv.unwrap(), bmp: self.gfx.target(&tex.cast::<IDXGISurface>()?)?, w: d.Width, h: d.Height })
        }
    }

    pub fn backdrop(&self, w: u32, h: u32) -> Result<Backdrop> {
        Ok(Backdrop { full: self.tex(w, h, 0, false)?, a: self.tex(w / 4, h / 4, 1, true)?, b: self.tex(w / 4, h / 4, 1, true)?, w, h, blur: -1.0 })
    }
    pub fn backdrop_pixels(&self, w: u32, h: u32, bgra: &[u8], blur: f32) -> Result<Backdrop> {
        let mut b = self.backdrop(w, h)?;
        unsafe { self.ctx.UpdateSubresource(&b.full.tex, 0, None, bgra.as_ptr() as _, w * 4, 0) };
        self.reblur(&mut b, blur);
        Ok(b)
    }
    pub fn feed(&self, b: &mut Backdrop, src: &ID3D11Texture2D, blur: f32) {
        unsafe {
            let bx = D3D11_BOX { left: 0, top: 0, front: 0, right: b.w, bottom: b.h, back: 1 };
            self.ctx.CopySubresourceRegion(&b.full.tex, 0, 0, 0, 0, src, 0, Some(&bx));
        }
        self.reblur(b, blur);
    }
    pub fn blur_changed(&self, b: &Backdrop, blur: f32) -> bool {
        b.blur != blur
    }
    pub fn reblur(&self, b: &mut Backdrop, blur: f32) {
        b.blur = blur;
        let (w, h) = ((b.w / 4).max(1), (b.h / 4).max(1));
        unsafe {
            let c = &self.ctx;
            c.OMSetRenderTargets(None, None);
            c.PSSetShaderResources(0, Some(&[None, None]));
            c.GenerateMips(&b.full.srv);
            c.IASetInputLayout(None);
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.RSSetState(&self.raster);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1.0, ..Default::default() }]));
            c.OMSetBlendState(None, None, u32::MAX);
            c.VSSetShader(&self.vs_full, None);
            c.PSSetShader(&self.ps_blur, None);
            c.PSSetSamplers(0, Some(&[Some(self.smp.clone())]));
            c.PSSetConstantBuffers(0, Some(&[Some(self.cbb.clone())]));
            // Escala con el alto para que se vea igual en 1080p, 1440p y 4K.
            let r = blur * 1.9 * b.h.min(b.w) as f32 / 1440.0;
            for (src, dst, dir, lod) in [(&b.full.srv, &b.a, [r / w as f32, 0.0], 2.0), (&b.a.srv, &b.b, [0.0, r / h as f32], 0.0)] {
                c.PSSetShaderResources(0, Some(&[None]));
                c.OMSetRenderTargets(Some(&[dst.rtv.clone()]), None);
                c.PSSetShaderResources(0, Some(&[Some(src.clone())]));
                let k = BlurCb { dir, lod, pad: 0.0 };
                c.UpdateSubresource(&self.cbb, 0, None, &k as *const _ as _, 0, 0);
                c.Draw(3, 0);
            }
            c.OMSetRenderTargets(None, None);
        }
    }

    fn glass(&self, cb: GlassCb) {
        unsafe {
            self.ctx.UpdateSubresource(&self.cb, 0, None, &cb as *const _ as _, 0, 0);
            self.ctx.Draw(4, 0);
        }
    }

    /// Regresa `true` si algo sigue moviéndose y conviene dibujar otro cuadro.
    pub fn draw(&mut self, tg: &Target, bd: Option<(&Backdrop, [f32; 2])>, sc: &Scene) -> Result<bool> {
        let g = sc.glass;
        let mut moving = false;
        let base = GlassCb {
            target: [tg.w as f32, tg.h as f32],
            src_org: bd.map_or([0.0; 2], |b| b.1),
            src_size: bd.map_or([1.0; 2], |b| [b.0.w as f32, b.0.h as f32]),
            accent: [sc.acc[0], sc.acc[1], sc.acc[2], sc.branded],
            tint: g.tint,
            refr: g.refraction,
            chroma: g.chroma,
            blur_mix: (g.blur * 6.0).min(1.0),
            has_bg: bd.is_some() as u8 as f32,
            ..Default::default()
        };
        // Arranque de nave: la escena espera a que salga el logo.
        let boot = sc.boot.and_then(|b| {
            let p = sc.now.saturating_duration_since(b.at).as_secs_f32() / b.secs;
            (p < 1.0).then_some((b, p))
        });
        let hold = boot.map_or(1.0, |(_, p)| smooth(0.80, 1.0, p));
        let boot_box = boot.map(|(_, p)| {
            let a = smooth(0.0, 0.14, p) * (1.0 - smooth(0.84, 1.0, p));
            let (w, h) = (tg.w as f32, tg.h as f32);
            if sc.boot_full {
                ([0.0, 0.0, w, h], 0.0, a)
            } else {
                let k = sc.ui * (0.94 + 0.06 * smooth(0.0, 0.2, p) + 0.04 * smooth(0.84, 1.0, p));
                let (bw, bh) = (480.0 * k, 300.0 * k);
                ([(w - bw) / 2.0, h * 0.42 - bh / 2.0, bw, bh], 34.0 * k, a)
            }
        });
        let toast_box = sc.toast.map(|(t, _, a)| {
            let s = sc.ui;
            let w = (width(t, 15.0) + 62.0) * s;
            [(tg.w as f32 - w) / 2.0, tg.h as f32 * 0.78 + (1.0 - a) * 10.0 * s, w, 46.0 * s]
        });
        let hint_box = sc.edit.and_then(|e| e.hint.as_ref()).map(|h| {
            let n = h.lines().map(|l| width(l, 13.0)).fold(0.0, f32::max);
            let w = ((n + 48.0) * sc.ui).min(tg.w as f32 - 16.0);
            [(tg.w as f32 - w) / 2.0, tg.h as f32 * 0.5 - 74.0 * sc.ui, w, 146.0 * sc.ui]
        });
        unsafe {
            let c = &self.ctx;
            c.OMSetRenderTargets(None, None);
            c.PSSetShaderResources(0, Some(&[bd.map(|b| b.0.full.srv.clone()), bd.map(|b| b.0.b.srv.clone())]));
            c.OMSetRenderTargets(Some(&[Some(tg.rtv.clone())]), None);
            c.ClearRenderTargetView(&tg.rtv, &if sc.edit.is_some() { [0.0, 0.0, 0.0, 0.30] } else { [0.0; 4] });
            c.RSSetState(&self.raster);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: tg.w as f32, Height: tg.h as f32, MaxDepth: 1.0, ..Default::default() }]));
            c.RSSetScissorRects(Some(&[RECT { left: 0, top: 0, right: tg.w as i32, bottom: tg.h as i32 }]));
            c.IASetInputLayout(None);
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            c.OMSetBlendState(&self.blend, None, u32::MAX);
            c.VSSetShader(&self.vs_glass, None);
            c.PSSetShader(&self.ps_glass, None);
            c.VSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
            c.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
            c.PSSetSamplers(0, Some(&[Some(self.smp.clone())]));
        }
        for i in sc.items {
            let a = i.alpha * hold;
            if a > 0.003 {
                self.glass(GlassCb { rect: i.rect, radius: 24.0 * i.s, scale: i.s, opacity: 1.0 - i.transparency, alpha: a, select: i.selected as u8 as f32, ..base });
            }
        }
        for (r, rad, a, o) in [
            boot_box.map(|(r, rad, a)| (r, rad, a, if sc.boot_full { 0.92 } else { 1.0 })),
            toast_box.map(|r| (r, r[3] / 2.0, sc.toast.unwrap().2, 1.0)),
            hint_box.map(|r| (r, 24.0 * sc.ui, 1.0, 1.0)),
        ]
        .into_iter()
        .flatten()
        {
            self.glass(GlassCb { rect: r, radius: rad, scale: sc.ui, opacity: o, alpha: a, tint: g.tint.max(0.45), ..base });
        }
        unsafe {
            self.ctx.PSSetShaderResources(0, Some(&[None, None]));
            self.ctx.OMSetRenderTargets(None, None);
        }

        let gfx = &mut self.gfx;
        gfx.begin(&tg.bmp, sc.dt);
        let f: &Frame = sc.live.frame.as_deref().unwrap_or(&self.empty);
        let acc = [sc.acc[0], sc.acc[1], sc.acc[2], 1.0];
        let dim = if sc.live.link == crate::state::LinkState::Stale { 0.5 } else { 1.0 };
        for i in sc.items {
            let a = i.alpha * hold;
            if a <= 0.003 {
                continue;
            }
            gfx.shadow = i.transparency;
            gfx.place(i.kind as u64, i.rect[0], i.rect[1], i.s, a * g.content * dim);
            modules::draw(i.kind, i.compact, i.kind.size(i.compact), gfx, &Env { live: sc.live, f, acc, streamer: sc.streamer, t: sc.t, hover: i.hover });
            if sc.edit.is_some() {
                let (w, h) = i.kind.size(i.compact);
                gfx.alpha = 1.0;
                gfx.shadow = 0.0;
                gfx.line(w - 16.0, h - 7.0, w - 7.0, h - 16.0, 2.0, white(0.9));
                gfx.line(w - 11.0, h - 6.0, w - 6.0, h - 11.0, 2.0, white(0.9));
            }
        }
        moving |= gfx.moving;
        gfx.shadow = 0.0;
        if let (Some((b, p)), Some((r, _, a))) = (boot, boot_box) {
            moving = true;
            let k = if sc.boot_full { sc.ui * 1.7 } else { r[2] / 480.0 };
            let (ox, oy) = (r[0] + r[2] / 2.0 - 240.0 * k, r[1] + r[3] / 2.0 - 150.0 * k);
            gfx.place(1000, ox, oy, k, a);
            let ink = smooth(0.08, 0.5, p);
            if let Some(br) = b.brand {
                gfx.logo(br, 90.0, 34.0, 300.0, 156.0, 1.0, white(0.10));
                gfx.logo(br, 90.0, 34.0, 300.0, 156.0, ink, acc);
            } else {
                gfx.text(240.0, 128.0, "StatsCitizen", 30.0, W::Med, Al::C, white(ink));
            }
            let n = smooth(0.30, 0.55, p);
            gfx.text(240.0, 230.0 + (1.0 - n) * 6.0, &fit(&b.ship, 20.0, 430.0), 20.0, W::Med, Al::C, white(n));
            gfx.rect(180.0, 256.0, 120.0, 3.0, 1.5, white(0.16));
            gfx.rect(180.0, 256.0, 120.0 * smooth(0.05, 0.8, p), 3.0, 1.5, acc);
        }
        if let (Some((t, ok, a)), Some(r)) = (sc.toast, toast_box) {
            moving |= a < 1.0;
            gfx.place(1001, r[0], r[1], sc.ui, a);
            gfx.dot(23.0, 23.0, 4.0, if ok { acc } else { AMBER });
            gfx.text(38.0, 28.0, t, 15.0, W::Med, Al::L, white(1.0));
        }
        if let Some(e) = sc.edit {
            gfx.place(1002, 0.0, 0.0, 1.0, 1.0);
            for x in &e.guides_x {
                gfx.line(*x, 0.0, *x, tg.h as f32, 1.0, white(0.6));
            }
            for y in &e.guides_y {
                gfx.line(0.0, *y, tg.w as f32, *y, 1.0, white(0.6));
            }
            if let (Some(h), Some(r)) = (&e.hint, hint_box) {
                gfx.place(1003, r[0], r[1], sc.ui, 1.0);
                for (n, l) in h.lines().enumerate() {
                    gfx.text(r[2] / sc.ui / 2.0, 34.0 + n as f32 * 23.0, l, 13.0, if n == 0 { W::Bold } else { W::Reg }, Al::C, white(if n == 0 { 1.0 } else { 0.75 }));
                }
            }
            if let Some((bs, profile)) = &e.buttons {
                gfx.place(1004, 0.0, 0.0, 1.0, 1.0);
                for (b, t, fill, ink) in [(bs[0], "Done (Esc)", white(0.95), [0.05, 0.05, 0.07, 1.0]), (bs[1], profile.as_str(), white(0.16), white(1.0))] {
                    gfx.rect(b[0], b[1], b[2], b[3], b[3] / 2.0, fill);
                    gfx.text(b[0] + b[2] / 2.0, b[1] + b[3] / 2.0 + 4.8 * sc.ui, t, 13.0 * sc.ui, W::Bold, Al::C, ink);
                }
            }
        }
        gfx.end()?;
        Ok(moving)
    }

    /// Lee un destino a RGBA (solo para capturas de prueba).
    pub fn read(&self, tex: &ID3D11Texture2D) -> Result<(u32, u32, Vec<u8>)> {
        unsafe {
            let mut d = D3D11_TEXTURE2D_DESC::default();
            tex.GetDesc(&mut d);
            let sd = D3D11_TEXTURE2D_DESC { Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, MipLevels: 1, ..d };
            let mut st = None;
            self.dev.CreateTexture2D(&sd, None, Some(&mut st))?;
            let st = st.unwrap();
            self.ctx.CopySubresourceRegion(&st, 0, 0, 0, 0, tex, 0, None);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&st, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let mut out = Vec::with_capacity((d.Width * d.Height * 4) as usize);
            for y in 0..d.Height {
                let row = std::slice::from_raw_parts((m.pData as *const u8).add((y * m.RowPitch) as usize), (d.Width * 4) as usize);
                for p in row.chunks_exact(4) {
                    out.extend([p[2], p[1], p[0], p[3]]);
                }
            }
            self.ctx.Unmap(&st, 0);
            Ok((d.Width, d.Height, out))
        }
    }
    pub fn offscreen(&self, w: u32, h: u32) -> Result<(ID3D11Texture2D, Target)> {
        let t = self.tex(w, h, 1, true)?;
        let tg = self.target_from(&t.tex)?;
        Ok((t.tex, tg))
    }
}

pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
