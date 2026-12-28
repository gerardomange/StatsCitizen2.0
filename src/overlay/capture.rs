//! Windows.Graphics.Capture. La imagen vive en la GPU y solo alimenta el vidrio.
use windows::{
    core::{factory, Interface, Result},
    Foundation::TimeSpan,
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::HWND,
        Graphics::{
            Direct3D11::{ID3D11Device, ID3D11Texture2D},
            Dxgi::IDXGIDevice,
            Gdi::HMONITOR,
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
        },
    },
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Source {
    Window(isize),
    Monitor(isize),
}

pub struct Capture {
    pub source: Source,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    dev: IDirect3DDevice,
    size: SizeInt32,
    _item: GraphicsCaptureItem,
}

impl Capture {
    pub fn start(dev: &ID3D11Device, source: Source, hz: u32) -> Result<Self> {
        unsafe {
            let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
            let item: GraphicsCaptureItem = match source {
                Source::Window(h) => interop.CreateForWindow(HWND(h as _))?,
                Source::Monitor(h) => interop.CreateForMonitor(HMONITOR(h as _))?,
            };
            let d: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dev.cast::<IDXGIDevice>()?)?.cast()?;
            let size = item.Size()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&d, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)?;
            let session = pool.CreateCaptureSession(&item)?;
            let _ = session.SetIsCursorCaptureEnabled(false);
            let _ = session.SetIsBorderRequired(false);
            // Tope de velocidad: el vidrio no necesita los 164 Hz del monitor.
            let _ = session.SetMinUpdateInterval(TimeSpan { Duration: 10_000_000 / hz.max(1) as i64 - 10_000 });
            session.StartCapture()?;
            Ok(Self { source, pool, session, dev: d, size, _item: item })
        }
    }
    pub fn size(&self) -> (u32, u32) {
        (self.size.Width.max(1) as u32, self.size.Height.max(1) as u32)
    }
    pub fn borderless(&self) -> bool {
        self.session.IsBorderRequired().is_ok_and(|b| !b)
    }
    /// Entrega el cuadro más nuevo, si hay. `use_it` corre antes de devolverlo al sistema.
    pub fn latest(&mut self, use_it: impl FnOnce(&ID3D11Texture2D, u32, u32)) -> Result<bool> {
        let mut last = None;
        while let Ok(f) = self.pool.TryGetNextFrame() {
            if let Some(old) = std::mem::replace(&mut last, Some(f)) {
                let _ = old.Close();
            }
        }
        let Some(f) = last else { return Ok(false) };
        let cs = f.ContentSize()?;
        if cs != self.size {
            f.Close()?;
            if cs.Width > 0 && cs.Height > 0 {
                self.size = cs;
                self.pool.Recreate(&self.dev, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, cs)?;
            }
            return Ok(false);
        }
        let tex: ID3D11Texture2D = unsafe { f.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()? };
        let (w, h) = self.size();
        use_it(&tex, w, h);
        f.Close()?;
        Ok(true)
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
