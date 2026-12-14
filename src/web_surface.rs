//! Captures only our WebView composition visual, never another app or screen.
//! Raw BGRA frames avoid screenshot compression and image decoding per frame.
use super::*;
use windows::{
    core::Interface,
    Foundation::Numerics::Vector2,
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    System::DispatcherQueueController,
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dxgi::{
                Common::DXGI_SAMPLE_DESC, IDXGIAdapter, IDXGIDevice, DXGI_ERROR_WAS_STILL_DRAWING,
            },
        },
        System::WinRT::{
            CreateDispatcherQueueController,
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            DispatcherQueueOptions, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        },
    },
    UI::Composition::{Compositor, ContainerVisual},
};

pub(super) struct WebSurface {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    direct: IDirect3DDevice,
    staging: Vec<ID3D11Texture2D>,
    pending: std::collections::VecDeque<(usize, [usize; 2])>,
    staging_size: [u32; 2],
    pub root: ContainerVisual,
    _compositor: Compositor,
    dispatcher: DispatcherQueueController,
}

impl WebSurface {
    pub fn new(size: [u32; 2]) -> windows::core::Result<Self> {
        unsafe {
            let dispatcher = CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?;
            let compositor = Compositor::new()?;
            let root = compositor.CreateContainerVisual()?;
            root.SetSize(Vector2 {
                X: size[0] as f32,
                Y: size[1] as f32,
            })?;
            let item = GraphicsCaptureItem::CreateFromVisual(&root)?;
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(
                None::<&IDXGIAdapter>,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device = device.unwrap();
            let context = context.unwrap();
            let dxgi: IDXGIDevice = device.cast()?;
            let direct: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                &direct,
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                2,
                SizeInt32 {
                    Width: size[0] as i32,
                    Height: size[1] as i32,
                },
            )?;
            let session = pool.CreateCaptureSession(&item)?;
            session.SetIsCursorCaptureEnabled(false)?;
            let _ = session.SetMinUpdateInterval(windows::Foundation::TimeSpan { Duration: 0 });
            session.StartCapture()?;
            Ok(Self {
                pool,
                session,
                device,
                context,
                direct,
                staging: Vec::new(),
                pending: Default::default(),
                staging_size: [0, 0],
                root,
                _compositor: compositor,
                dispatcher,
            })
        }
    }

    pub fn resize(&mut self, size: [u32; 2]) -> windows::core::Result<()> {
        self.root.SetSize(Vector2 {
            X: size[0] as f32,
            Y: size[1] as f32,
        })?;
        self.pool.Recreate(
            &self.direct,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            SizeInt32 {
                Width: size[0] as i32,
                Height: size[1] as i32,
            },
        )?;
        self.staging.clear();
        self.pending.clear();
        Ok(())
    }

    pub fn take_frame(&mut self) -> windows::core::Result<Option<ColorImage>> {
        // Read the previous copy only when ready. Mapping immediately after
        // CopyResource synchronizes CPU/GPU and can halve presentation cadence.
        let image = self.read_ready()?;
        let mut newest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            if let Some(old) = newest.replace(frame) {
                let _ = old.Close();
            }
        }
        if let Some(frame) = newest {
            let result = self.enqueue(&frame);
            let _ = frame.Close();
            result?;
        }
        Ok(image)
    }

    fn enqueue(
        &mut self,
        frame: &windows::Graphics::Capture::Direct3D11CaptureFrame,
    ) -> windows::core::Result<()> {
        unsafe {
            let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
            let source: ID3D11Texture2D = access.GetInterface()?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            source.GetDesc(&mut desc);
            if self.staging.is_empty() || self.staging_size != [desc.Width, desc.Height] {
                self.pending.clear();
                self.staging.clear();
                for _ in 0..2 {
                    let mut texture = None;
                    self.device.CreateTexture2D(
                        &D3D11_TEXTURE2D_DESC {
                            Usage: D3D11_USAGE_STAGING,
                            BindFlags: 0,
                            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                            MiscFlags: 0,
                            MipLevels: 1,
                            ArraySize: 1,
                            SampleDesc: DXGI_SAMPLE_DESC {
                                Count: 1,
                                Quality: 0,
                            },
                            ..desc
                        },
                        None,
                        Some(&mut texture),
                    )?;
                    self.staging.push(texture.unwrap());
                }
                self.staging_size = [desc.Width, desc.Height];
            }
            if let Some(slot) =
                (0..2).find(|slot| !self.pending.iter().any(|(pending, _)| pending == slot))
            {
                let content = frame.ContentSize()?;
                let size = [
                    (content.Width.max(1) as usize).min(desc.Width as usize),
                    (content.Height.max(1) as usize).min(desc.Height as usize),
                ];
                self.context.CopyResource(&self.staging[slot], &source);
                self.context.Flush();
                self.pending.push_back((slot, size));
            }
        }
        Ok(())
    }

    fn read_ready(&mut self) -> windows::core::Result<Option<ColorImage>> {
        let Some(&(slot, [width, height])) = self.pending.front() else {
            return Ok(None);
        };
        unsafe {
            let texture = &self.staging[slot];
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if let Err(error) = self.context.Map(
                texture,
                0,
                D3D11_MAP_READ,
                D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32,
                Some(&mut mapped),
            ) {
                if error.code() == DXGI_ERROR_WAS_STILL_DRAWING {
                    return Ok(None);
                }
                return Err(error);
            }
            let mut pixels = Vec::with_capacity(width * height);
            for y in 0..height {
                let row = std::slice::from_raw_parts(
                    (mapped.pData as *const u8).add(y * mapped.RowPitch as usize),
                    width * 4,
                );
                for pixel in row.chunks_exact(4) {
                    pixels.push(eframe::egui::Color32::from_rgb(
                        pixel[2], pixel[1], pixel[0],
                    ));
                }
            }
            self.context.Unmap(texture, 0);
            self.pending.pop_front();
            Ok(Some(ColorImage {
                size: [width, height],
                pixels,
            }))
        }
    }
}

impl Drop for WebSurface {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
        let _ = self.dispatcher.ShutdownQueueAsync();
    }
}
