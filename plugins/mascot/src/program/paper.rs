//! Draws words and simple shapes on a layer, with Norbanner's own letter
//! (Rubik) and icons (Material Symbols Rounded).

use anyhow::{Context, Result};
use windows::{
    Win32::Graphics::{
        Direct2D::{
            Common::{
                D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
                D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
            },
            *,
        },
        DirectWrite::*,
        Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, IDXGISurface},
    },
    core::{HSTRING, Interface, w},
};
use windows_numerics::{Matrix3x2, Vector2};

use super::{
    gpu::{Canvas, Gpu},
    theme::{Ink, faded},
};

static RUBIK: &[u8] = include_bytes!("../../art/fonts/Rubik.ttf");
static SYMBOLS: &[u8] = include_bytes!("../../art/fonts/icons.ttf");
const ICONS: &str = "Material Symbols Rounded";

const fn tag(name: &[u8; 4]) -> DWRITE_FONT_AXIS_TAG {
    DWRITE_FONT_AXIS_TAG(u32::from_le_bytes(*name))
}

/// The fonts inside the program.
pub struct Fonts {
    ours: Option<IDWriteFontCollection2>,
    _loader: Option<IDWriteInMemoryFontFileLoader>,
}

impl Fonts {
    /// Without them, words are in Segoe UI.
    pub fn load(factory: &IDWriteFactory6) -> Self {
        let (ours, loader) = Self::try_load(factory)
            .inspect_err(|error| super::log(&format!("her letter cannot be read: {error}")))
            .ok()
            .unzip();
        Self {
            ours,
            _loader: loader,
        }
    }

    fn try_load(
        factory: &IDWriteFactory6,
    ) -> windows::core::Result<(IDWriteFontCollection2, IDWriteInMemoryFontFileLoader)> {
        // SAFETY: The data lives as long as the program.
        unsafe {
            let loader = factory.CreateInMemoryFontFileLoader()?;
            factory.RegisterFontFileLoader(&loader)?;
            let builder: IDWriteFontSetBuilder1 = factory.CreateFontSetBuilder()?.cast()?;
            for data in [RUBIK, SYMBOLS] {
                builder.AddFontFile(&loader.CreateInMemoryFontFileReference(
                    factory,
                    data.as_ptr().cast(),
                    data.len() as u32,
                    None,
                )?)?;
            }
            let set = builder.CreateFontSet()?;
            let ours = factory
                .CreateFontCollectionFromFontSet(&set, DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC)?;
            Ok((ours, loader))
        }
    }
}

/// How some words are written.
#[derive(Clone, Copy)]
pub struct Style<'a> {
    pub font: &'a str,
    pub size: f32,
    pub weight: f32,
    pub center: bool,
    /// Goes on in another line instead of being cut.
    pub wrap: bool,
}

/// Words ready to be drawn, in a box of `width`×`height`.
pub fn write(
    gpu: &Gpu,
    text: &str,
    style: Style,
    (width, height): (f32, f32),
) -> Result<IDWriteTextLayout> {
    let icon = style.font == ICONS;
    let axes = [DWRITE_FONT_AXIS_VALUE {
        axisTag: if icon { tag(b"FILL") } else { tag(b"wght") },
        value: if icon { 1.0 } else { style.weight },
    }];
    let wide: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: Plain DirectWrite calls; the text and the names outlive them.
    unsafe {
        let own = if icon || style.font == "Rubik" {
            gpu.fonts.ours.as_ref()
        } else {
            None
        };
        let name = match own {
            None if icon || style.font == "Rubik" => "Segoe UI",
            _ => style.font,
        };
        let own: Option<IDWriteFontCollection> = own.map(Interface::cast).transpose()?;
        let format = gpu.dwrite.CreateTextFormat(
            &HSTRING::from(name),
            own.as_ref(),
            &axes,
            style.size,
            w!(""),
        )?;
        let layout = gpu.dwrite.CreateTextLayout(&wide, &format, width, height)?;
        if style.center {
            layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        }
        if !style.wrap {
            layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            layout.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                },
                &gpu.dwrite.CreateEllipsisTrimmingSign(&format)?,
            )?;
        }
        Ok(layout)
    }
}

/// How wide a line of words is.
pub fn width(gpu: &Gpu, text: &str, style: Style) -> Result<f32> {
    let layout = write(gpu, text, style, (4000.0, 100.0))?;
    let mut size = DWRITE_TEXT_METRICS::default();
    // SAFETY: Out-pointer to a local.
    unsafe { layout.GetMetrics(&mut size)? };
    Ok(size.width)
}

/// Left, top, width, height, in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn center(self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// Larger by `more` on every side.
    pub fn grown(self, more: f32) -> Self {
        Self::new(
            self.x - more,
            self.y - more,
            self.w + 2.0 * more,
            self.h + 2.0 * more,
        )
    }

    pub fn holds(self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    fn d2d(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.right(),
            bottom: self.bottom(),
        }
    }

    fn rounded(self, radius: f32) -> D2D1_ROUNDED_RECT {
        let radius = radius.min(self.w / 2.0).min(self.h / 2.0).max(0.0);
        D2D1_ROUNDED_RECT {
            rect: self.d2d(),
            radiusX: radius,
            radiusY: radius,
        }
    }
}

fn color([r, g, b, a]: Ink) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}

/// A layer being drawn on.
pub struct Paper<'a> {
    pub gpu: &'a Gpu,
}

impl Paper<'_> {
    /// Wipes the layer and draws on it, `scale` pixels to a logical one.
    pub fn draw(
        gpu: &Gpu,
        canvas: &Canvas,
        scale: f32,
        paint: impl FnOnce(&Paper) -> Result<()>,
    ) -> Result<()> {
        canvas.target(gpu)?;
        // SAFETY: Resources of this device; what is drawn stays in the
        // layer's own part, which the clip keeps.
        unsafe {
            let dc = &gpu.dc;
            let target = dc.CreateBitmapFromDxgiSurface(
                &canvas.texture.cast::<IDXGISurface>()?,
                Some(&D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: PIXELS,
                    dpiX: 96.0,
                    dpiY: 96.0,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    ..Default::default()
                }),
            )?;
            dc.SetTarget(&target);
            dc.BeginDraw();
            dc.SetTransform(&Matrix3x2::identity());
            let part = canvas.rect();
            dc.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: part.left as f32,
                    top: part.top as f32,
                    right: part.right as f32,
                    bottom: part.bottom as f32,
                },
                D2D1_ANTIALIAS_MODE_ALIASED,
            );
            dc.SetTransform(
                &(Matrix3x2::scale(scale, scale)
                    * Matrix3x2::translation(canvas.at.x as f32, canvas.at.y as f32)),
            );
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let drawn = paint(&Paper { gpu });
            dc.PopAxisAlignedClip();
            let ended = dc.EndDraw(None, None);
            dc.SetTarget(None);
            drawn?;
            ended?;
        }
        Ok(())
    }

    pub fn brush(&self, ink: Ink) -> Result<ID2D1SolidColorBrush> {
        // SAFETY: Plain creation on this device.
        Ok(unsafe { self.gpu.dc.CreateSolidColorBrush(&color(ink), None) }?)
    }

    pub fn rect(&self, r: Rect, radius: f32, ink: Ink) -> Result<()> {
        let brush = self.brush(ink)?;
        // SAFETY: Between BeginDraw and EndDraw, here and below.
        unsafe { (self.gpu.dc).FillRoundedRectangle(&r.rounded(radius), &brush) };
        Ok(())
    }

    pub fn outline(&self, r: Rect, radius: f32, width: f32, ink: Ink) -> Result<()> {
        let brush = self.brush(ink)?;
        let r = r.grown(-width / 2.0).rounded(radius - width / 2.0);
        // SAFETY: As above.
        unsafe { (self.gpu.dc).DrawRoundedRectangle(&r, &brush, width, None) };
        Ok(())
    }

    /// From `from` to `to`: down, or to the right.
    pub fn gradient(&self, r: Rect, radius: f32, (from, to): (Ink, Ink), down: bool) -> Result<()> {
        let stop = |position, ink| D2D1_GRADIENT_STOP {
            position,
            color: color(ink),
        };
        let end = if down {
            Vector2 {
                X: r.x,
                Y: r.bottom(),
            }
        } else {
            Vector2 {
                X: r.right(),
                Y: r.y,
            }
        };
        // SAFETY: As above.
        unsafe {
            let dc = &self.gpu.dc;
            let stops = ID2D1RenderTarget::from(dc.clone()).CreateGradientStopCollection(
                &[stop(0.0, from), stop(1.0, to)],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let brush = dc.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { X: r.x, Y: r.y },
                    endPoint: end,
                },
                None,
                &stops,
            )?;
            dc.FillRoundedRectangle(&r.rounded(radius), &brush);
        }
        Ok(())
    }

    /// A soft shadow around it, as Norbanner's.
    pub fn glow(&self, r: Rect, radius: f32, ink: Ink, spread: f32) -> Result<()> {
        const STEPS: u8 = 7;
        for i in (1..=STEPS).rev() {
            let k = f32::from(i) / f32::from(STEPS);
            let grow = spread * k;
            let alpha = ink[3] * (1.0 - k).powi(2) * 0.35;
            self.rect(r.grown(grow), radius + grow, faded(ink, alpha))?;
        }
        Ok(())
    }

    pub fn circle(&self, (x, y): (f32, f32), radius: f32, ink: Ink) -> Result<()> {
        self.rect(
            Rect::new(x - radius, y - radius, 2.0 * radius, 2.0 * radius),
            radius,
            ink,
        )
    }

    /// Words, in the middle of the height of `r`.
    pub fn text(&self, text: &str, r: Rect, style: Style, ink: Ink) -> Result<()> {
        let layout = write(self.gpu, text, style, (r.w, r.h))?;
        let brush = self.brush(ink)?;
        // SAFETY: As above.
        unsafe {
            if !style.wrap {
                layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            }
            self.gpu.dc.DrawTextLayout(
                Vector2 { X: r.x, Y: r.y },
                &layout,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
        Ok(())
    }

    pub fn icon(&self, glyph: char, (x, y): (f32, f32), size: f32, ink: Ink) -> Result<()> {
        let style = Style {
            font: ICONS,
            size,
            weight: 500.0,
            center: true,
            wrap: false,
        };
        let half = size * 0.75;
        let r = Rect::new(x - half, y - half, 2.0 * half, 2.0 * half);
        self.text(glyph.encode_utf8(&mut [0; 4]), r, style, ink)
    }

    /// A square picture, blue first and premultiplied, cut as a circle.
    pub fn round_picture(&self, pixels: &[[u8; 4]], side: u32, r: Rect) -> Result<()> {
        (pixels.len() >= (side * side) as usize)
            .then_some(())
            .context("the picture is not whole")?;
        // SAFETY: The pixels are as many as told and outlive the call.
        unsafe {
            let dc = &self.gpu.dc;
            let picture = dc.CreateBitmap(
                D2D_SIZE_U {
                    width: side,
                    height: side,
                },
                Some(pixels.as_ptr().cast()),
                side * 4,
                &D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: PIXELS,
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                },
            )?;
            let brush = dc.CreateBitmapBrush(&picture, None, None)?;
            let scale = r.w / side as f32;
            brush
                .SetTransform(&(Matrix3x2::scale(scale, scale) * Matrix3x2::translation(r.x, r.y)));
            dc.FillRoundedRectangle(&r.rounded(r.w / 2.0), &brush);
        }
        Ok(())
    }
}

const PIXELS: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT {
    format: DXGI_FORMAT_B8G8R8A8_UNORM,
    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
};
