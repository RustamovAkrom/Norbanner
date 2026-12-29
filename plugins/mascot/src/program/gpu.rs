//! The graphics card: a Direct3D 11 device, and DirectComposition to show
//! her in a window that covers the whole desktop but holds no picture of its
//! own: only she and her words do, and both move with their drawing.

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Foundation::{HMODULE, HWND, POINT, RECT},
        Graphics::{
            Direct2D::{
                D2D1_DEBUG_LEVEL_NONE, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_OPTIONS,
                D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory, ID2D1DeviceContext,
                ID2D1Factory1,
            },
            Direct3D::{
                D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, Fxc::D3DCompile,
                ID3DBlob,
            },
            Direct3D11::{
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
                D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11DeviceContext1,
                ID3D11RenderTargetView, ID3D11Texture2D,
            },
            DirectComposition::{
                DCompositionCreateDevice, IDCompositionDevice, IDCompositionEffectGroup,
                IDCompositionSurface, IDCompositionTarget, IDCompositionVisual,
            },
            DirectWrite::{DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory6},
            Dxgi::{
                Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM},
                IDXGIDevice, IDXGIDevice3,
            },
        },
    },
    core::{Interface, PCSTR, s},
};

use super::paper::Fonts;

pub struct Gpu {
    pub d3d: ID3D11Device,
    pub ctx: ID3D11DeviceContext,
    pub factory: ID2D1Factory1,
    pub dc: ID2D1DeviceContext,
    pub dwrite: IDWriteFactory6,
    pub fonts: Fonts,
    dcomp: IDCompositionDevice,
}

fn device(driver: D3D_DRIVER_TYPE) -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut device, mut context) = (None, None);
    // SAFETY: Out-pointers are valid locals.
    unsafe {
        D3D11CreateDevice(
            None,
            driver,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
    }
    Ok((
        device.context("no Direct3D device")?,
        context.context("no Direct3D context")?,
    ))
}

impl Gpu {
    pub fn new() -> Result<Self> {
        let (d3d, ctx) = device(D3D_DRIVER_TYPE_HARDWARE)
            .or_else(|_| device(D3D_DRIVER_TYPE_WARP))
            .context("could not create a Direct3D 11 device")?;
        let dxgi: IDXGIDevice = d3d.cast()?;
        // SAFETY: Plain factory and device creation on this thread.
        unsafe {
            let factory: ID2D1Factory1 = D2D1CreateFactory(
                D2D1_FACTORY_TYPE_SINGLE_THREADED,
                Some(&D2D1_FACTORY_OPTIONS {
                    debugLevel: D2D1_DEBUG_LEVEL_NONE,
                }),
            )?;
            let dc = factory
                .CreateDevice(&dxgi)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let dwrite = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            Ok(Self {
                dcomp: DCompositionCreateDevice(&dxgi)?,
                fonts: Fonts::load(&dwrite),
                dwrite,
                d3d,
                ctx,
                factory,
                dc,
            })
        }
    }

    /// Gives back what the driver keeps only to be quicker next time.
    pub fn rest(&self) {
        // SAFETY: Between frames, on the thread that draws; every frame binds
        // what it uses.
        unsafe {
            if let Ok(device) = self.dc.GetDevice() {
                device.ClearResources(0);
            }
            self.ctx.ClearState();
            self.ctx.Flush();
            if let Ok(device) = self.d3d.cast::<IDXGIDevice3>() {
                device.Trim();
            }
        }
    }
}

/// What a window shows: layers over nothing.
pub struct Scene {
    dcomp: IDCompositionDevice,
    _target: IDCompositionTarget,
    root: IDCompositionVisual,
}

impl Scene {
    pub fn new(gpu: &Gpu, hwnd: HWND) -> Result<Self> {
        // SAFETY: Our own window; the objects are kept alive by the scene.
        unsafe {
            let target = gpu.dcomp.CreateTargetForHwnd(hwnd, true)?;
            let root = gpu.dcomp.CreateVisual()?;
            target.SetRoot(&root)?;
            Ok(Self {
                dcomp: gpu.dcomp.clone(),
                _target: target,
                root,
            })
        }
    }

    /// A new layer, over the ones there are.
    pub fn layer(&self) -> Result<Layer> {
        // SAFETY: Plain creation; the visual is kept by the layer and the root.
        unsafe {
            let visual = self.dcomp.CreateVisual()?;
            let effect = self.dcomp.CreateEffectGroup()?;
            visual.SetEffect(&effect)?;
            self.root.AddVisual(&visual, false, None)?;
            Ok(Layer {
                visual,
                effect,
                surface: None,
                shown: None,
            })
        }
    }

    /// All that changed shows, in the same frame.
    pub fn show(&self) -> Result<()> {
        // SAFETY: Our own device.
        unsafe { self.dcomp.Commit()? };
        Ok(())
    }
}

/// A picture that moves over the desktop.
pub struct Layer {
    visual: IDCompositionVisual,
    effect: IDCompositionEffectGroup,
    surface: Option<(IDCompositionSurface, u32, u32)>,
    /// Its place and how solid it is, to change only what is new.
    shown: Option<((i32, i32), f32)>,
}

/// Where a layer's drawing goes: a larger texture that Windows owns.
pub struct Canvas<'a> {
    pub texture: &'a ID3D11Texture2D,
    pub at: POINT,
    pub size: (u32, u32),
}

impl Canvas<'_> {
    /// The place in the texture that is this layer's.
    pub fn rect(&self) -> RECT {
        RECT {
            left: self.at.x,
            top: self.at.y,
            right: self.at.x + self.size.0 as i32,
            bottom: self.at.y + self.size.1 as i32,
        }
    }

    /// The texture to draw on, wiped where the layer is, and its size.
    pub fn target(&self, gpu: &Gpu) -> Result<(ID3D11RenderTargetView, (u32, u32))> {
        let mut view = None;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: The texture is of the same device; only our part is wiped.
        unsafe {
            gpu.d3d
                .CreateRenderTargetView(self.texture, None, Some(&mut view))?;
            self.texture.GetDesc(&mut desc);
            let view = view.context("no view")?;
            gpu.ctx.cast::<ID3D11DeviceContext1>()?.ClearView(
                &view,
                &[0.0; 4],
                Some(&[self.rect()]),
            );
            Ok((view, (desc.Width, desc.Height)))
        }
    }
}

impl Layer {
    /// Paints it again, `width`×`height`.
    pub fn draw(
        &mut self,
        scene: &Scene,
        (width, height): (u32, u32),
        paint: impl FnOnce(&Canvas) -> Result<()>,
    ) -> Result<()> {
        if self
            .surface
            .as_ref()
            .is_none_or(|(_, w, h)| (*w, *h) != (width, height))
        {
            // SAFETY: Plain creation; the visual keeps its content alive.
            unsafe {
                let surface = scene.dcomp.CreateSurface(
                    width,
                    height,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_ALPHA_MODE_PREMULTIPLIED,
                )?;
                self.visual.SetContent(&surface)?;
                self.surface = Some((surface, width, height));
            }
        }
        let Some((surface, ..)) = &self.surface else {
            bail!("no surface");
        };
        let mut at = POINT::default();
        // SAFETY: Ended below, whatever happens in between.
        let texture: ID3D11Texture2D = unsafe { surface.BeginDraw(None, &mut at)? };
        let painted = paint(&Canvas {
            texture: &texture,
            at,
            size: (width, height),
        });
        drop(texture);
        // SAFETY: Begun above.
        unsafe { surface.EndDraw()? };
        painted
    }

    /// Puts it at a pixel of the window, as solid as `opacity`.
    pub fn place(&mut self, at: (i32, i32), opacity: f32) -> Result<()> {
        if self.shown == Some((at, opacity)) {
            return Ok(());
        }
        // SAFETY: Our own objects.
        unsafe {
            self.visual.SetOffsetX2(at.0 as f32)?;
            self.visual.SetOffsetY2(at.1 as f32)?;
            self.effect.SetOpacity2(opacity)?;
        }
        self.shown = Some((at, opacity));
        Ok(())
    }

    /// Nothing of it shows, and its picture is let go of.
    pub fn clear(&mut self) -> Result<()> {
        if self.surface.take().is_some() {
            // SAFETY: Our own visual.
            unsafe { self.visual.SetContent(None)? };
        }
        Ok(())
    }
}

pub fn compile(source: &str, entry: PCSTR, target: PCSTR) -> Result<Vec<u8>> {
    let (mut code, mut errors): (Option<ID3DBlob>, Option<ID3DBlob>) = (None, None);
    let bytes = |blob: ID3DBlob| {
        // SAFETY: A blob holds as many bytes as it says.
        unsafe {
            std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize())
                .to_vec()
        }
    };
    // SAFETY: The source outlives the call; blobs are owned locals.
    let result = unsafe {
        D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            s!("shader.hlsl"),
            None,
            None,
            entry,
            target,
            0,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let Err(error) = result {
        let why = errors.map(bytes).unwrap_or_default();
        bail!(
            "the shader does not compile: {error}: {}",
            String::from_utf8_lossy(&why)
        );
    }
    Ok(bytes(code.context("no shader")?))
}
