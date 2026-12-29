//! Draws the mascot (`norbanner_mascot`). Each of her pieces, and its white
//! and dark borders, is painted once with Direct2D into a picture larger than
//! it shows; a frame is only those pictures over triangles (`puppet.hlsl`),
//! which costs next to nothing.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    time::Instant,
};

use anyhow::{Context, Result, bail};
use norbanner_mascot::{
    Frame,
    art::{Art, Paint, Path, Piece, Shade, Shape, Step},
    dye::Dyes,
    mesh::{Call, Vertex, border, picture_box},
    rig::Pass,
};
use windows::{
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct2D::{
                Common::{
                    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F,
                    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN,
                    D2D1_FILL_MODE_ALTERNATE, D2D1_FILL_MODE_WINDING, D2D1_GRADIENT_STOP,
                    D2D1_PIXEL_FORMAT,
                },
                *,
            },
            Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
            Direct3D11::*,
            Dxgi::{
                Common::{
                    DXGI_FORMAT, DXGI_FORMAT_A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_FORMAT_R16_UINT, DXGI_FORMAT_R32_FLOAT, DXGI_FORMAT_R32G32_FLOAT,
                    DXGI_SAMPLE_DESC,
                },
                IDXGISurface,
            },
        },
    },
    core::{Interface, s},
};
use windows_numerics::{Matrix3x2, Vector2};

use super::gpu::compile;

const SOURCE: &str = include_str!("puppet.hlsl");
/// Her contour's colour.
const LINE: u32 = 0x261a23;
/// How much larger than shown the pictures are, to stay sharp when bent.
const LARGER: f32 = 1.8;
/// The most pixels a unit of hers has in a picture.
const FINEST: f32 = 3.2;
/// Seconds a picture not in use is kept.
const KEPT: f32 = 40.0;

/// Where she is drawn, in pixels of the target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// How many of them a unit of hers takes.
    pub scale: f32,
    /// Where her origin is.
    pub offset: (f32, f32),
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Where {
    place: [f32; 4],
    look: [f32; 4],
}

struct Picture {
    view: ID3D11ShaderResourceView,
    used: Instant,
    #[cfg(test)]
    bytes: usize,
}

#[derive(Default)]
struct Pictures {
    /// Pixels a unit has in them.
    scale: f32,
    all: HashMap<(usize, Pass), Picture>,
    swept: Option<Instant>,
}

pub struct Pipeline {
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    layout: ID3D11InputLayout,
    place: ID3D11Buffer,
    /// What `Kind` is for the white border, the contour, and herself: whole,
    /// inside a mask and outside one.
    kinds: [ID3D11Buffer; 5],
    sampler: ID3D11SamplerState,
    /// Premultiplied "over", and a rasterizer that obeys a scissor.
    over: ID3D11BlendState,
    scissor: ID3D11RasterizerState,
    /// Her corners and triangles, and how many fit.
    corners: RefCell<Option<(ID3D11Buffer, usize)>>,
    triangles: RefCell<Option<(ID3D11Buffer, usize)>>,
    pictures: RefCell<Pictures>,
    dyes: Cell<Dyes>,
    /// Paints the pictures, apart from the frame being drawn.
    dc: ID2D1DeviceContext,
    round: ID2D1StrokeStyle,
}

fn color(rgb: u32, a: f32) -> D2D1_COLOR_F {
    let part = |shift: u32| ((rgb >> shift) & 0xff) as f32 / 255.0;
    D2D1_COLOR_F {
        r: part(16),
        g: part(8),
        b: part(0),
        a,
    }
}

fn rgb([r, g, b]: [u8; 3]) -> u32 {
    u32::from_be_bytes([0, r, g, b])
}

fn buffer(
    device: &ID3D11Device,
    bytes: usize,
    bind: D3D11_BIND_FLAG,
    with: Option<&[f32]>,
) -> Result<ID3D11Buffer> {
    let mut made = None;
    let fixed = with.is_some();
    let data = with.map(|data| D3D11_SUBRESOURCE_DATA {
        pSysMem: data.as_ptr().cast(),
        ..Default::default()
    });
    // SAFETY: The descriptor and the data, as large as told, outlive the call.
    unsafe {
        device.CreateBuffer(
            &D3D11_BUFFER_DESC {
                ByteWidth: bytes as u32,
                Usage: if fixed {
                    D3D11_USAGE_IMMUTABLE
                } else {
                    D3D11_USAGE_DYNAMIC
                },
                BindFlags: bind.0 as u32,
                CPUAccessFlags: if fixed {
                    0
                } else {
                    D3D11_CPU_ACCESS_WRITE.0 as u32
                },
                ..Default::default()
            },
            data.as_ref().map(std::ptr::from_ref),
            Some(&mut made),
        )?;
    }
    made.context("no buffer")
}

/// Copies `data` into the start of `buffer`.
fn write<T: Copy>(ctx: &ID3D11DeviceContext, buffer: &ID3D11Buffer, data: &[T]) -> Result<()> {
    // SAFETY: Callers make the buffer at least as large as `data`.
    unsafe {
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        ctx.Map(buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), mapped.pData.cast::<T>(), data.len());
        ctx.Unmap(buffer, 0);
    }
    Ok(())
}

impl Pipeline {
    pub fn new(
        device: &ID3D11Device,
        factory: &ID2D1Factory1,
        dc: &ID2D1DeviceContext,
    ) -> Result<Self> {
        let vs_code = compile(SOURCE, s!("vs"), s!("vs_4_0"))?;
        let ps_code = compile(SOURCE, s!("ps"), s!("ps_4_0"))?;
        let element = |name, format: DXGI_FORMAT, at: u32| D3D11_INPUT_ELEMENT_DESC {
            SemanticName: name,
            Format: format,
            AlignedByteOffset: at,
            InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
            ..Default::default()
        };
        let elements = [
            element(s!("AT"), DXGI_FORMAT_R32G32_FLOAT, 0),
            element(s!("UV"), DXGI_FORMAT_R32G32_FLOAT, 8),
            element(s!("MASK"), DXGI_FORMAT_R32G32_FLOAT, 16),
            element(s!("ALPHA"), DXGI_FORMAT_R32_FLOAT, 24),
            element(s!("GROUND"), DXGI_FORMAT_R32_FLOAT, 28),
        ];
        let (mut vs, mut ps, mut layout, mut sampler) = (None, None, None, None);
        let (mut over, mut scissor) = (None, None);
        // SAFETY: Bytecode and descriptors are valid for each call; the
        // context is another of the same device's.
        let (own, round) = unsafe {
            device.CreateVertexShader(&vs_code, None, Some(&mut vs))?;
            device.CreatePixelShader(&ps_code, None, Some(&mut ps))?;
            device.CreateInputLayout(&elements, &vs_code, Some(&mut layout))?;
            device.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    ComparisonFunc: D3D11_COMPARISON_NEVER,
                    // Sharp rather than soft.
                    MipLODBias: -0.4,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                },
                Some(&mut sampler),
            )?;
            let mut blend = D3D11_BLEND_DESC::default();
            blend.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            device.CreateBlendState(&blend, Some(&mut over))?;
            device.CreateRasterizerState(
                &D3D11_RASTERIZER_DESC {
                    FillMode: D3D11_FILL_SOLID,
                    CullMode: D3D11_CULL_NONE,
                    ScissorEnable: true.into(),
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                Some(&mut scissor),
            )?;
            let own = dc
                .GetDevice()?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let round = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES1 {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    ..Default::default()
                },
                None,
            )?;
            (own, round.cast()?)
        };
        let line = color(LINE, 1.0);
        let kind = |tint: [f32; 4], mask: f32| {
            let all = [tint[0], tint[1], tint[2], tint[3], mask, 0.0, 0.0, 0.0];
            buffer(device, 32, D3D11_BIND_CONSTANT_BUFFER, Some(&all))
        };
        Ok(Self {
            vs: vs.context("no vertex shader")?,
            ps: ps.context("no pixel shader")?,
            layout: layout.context("no layout")?,
            place: buffer(device, size_of::<Where>(), D3D11_BIND_CONSTANT_BUFFER, None)?,
            kinds: [
                kind([1.0; 4], 0.0)?,
                kind([line.r, line.g, line.b, 1.0], 0.0)?,
                kind([0.0; 4], 0.0)?,
                kind([0.0; 4], 1.0)?,
                kind([0.0; 4], 2.0)?,
            ],
            sampler: sampler.context("no sampler")?,
            over: over.context("no blending")?,
            scissor: scissor.context("no scissor")?,
            corners: RefCell::new(None),
            triangles: RefCell::new(None),
            pictures: RefCell::default(),
            dyes: Cell::default(),
            dc: own,
            round,
        })
    }

    /// Bytes her pictures take on the graphics card.
    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.pictures.borrow().all.values().map(|p| p.bytes).sum()
    }

    /// Changes her colours: only the pieces that have them are painted again.
    pub fn dye(&self, dyes: Dyes) {
        let before = self.dyes.replace(dyes);
        if before != dyes {
            let art = Art::get();
            (self.pictures.borrow_mut().all).retain(|&(id, pass), _| {
                pass != Pass::Whole || !before.changes(&dyes, &art.pieces[id])
            });
        }
    }

    /// Lets go of every picture (they are painted again when needed).
    pub fn rest(&self) {
        let mut pictures = self.pictures.borrow_mut();
        pictures
            .all
            .retain(|_, p| p.used.elapsed().as_secs_f32() < 1.0);
    }

    /// Draws `frame` over what `rtv` (`size`) has, inside `clip`.
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &self,
        device: &ID3D11Device,
        ctx: &ID3D11DeviceContext,
        rtv: &ID3D11RenderTargetView,
        size: (u32, u32),
        frame: &Frame,
        place: Place,
        clip: RECT,
        opacity: f32,
    ) -> Result<()> {
        if frame.calls.is_empty() || place.scale <= 0.0 {
            return Ok(());
        }
        let views = self.views(device, ctx, frame, place.scale)?;
        let room = |kept: &RefCell<Option<(ID3D11Buffer, usize)>>, bytes: usize, bind| {
            let mut kept = kept.borrow_mut();
            if kept.as_ref().is_none_or(|(_, most)| *most < bytes) {
                let most = bytes + bytes / 2;
                *kept = Some((buffer(device, most.next_multiple_of(4), bind, None)?, most));
            }
            kept.as_ref()
                .map(|(buffer, _)| buffer.clone())
                .context("no buffer")
        };
        let corners = room(
            &self.corners,
            size_of_val(frame.vertices.as_slice()),
            D3D11_BIND_VERTEX_BUFFER,
        )?;
        let triangles = room(
            &self.triangles,
            size_of_val(frame.indices.as_slice()),
            D3D11_BIND_INDEX_BUFFER,
        )?;
        write(ctx, &corners, &frame.vertices)?;
        write(ctx, &triangles, &frame.indices)?;
        let (w, h) = (size.0 as f32, size.1 as f32);
        let s = place.scale;
        let at = Where {
            place: [
                2.0 * s / w,
                -2.0 * s / h,
                2.0 * place.offset.0 / w - 1.0,
                1.0 - 2.0 * place.offset.1 / h,
            ],
            look: [s, opacity, clip.left as f32, clip.right as f32],
        };
        write(ctx, &self.place, &[at])?;
        // SAFETY: Everything bound belongs to this device; the indices are
        // the frame's own, within its corners.
        unsafe {
            ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: w,
                Height: h,
                MaxDepth: 1.0,
                ..Default::default()
            }]));
            ctx.IASetInputLayout(&self.layout);
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.IASetVertexBuffers(
                0,
                1,
                Some(&Some(corners)),
                Some(&(size_of::<Vertex>() as u32)),
                Some(&0),
            );
            ctx.IASetIndexBuffer(&triangles, DXGI_FORMAT_R16_UINT, 0);
            ctx.VSSetShader(&self.vs, None);
            ctx.PSSetShader(&self.ps, None);
            ctx.VSSetConstantBuffers(0, Some(&[Some(self.place.clone())]));
            ctx.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            ctx.OMSetBlendState(&self.over, None, u32::MAX);
            ctx.RSSetState(&self.scissor);
            ctx.RSSetScissorRects(Some(&[clip]));
            let mut last = usize::MAX;
            for (call, (picture, mask)) in frame.calls.iter().zip(&views) {
                let kind = kind_of(call);
                if kind != last {
                    ctx.PSSetConstantBuffers(1, Some(&[Some(self.kinds[kind].clone())]));
                    last = kind;
                }
                ctx.PSSetShaderResources(0, Some(&[Some(picture.clone()), mask.clone()]));
                ctx.DrawIndexed(call.count, call.first, 0);
            }
            ctx.OMSetBlendState(None, None, u32::MAX);
            ctx.RSSetState(None);
            ctx.IASetInputLayout(None);
            ctx.PSSetShaderResources(0, Some(&[None, None]));
            ctx.OMSetRenderTargets(None, None);
        }
        Ok(())
    }

    /// The pictures each call needs, painting those that are missing.
    #[allow(clippy::type_complexity)]
    fn views(
        &self,
        device: &ID3D11Device,
        ctx: &ID3D11DeviceContext,
        frame: &Frame,
        shown: f32,
    ) -> Result<Vec<(ID3D11ShaderResourceView, Option<ID3D11ShaderResourceView>)>> {
        let mut pictures = self.pictures.borrow_mut();
        let now = Instant::now();
        let wanted = (shown * LARGER).clamp(0.2, FINEST);
        // Painted again only when her size changes by much.
        if !(0.8..=1.25).contains(&(pictures.scale / wanted)) {
            pictures.all.clear();
            pictures.scale = wanted;
        }
        if pictures
            .swept
            .is_none_or(|at| (now - at).as_secs_f32() > 10.0)
        {
            pictures.swept = Some(now);
            pictures
                .all
                .retain(|_, p| (now - p.used).as_secs_f32() < KEPT);
        }
        let scale = pictures.scale;
        let mut find = |piece: usize, pass: Pass| -> Result<ID3D11ShaderResourceView> {
            if let Some(kept) = pictures.all.get_mut(&(piece, pass)) {
                kept.used = now;
                return Ok(kept.view.clone());
            }
            let (view, _bytes) =
                self.picture(device, ctx, &Art::get().pieces[piece], pass, scale)?;
            let made = Picture {
                view: view.clone(),
                used: now,
                #[cfg(test)]
                bytes: _bytes,
            };
            pictures.all.insert((piece, pass), made);
            Ok(view)
        };
        frame
            .calls
            .iter()
            .map(|call| {
                let picture = find(call.piece, call.pass)?;
                let mask = call
                    .mask
                    .map(|(piece, _)| find(piece, Pass::Whole))
                    .transpose()?;
                Ok((picture, mask))
            })
            .collect()
    }

    /// Paints one piece, or one of its borders, and its smaller copies.
    fn picture(
        &self,
        device: &ID3D11Device,
        ctx: &ID3D11DeviceContext,
        piece: &Piece,
        pass: Pass,
        scale: f32,
    ) -> Result<(ID3D11ShaderResourceView, usize)> {
        let [l, t, w, h] = picture_box(piece, pass).map(|v| v as f32);
        let side = |v: f32| ((v * scale).ceil() as u32).clamp(1, 4096);
        let (width, height) = (side(w), side(h));
        // The borders are one colour: how solid they are is enough.
        let (format, depth) = if pass == Pass::Whole {
            (DXGI_FORMAT_B8G8R8A8_UNORM, 4)
        } else {
            (DXGI_FORMAT_A8_UNORM, 1)
        };
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
            ..Default::default()
        };
        let (mut flat, mut mipped, mut view) = (None, None, None);
        // SAFETY: The descriptors are valid; both textures are this device's,
        // of the same size and format.
        unsafe {
            device.CreateTexture2D(&desc, None, Some(&mut flat))?;
            let flat = flat.context("no texture")?;
            let target = self.dc.CreateBitmapFromDxgiSurface(
                &flat.cast::<IDXGISurface>()?,
                Some(&D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    ..Default::default()
                }),
            )?;
            self.dc.SetTarget(&target);
            self.dc.BeginDraw();
            self.dc.Clear(None);
            // The box fills the picture exactly, as its corners expect.
            self.dc.SetTransform(
                &(Matrix3x2::translation(-l, -t)
                    * Matrix3x2::scale(width as f32 / w, height as f32 / h)),
            );
            let painted = Brushes {
                dc: &self.dc,
                round: &self.round,
                dyes: self.dyes.get(),
            }
            .piece(piece, pass);
            let ended = self.dc.EndDraw(None, None);
            self.dc.SetTarget(None);
            painted?;
            ended?;
            let desc = D3D11_TEXTURE2D_DESC {
                MipLevels: 0,
                MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
                ..desc
            };
            device.CreateTexture2D(&desc, None, Some(&mut mipped))?;
            let mipped = mipped.context("no texture")?;
            ctx.CopySubresourceRegion(&mipped, 0, 0, 0, 0, &flat, 0, None);
            device.CreateShaderResourceView(&mipped, None, Some(&mut view))?;
            let view = view.context("no view")?;
            ctx.GenerateMips(&view);
            Ok((view, (width * height * depth) as usize * 4 / 3))
        }
    }
}

fn kind_of(call: &Call) -> usize {
    match (call.pass, call.mask) {
        (Pass::White, _) => 0,
        (Pass::Dark, _) => 1,
        (Pass::Whole, None) => 2,
        (Pass::Whole, Some((_, false))) => 3,
        (Pass::Whole, Some((_, true))) => 4,
    }
}

/// Paints curves with Direct2D.
struct Brushes<'a> {
    dc: &'a ID2D1DeviceContext,
    round: &'a ID2D1StrokeStyle,
    dyes: Dyes,
}

impl Brushes<'_> {
    fn piece(&self, piece: &Piece, pass: Pass) -> Result<()> {
        if let Some(cut) = &piece.cut {
            self.push(cut)?;
        }
        if pass == Pass::Whole {
            self.whole(piece)?;
        } else {
            self.border(piece, border(piece, pass) as f32)?;
        }
        if piece.cut.is_some() {
            // SAFETY: Pushed above.
            unsafe { self.dc.PopLayer() };
        }
        Ok(())
    }

    /// The border is all her shapes made thicker by a line around them.
    fn border(&self, piece: &Piece, width: f32) -> Result<()> {
        let brush = self.solid(0xff_ffff, 1.0)?;
        for item in piece.items.iter().filter(|i| i.clip.is_none()) {
            let (path, solid, width) = match &item.shape {
                Shape::Glow { .. } => continue,
                Shape::Fill { path, .. } => (path, true, width - 3.0),
                Shape::Stroke { path, .. } => (path, path.last() == Some(&Step::Close), width),
            };
            let shape = self.geometry(path, false)?;
            // SAFETY: Drawing between BeginDraw and EndDraw.
            unsafe {
                if solid {
                    self.dc.FillGeometry(&shape, &brush, None);
                }
                self.dc.DrawGeometry(&shape, &brush, width, self.round);
            }
        }
        Ok(())
    }

    fn whole(&self, piece: &Piece) -> Result<()> {
        let mut inside = None;
        let dyed = |c: [u8; 3]| rgb(self.dyes.color(&piece.name, c));
        for item in &piece.items {
            if item.clip != inside {
                if inside.is_some() {
                    // SAFETY: Pushed below.
                    unsafe { self.dc.PopLayer() };
                }
                inside = item.clip;
                if let Some(clip) = inside.and_then(|c| piece.clips.get(c)) {
                    self.push(clip)?;
                }
            }
            let opacity = item.opacity as f32;
            // SAFETY: Drawing between BeginDraw and EndDraw, with resources
            // of this context's device.
            unsafe {
                match &item.shape {
                    Shape::Fill {
                        path,
                        paint,
                        even_odd,
                    } => {
                        let shape = self.geometry(path, *even_odd)?;
                        let brush = match paint {
                            Paint::Rgb(c) => self.solid(dyed(*c), opacity)?,
                            Paint::Shade(shade) => self.shade(*shade, opacity)?,
                        };
                        self.dc.FillGeometry(&shape, &brush, None);
                    }
                    Shape::Stroke {
                        path,
                        color,
                        width,
                        dash,
                    } => {
                        let shape = self.geometry(path, false)?;
                        let brush = self.solid(dyed(*color), opacity)?;
                        let style = if dash.is_empty() {
                            self.round.clone()
                        } else {
                            self.dashed(dash, *width)?
                        };
                        self.dc.DrawGeometry(&shape, &brush, *width as f32, &style);
                    }
                    Shape::Glow { at, rx, ry, glow } => {
                        let stops: Vec<_> = glow
                            .stops()
                            .into_iter()
                            .map(|(position, c, a)| D2D1_GRADIENT_STOP {
                                position,
                                color: color(dyed(c), a),
                            })
                            .collect();
                        let brush = self.dc.CreateRadialGradientBrush(
                            &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                                center: point(*at),
                                radiusX: *rx as f32,
                                radiusY: *ry as f32,
                                ..Default::default()
                            },
                            None,
                            &self.ramp(&stops)?,
                        )?;
                        brush.SetOpacity(opacity);
                        self.dc.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: point(*at),
                                radiusX: *rx as f32,
                                radiusY: *ry as f32,
                            },
                            &brush,
                        );
                    }
                }
            }
        }
        if inside.is_some() {
            // SAFETY: The last one pushed above.
            unsafe { self.dc.PopLayer() };
        }
        Ok(())
    }

    fn ramp(&self, stops: &[D2D1_GRADIENT_STOP]) -> Result<ID2D1GradientStopCollection> {
        // SAFETY: The stops outlive the call.
        Ok(unsafe {
            ID2D1RenderTarget::from(self.dc.clone()).CreateGradientStopCollection(
                stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )
        }?)
    }

    fn solid(&self, rgb: u32, opacity: f32) -> Result<ID2D1Brush> {
        // SAFETY: Plain creation on this context.
        Ok(unsafe { self.dc.CreateSolidColorBrush(&color(rgb, opacity), None) }?.into())
    }

    fn shade(&self, shade: Shade, opacity: f32) -> Result<ID2D1Brush> {
        let (top, bottom, _) = shade.stops();
        let stops: Vec<_> = (self.dyes.shade(shade))
            .into_iter()
            .map(|(position, c)| D2D1_GRADIENT_STOP {
                position,
                color: color(rgb(c), 1.0),
            })
            .collect();
        // SAFETY: As above.
        unsafe {
            let brush = self.dc.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: point([0.0, top]),
                    endPoint: point([0.0, bottom]),
                },
                None,
                &self.ramp(&stops)?,
            )?;
            brush.SetOpacity(opacity);
            Ok(brush.into())
        }
    }

    /// A dashed line; Direct2D counts its dashes in widths.
    fn dashed(&self, dash: &[f64], width: f64) -> Result<ID2D1StrokeStyle> {
        let dashes: Vec<f32> = dash.iter().map(|d| (d / width) as f32).collect();
        // SAFETY: The dashes outlive the call.
        unsafe {
            let factory: ID2D1Factory1 = self.dc.GetFactory()?.cast()?;
            let style = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES1 {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    dashStyle: D2D1_DASH_STYLE_CUSTOM,
                    ..Default::default()
                },
                Some(&dashes),
            )?;
            Ok(style.cast()?)
        }
    }

    /// Draws only inside `path` until `PopLayer`.
    fn push(&self, path: &Path) -> Result<()> {
        let shape = self.geometry(path, false)?;
        let everywhere = D2D_RECT_F {
            left: -1.0e6,
            top: -1.0e6,
            right: 1.0e6,
            bottom: 1.0e6,
        };
        let layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: everywhere,
            geometricMask: std::mem::ManuallyDrop::new(Some(shape.cast()?)),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            ..Default::default()
        };
        // SAFETY: Popped by the callers; the mask is held by the context, and
        // our own hold on it is let go right after.
        unsafe {
            self.dc.PushLayer(&layer, None);
            let _ = std::mem::ManuallyDrop::into_inner(layer.geometricMask);
        }
        Ok(())
    }

    fn geometry(&self, path: &Path, even_odd: bool) -> Result<ID2D1Geometry> {
        // SAFETY: The sink is closed before the geometry is used; figures
        // begin and end in turn.
        unsafe {
            let factory: ID2D1Factory = self.dc.GetFactory()?;
            let shape = factory.CreatePathGeometry()?;
            let sink = shape.Open()?;
            sink.SetFillMode(if even_odd {
                D2D1_FILL_MODE_ALTERNATE
            } else {
                D2D1_FILL_MODE_WINDING
            });
            let mut open = false;
            for step in path {
                if !open && !matches!(step, Step::Move(_) | Step::Close) {
                    bail!("a path starts nowhere");
                }
                match *step {
                    Step::Move(p) => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                        sink.BeginFigure(point(p), D2D1_FIGURE_BEGIN_FILLED);
                        open = true;
                    }
                    Step::Line(p) => sink.AddLine(point(p)),
                    Step::Quad([a, b]) => sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                        point1: point(a),
                        point2: point(b),
                    }),
                    Step::Cubic([a, b, c]) => sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: point(a),
                        point2: point(b),
                        point3: point(c),
                    }),
                    Step::Close => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        }
                        open = false;
                    }
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close()?;
            Ok(shape.cast()?)
        }
    }
}

fn point([x, y]: [f64; 2]) -> Vector2 {
    Vector2 {
        X: x as f32,
        Y: y as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mistake in the shader must show here, not as nobody there.
    #[test]
    fn the_shader_compiles() -> Result<()> {
        compile(SOURCE, s!("vs"), s!("vs_4_0"))?;
        compile(SOURCE, s!("ps"), s!("ps_4_0"))?;
        assert_eq!(size_of::<Vertex>(), 32);
        assert_eq!(size_of::<Where>(), 32);
        Ok(())
    }
}
