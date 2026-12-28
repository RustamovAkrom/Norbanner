//! Direct2D drawing in logical pixels, with the caches that make it cheap
//! to redraw a whole screen every animation frame.

use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
};

use norbanner_core::geom::Rect;
use norbanner_shell::icons::IconImage;
use norbanner_theme::Color;
use windows::{
    Win32::Graphics::{
        Direct2D::{
            CLSID_D2D1GaussianBlur,
            Common::{
                D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
                D2D1_COMPOSITE_MODE_SOURCE_OVER, D2D1_FIGURE_BEGIN_FILLED,
                D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN,
                D2D1_PIXEL_FORMAT,
            },
            D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE,
            D2D1_ARC_SIZE_SMALL, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET,
            D2D1_BITMAP_PROPERTIES1, D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_CUSTOM,
            D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_CLIP,
            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ELLIPSE,
            D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
            D2D1_INTERPOLATION_MODE_LINEAR, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
            D2D1_LINE_JOIN_ROUND, D2D1_PROPERTY_TYPE_FLOAT, D2D1_ROUNDED_RECT,
            D2D1_STROKE_STYLE_PROPERTIES1, D2D1_SWEEP_DIRECTION_CLOCKWISE, ID2D1Bitmap1,
            ID2D1BitmapBrush1, ID2D1DeviceContext, ID2D1Effect, ID2D1Geometry,
            ID2D1GradientStopCollection1, ID2D1Image, ID2D1PathGeometry1, ID2D1SolidColorBrush,
            ID2D1StrokeStyle,
        },
        DirectWrite::{
            DWRITE_FONT_AXIS_VALUE, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_METRICS, DWRITE_TRIMMING,
            DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
            DWRITE_WORD_WRAPPING_WRAP, IDWriteTextFormat, IDWriteTextLayout,
        },
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
    },
    core::Interface,
};
use windows_numerics::{Matrix3x2, Vector2};

use windows::Win32::Graphics::Direct2D::{
    Common::D2D1_GRADIENT_STOP, D2D1_BUFFER_PRECISION_8BPC_UNORM,
    D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED, D2D1_COLOR_SPACE_SRGB, D2D1_EXTEND_MODE_CLAMP,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, ID2D1Brush,
    ID2D1LinearGradientBrush,
};

use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1ArithmeticComposite, CLSID_D2D1ColorMatrix,
    D2D1_ARITHMETICCOMPOSITE_PROP_COEFFICIENTS, D2D1_COLORMANAGEMENT_ALPHA_MODE_STRAIGHT,
    D2D1_COLORMATRIX_PROP_ALPHA_MODE, D2D1_COLORMATRIX_PROP_COLOR_MATRIX, D2D1_PROPERTY_TYPE,
    D2D1_PROPERTY_TYPE_ENUM, D2D1_PROPERTY_TYPE_MATRIX_5X4, D2D1_PROPERTY_TYPE_VECTOR4,
};

use super::{BlobScene, Gpu, Liquid, fonts};
use norbanner_core::sdf::{Blob, Scene};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::{ID3D11RenderTargetView, ID3D11Texture2D};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Start,
    Center,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub weight: f32,
    pub mono: bool,
    /// A font from `norbanner_config::WIDGET_FONTS` (its index + 1); 0 is
    /// the theme's.
    pub face: u8,
    pub align: Align,
    pub wrap: bool,
}

impl TextStyle {
    #[must_use]
    pub const fn new(size: f32) -> Self {
        Self {
            size,
            weight: 400.0,
            mono: false,
            face: 0,
            align: Align::Start,
            wrap: false,
        }
    }

    #[must_use]
    pub const fn weight(mut self, weight: f32) -> Self {
        self.weight = weight;
        self
    }

    #[must_use]
    pub const fn center(mut self) -> Self {
        self.align = Align::Center;
        self
    }

    /// Wraps onto as many lines as the rect holds, from the top, the last
    /// one trimmed with an ellipsis.
    #[must_use]
    pub const fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }

    /// In the font named `name` (one of `faces()`); the theme's
    /// otherwise.
    #[must_use]
    pub fn face(mut self, name: &str) -> Self {
        self.face = if name.is_empty() {
            0
        } else {
            faces()
                .iter()
                .position(|f| f == name)
                .map_or(0, |i| (i + 1).min(255) as u8)
        };
        self
    }

    #[must_use]
    pub const fn mono(mut self) -> Self {
        self.mono = true;
        self
    }
}

/// Fonts widgets can use: Windows' own picks (`WIDGET_FONTS`), then the
/// ones the user installed, read again at most every half minute.
pub fn faces() -> Vec<String> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static LIST: Mutex<Option<(Instant, Vec<String>)>> = Mutex::new(None);
    let Ok(mut list) = LIST.lock() else {
        return norbanner_config::WIDGET_FONTS
            .iter()
            .map(|f| (*f).to_string())
            .collect();
    };
    if let Some((at, names)) = list.as_ref()
        && at.elapsed() < Duration::from_secs(30)
    {
        return names.clone();
    }
    let mut names: Vec<String> = norbanner_config::WIDGET_FONTS
        .iter()
        .map(|f| (*f).to_string())
        .collect();
    for name in norbanner_shell::user_fonts::installed() {
        if !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            names.push(name);
        }
    }
    *list = Some((Instant::now(), names.clone()));
    names
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Family {
    Sans,
    Mono,
    Icon,
    /// A font of `WIDGET_FONTS`, by index + 1.
    Face(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct FormatKey {
    family: Family,
    /// Tenths of a DIP.
    size: u32,
    weight: u16,
    /// Percent.
    fill: u8,
}

/// A drawing being made apart.
pub struct Layer {
    bitmap: ID2D1Bitmap1,
    previous: ID2D1Image,
    tilted: bool,
    opacity: f32,
}

/// Sets a property of `effect` made of numbers.
unsafe fn set_floats(
    effect: &ID2D1Effect,
    index: u32,
    kind: D2D1_PROPERTY_TYPE,
    values: &[f32],
) -> windows::core::Result<()> {
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_ne_bytes()).collect();
    // SAFETY: The caller names a property of this kind.
    unsafe { effect.SetValue(index, kind, &bytes) }
}

/// Two small pictures and their own context: drawing in them leaves the
/// frame's target, clips and transforms alone.
struct Glow {
    size: (u32, u32),
    dc: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    blur: ID2D1Effect,
    sharp: ID2D1Bitmap1,
    blurred: ID2D1Bitmap1,
}

impl Glow {
    fn new(frame: &ID2D1DeviceContext, size: (u32, u32)) -> windows::core::Result<Self> {
        // SAFETY: Everything is made on the frame's own device.
        unsafe {
            let dc = frame
                .GetDevice()?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let picture = || {
                dc.CreateBitmap(
                    D2D_SIZE_U {
                        width: size.0,
                        height: size.1,
                    },
                    None,
                    0,
                    &D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: 96.0,
                        dpiY: 96.0,
                        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                        ..Default::default()
                    },
                )
            };
            let (sharp, blurred) = (picture()?, picture()?);
            let blur = dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            blur.SetInput(0, &sharp, true);
            let brush = dc.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            Ok(Self {
                size,
                dc,
                brush,
                blur,
                sharp,
                blurred,
            })
        }
    }

    fn fill(
        &self,
        path: &ID2D1PathGeometry1,
        style: Option<&ID2D1StrokeStyle>,
        place: Matrix3x2,
        width: f32,
        c: Color,
        spread: f32,
    ) -> windows::core::Result<()> {
        // SAFETY: A drawing of its own, from BeginDraw to EndDraw.
        unsafe {
            self.brush.SetColor(&color(c));
            self.blur.SetValue(
                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &spread.to_ne_bytes(),
            )?;
            self.dc.SetTarget(&self.sharp);
            self.dc.BeginDraw();
            self.dc.Clear(Some(&D2D1_COLOR_F::default()));
            self.dc.SetTransform(&place);
            self.dc.DrawGeometry(path, &self.brush, width, style);
            self.dc.SetTransform(&Matrix3x2::identity());
            self.dc.SetTarget(&self.blurred);
            self.dc.Clear(Some(&D2D1_COLOR_F::default()));
            self.dc.DrawImage(
                &self.blur.GetOutput()?,
                None,
                None,
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
            let done = self.dc.EndDraw(None, None);
            self.dc.SetTarget(None);
            done
        }
    }
}

/// Caches kept across frames.
pub struct Cache {
    /// The light around neon lines, and the frame each was last used in.
    glows: Vec<(Glow, u64)>,
    /// The effects that put a drawing in the wallpaper's light.
    lights: Option<(ID2D1Effect, ID2D1Effect)>,
    pub sans: String,
    pub mono: String,
    formats: HashMap<FormatKey, IDWriteTextFormat>,
    /// Texts laid out (the costly part of drawing them), and the frame
    /// each was last used in: what moves redraws the same words many times
    /// a second.
    layouts: HashMap<u64, (IDWriteTextLayout, u64)>,
    /// The outlines of hollow letters, the same way.
    outlines: HashMap<u64, (Vec<ID2D1Geometry>, u64)>,
    /// Pictures of things drawn once and shown as they are for a while
    /// (the lyrics' lines out of focus), the same way.
    kept: HashMap<u64, (ID2D1Bitmap1, u64)>,
    /// Pictures uploaded to the GPU, with their size in bytes.
    images: HashMap<u64, (ID2D1Bitmap1, usize)>,
    /// The order they were uploaded in, oldest first, to let the oldest go
    /// once they take more than `IMAGE_BUDGET`.
    image_order: VecDeque<u64>,
    image_bytes: usize,
    /// Offscreen pictures tilted widgets were drawn into, kept for the
    /// next frames (making one each frame for each widget made editing
    /// stutter): their size and the frame they were last used in.
    tilt_pool: Vec<(u32, u32, u64, ID2D1Bitmap1)>,
    /// Counts frames, so a picture isn't reused within the frame that
    /// still draws it.
    frame: u64,
    /// The colours of gradients, the same way: Direct2D makes a picture of
    /// each, and making them all again every frame filled its memory.
    ramps: HashMap<u64, (ID2D1GradientStopCollection1, u64)>,
    brush: Option<ID2D1SolidColorBrush>,
    round: Option<ID2D1StrokeStyle>,
}

impl Default for Cache {
    fn default() -> Self {
        Self {
            sans: "Rubik".into(),
            mono: "Cascadia Code".into(),
            formats: HashMap::new(),
            layouts: HashMap::new(),
            outlines: HashMap::new(),
            kept: HashMap::new(),
            images: HashMap::new(),
            image_order: VecDeque::new(),
            image_bytes: 0,
            tilt_pool: Vec::new(),
            glows: Vec::new(),
            lights: None,
            frame: 0,
            ramps: HashMap::new(),
            brush: None,
            round: None,
        }
    }
}

impl Cache {
    pub fn clear_fonts(&mut self) {
        self.formats.clear();
        self.layouts.clear();
        self.outlines.clear();
        self.kept.clear();
    }

    /// Drops what is made again quickly.
    pub fn rest(&mut self) {
        self.layouts.clear();
        self.outlines.clear();
        self.kept.clear();
        self.ramps.clear();
        self.tilt_pool.clear();
        self.glows.clear();
        self.lights = None;
    }

    /// A new frame: what has not been drawn for a while goes.
    fn next_frame(&mut self) {
        self.frame += 1;
        let now = self.frame;
        self.glows.retain(|(_, used)| now - used < 600);
        if self.layouts.len() > LAYOUTS_KEPT {
            self.layouts
                .retain(|_, (_, used)| now - *used < LAYOUT_FRAMES);
        }
        if self.outlines.len() > OUTLINES_KEPT {
            self.outlines
                .retain(|_, (_, used)| now - *used < LAYOUT_FRAMES);
        }
        if self.kept.len() > PICTURES_KEPT {
            self.kept.retain(|_, (_, used)| now - *used < 16);
        }
        if self.ramps.len() > RAMPS_KEPT {
            self.ramps.retain(|_, (_, used)| now - *used < 16);
        }
    }

    /// The layout under `key`, made by `make` the first time.
    fn layout(
        &mut self,
        key: u64,
        make: impl FnOnce() -> Option<IDWriteTextLayout>,
    ) -> Option<IDWriteTextLayout> {
        let now = self.frame;
        if let Some((layout, used)) = self.layouts.get_mut(&key) {
            *used = now;
            return Some(layout.clone());
        }
        let layout = make()?;
        self.layouts.insert(key, (layout.clone(), now));
        Some(layout)
    }
}

/// Past these many, those unused for `LAYOUT_FRAMES` frames are dropped.
const LAYOUTS_KEPT: usize = 600;
const OUTLINES_KEPT: usize = 24;
const PICTURES_KEPT: usize = 24;
const RAMPS_KEPT: usize = 64;
const LAYOUT_FRAMES: u64 = 120;

fn hashed(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

/// Drops a cached image (one that will not be drawn again, or is replaced
/// under the same key).
pub fn forget_image(key: u64) {
    with_cache(|cache| {
        if let Some((_, bytes)) = cache.images.remove(&key) {
            cache.image_bytes = cache.image_bytes.saturating_sub(bytes);
        }
    });
}

/// How much picture memory the cache keeps on the GPU: past it, the
/// pictures uploaded longest ago go (they are uploaded again if drawn).
/// Without a limit every song's cover and every wallpaper ever shown would
/// stay.
const IMAGE_BUDGET: usize = 160 * 1024 * 1024;

/// Runs `f` with the UI thread's paint cache.
pub fn with_cache<R>(f: impl FnOnce(&mut Cache) -> R) -> R {
    CACHE.with(|cache| f(&mut cache.borrow_mut()))
}

fn color(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

fn d2d_rect(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.x + r.w,
        bottom: r.y + r.h,
    }
}

fn rounded(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    D2D1_ROUNDED_RECT {
        rect: d2d_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// What tells one laid out text from another.
fn layout_key(text: &str, style: TextStyle, max_w: f32, max_h: f32) -> u64 {
    hashed((
        text,
        style.size.to_bits(),
        style.weight.to_bits(),
        (style.mono, style.face, style.wrap),
        style.align == Align::Center,
        max_w.to_bits(),
        max_h.to_bits(),
    ))
}

/// A picture being drawn to be kept (`Painter::begin_keep`).
pub struct Keep {
    key: u64,
    bitmap: ID2D1Bitmap1,
    previous: ID2D1Image,
    tilted: bool,
    opacity: f32,
}

pub struct Painter<'a> {
    gpu: &'a Gpu,
    transforms: Vec<Matrix3x2>,
    clips: Vec<RECT>,
    /// Drawing into a tilted widget's own bitmap, where lenses cannot go.
    tilted: bool,
    pub opacity: f32,
    /// How liquid glass looks in this frame (sizes in logical pixels) and
    /// its colour, while that theme is on.
    pub glass: Option<(Liquid, Color)>,
}

impl<'a> Painter<'a> {
    pub(super) fn new(gpu: &'a Gpu, _dpi: f32) -> Self {
        // SAFETY: Resets the device context's transform for this frame.
        unsafe { gpu.dc.SetTransform(&Matrix3x2::identity()) };
        with_cache(Cache::next_frame);
        Self {
            gpu,
            transforms: Vec::new(),
            clips: Vec::new(),
            tilted: false,
            opacity: 1.0,
            glass: None,
        }
    }

    fn brush(&self, c: Color) -> Option<ID2D1SolidColorBrush> {
        let c = c.with_alpha(c.a * self.opacity);
        with_cache(|cache| {
            if cache.brush.is_none() {
                // SAFETY: Creates a brush on this device context.
                cache.brush = unsafe { self.gpu.dc.CreateSolidColorBrush(&color(c), None) }.ok();
            }
            let brush = cache.brush.clone()?;
            // SAFETY: Recolours the shared brush before its single use.
            unsafe { brush.SetColor(&color(c)) };
            Some(brush)
        })
    }

    fn round_stroke(&self) -> Option<ID2D1StrokeStyle> {
        with_cache(|cache| {
            if cache.round.is_none() {
                // SAFETY: Plain factory call.
                cache.round = unsafe {
                    self.gpu.d2d_factory.CreateStrokeStyle(
                        &D2D1_STROKE_STYLE_PROPERTIES1 {
                            startCap: D2D1_CAP_STYLE_ROUND,
                            endCap: D2D1_CAP_STYLE_ROUND,
                            dashCap: D2D1_CAP_STYLE_ROUND,
                            lineJoin: D2D1_LINE_JOIN_ROUND,
                            ..Default::default()
                        },
                        None,
                    )
                }
                .ok()
                .and_then(|s| s.cast().ok());
            }
            cache.round.clone()
        })
    }

    pub fn rect(&mut self, r: Rect, radius: f32, c: Color) {
        if c.a <= 0.0 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let Some(brush) = self.brush(c) else { return };
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            if radius <= 0.0 {
                self.gpu.dc.FillRectangle(&d2d_rect(r), &brush);
            } else {
                self.gpu
                    .dc
                    .FillRoundedRectangle(&rounded(r, radius), &brush);
            }
        }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, c: Color) {
        if c.a <= 0.0 || radius <= 0.0 {
            return;
        }
        let Some(brush) = self.brush(c) else { return };
        // SAFETY: As in `rect`.
        unsafe {
            self.gpu.dc.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: radius,
                    radiusY: radius,
                },
                &brush,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    /// An arc around `(cx, cy)` starting at `start` radians (0 = 12 o'clock,
    /// clockwise) and spanning `sweep` radians, with round caps.
    pub fn arc(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        start: f32,
        sweep: f32,
        width: f32,
        c: Color,
    ) {
        if sweep.abs() < 0.001 || c.a <= 0.0 {
            return;
        }
        if sweep.abs() >= std::f32::consts::TAU - 0.001 {
            let Some(brush) = self.brush(c) else { return };
            // SAFETY: As in `rect`.
            unsafe {
                self.gpu.dc.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: cx, Y: cy },
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &brush,
                    width,
                    None,
                );
            }
            return;
        }
        let point = |angle: f32| Vector2 {
            X: cx + radius * angle.sin(),
            Y: cy - radius * angle.cos(),
        };
        let Some(brush) = self.brush(c) else { return };
        let style = self.round_stroke();
        // SAFETY: Geometry is built and drawn within this frame.
        unsafe {
            let Ok(path) = self.gpu.d2d_factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = path.Open() else { return };
            sink.BeginFigure(point(start), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: point(start + sweep),
                size: D2D_SIZE_F {
                    width: radius,
                    height: radius,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if sweep > std::f32::consts::PI {
                    D2D1_ARC_SIZE_LARGE
                } else {
                    D2D1_ARC_SIZE_SMALL
                },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            if sink.Close().is_err() {
                return;
            }
            self.gpu
                .dc
                .DrawGeometry(&path, &brush, width, style.as_ref());
        }
    }

    fn format(
        &self,
        family: Family,
        size: f32,
        weight: f32,
        fill: f32,
    ) -> Option<IDWriteTextFormat> {
        let key = FormatKey {
            family,
            size: (size * 10.0).round() as u32,
            weight: weight.round() as u16,
            fill: (fill * 100.0).round() as u8,
        };
        with_cache(|cache| {
            if let Some(format) = cache.formats.get(&key) {
                return Some(format.clone());
            }
            let name = match family {
                Family::Sans => cache.sans.clone(),
                Family::Mono => cache.mono.clone(),
                Family::Icon => fonts::ICON_FAMILY.to_string(),
                Family::Face(n) => faces()
                    .get(usize::from(n.saturating_sub(1)))
                    .cloned()
                    .unwrap_or_else(|| cache.sans.clone()),
            };
            let mut axes = vec![DWRITE_FONT_AXIS_VALUE {
                axisTag: fonts::WEIGHT,
                value: weight,
            }];
            if family == Family::Icon {
                axes.push(DWRITE_FONT_AXIS_VALUE {
                    axisTag: fonts::FILL,
                    value: fill,
                });
            }
            let format: IDWriteTextFormat = self
                .gpu
                .fonts
                .format(&self.gpu.dwrite, &name, size, &axes)
                .ok()?
                .cast()
                .ok()?;
            cache.formats.insert(key, format.clone());
            Some(format)
        })
    }

    fn layout(
        &self,
        text: &str,
        style: TextStyle,
        max_w: f32,
        max_h: f32,
    ) -> Option<IDWriteTextLayout> {
        let family = if style.face > 0 {
            Family::Face(style.face)
        } else if style.mono {
            Family::Mono
        } else {
            Family::Sans
        };
        let format = self.format(family, style.size, style.weight, 0.0)?;
        let key = layout_key(text, style, max_w, max_h);
        // SAFETY: Plain factory calls on owned objects.
        let make = || unsafe {
            let layout = self
                .gpu
                .dwrite
                .CreateTextLayout(&utf16(text), &format, max_w.max(1.0), max_h.max(1.0))
                .ok()?;
            let align: DWRITE_TEXT_ALIGNMENT = match style.align {
                Align::Start => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            };
            let _ = layout.SetTextAlignment(align);
            let _ = layout.SetWordWrapping(if style.wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            });
            if let Ok(sign) = self.gpu.dwrite.CreateEllipsisTrimmingSign(&format) {
                let _ = layout.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &sign,
                );
            }
            Some(layout)
        };
        with_cache(|cache| cache.layout(key, make))
    }

    /// Width and height `text` takes in `style`, unconstrained.
    pub fn measure(&mut self, text: &str, style: TextStyle) -> (f32, f32) {
        let Some(layout) = self.layout(
            text,
            TextStyle {
                wrap: false,
                ..style
            },
            8192.0,
            2048.0,
        ) else {
            return (0.0, style.size * 1.2);
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: Out-pointer is a valid local.
        if unsafe { layout.GetMetrics(&mut metrics) }.is_err() {
            return (0.0, style.size * 1.2);
        }
        (metrics.widthIncludingTrailingWhitespace, metrics.height)
    }

    /// The height `text` takes in `style` wrapped to `width`.
    pub fn wrapped_height(&mut self, text: &str, style: TextStyle, width: f32) -> f32 {
        let mut metrics = DWRITE_TEXT_METRICS::default();
        match self.layout(text, style.wrap(), width, 2048.0) {
            // SAFETY: Out-pointer is a valid local.
            Some(layout) if unsafe { layout.GetMetrics(&mut metrics) }.is_ok() => metrics.height,
            _ => style.size * 1.2,
        }
    }

    /// Draws `text` in `rect`, vertically centred, aligned horizontally per
    /// `style`, ellipsised if too wide.
    pub fn text(&mut self, text: &str, rect: Rect, style: TextStyle, c: Color) {
        if text.is_empty() || c.a <= 0.0 {
            return;
        }
        let Some(layout) = self.layout(text, style, rect.w, rect.h) else {
            return;
        };
        let Some(brush) = self.brush(c) else { return };
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            let _ = layout.SetParagraphAlignment(if style.wrap {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            });
            self.gpu.dc.DrawTextLayout(
                Vector2 {
                    X: rect.x,
                    Y: rect.y,
                },
                &layout,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }

    /// The letters of `text` as shapes, laid out like [`text`].
    fn letters(&self, text: &str, rect: Rect, style: TextStyle) -> Vec<ID2D1Geometry> {
        let Some(layout) = self.layout(text, style, rect.w, rect.h) else {
            return Vec::new();
        };
        // SAFETY: Plain layout setter on an owned object.
        unsafe {
            let _ = layout.SetParagraphAlignment(if style.wrap {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            });
        }
        let key = hashed((
            layout_key(text, style, rect.w, rect.h),
            rect.x.to_bits(),
            rect.y.to_bits(),
        ));
        with_cache(|cache| {
            let now = cache.frame;
            let (shapes, used) = cache.outlines.entry(key).or_insert_with(|| {
                let shapes = super::outline::shapes(&self.gpu.d2d_factory, &layout, rect.x, rect.y);
                (shapes, now)
            });
            *used = now;
            shapes.clone()
        })
    }

    /// `text` as large as `area` lets it be, its ink (not its line) right in
    /// the middle. Letters that reach both sides first may be up to
    /// `stretch` times taller than drawn; a mark lower than a letter stays as
    /// low as it is. `rim` goes around them, if any.
    #[allow(clippy::too_many_arguments)]
    pub fn text_filling(
        &mut self,
        text: &str,
        style: TextStyle,
        area: Rect,
        stretch: f32,
        c: Color,
        rim: Option<Color>,
    ) {
        let size = style.size;
        let room = Rect::new(0.0, 0.0, 100_000.0, size * 2.0);
        let ink = |shapes: &[ID2D1Geometry]| {
            shapes
                .iter()
                // SAFETY: Read-only query on a closed geometry.
                .filter_map(|shape| unsafe { shape.GetBounds(None) }.ok())
                .filter(|b| b.right > b.left && b.bottom > b.top)
                .reduce(|a, b| D2D_RECT_F {
                    left: a.left.min(b.left),
                    top: a.top.min(b.top),
                    right: a.right.max(b.right),
                    bottom: a.bottom.max(b.bottom),
                })
        };
        let shapes = self.letters(text, room, style);
        let Some(b) = ink(&shapes) else { return };
        let letter = ink(&self.letters("H", room, style)).map_or(0.0, |b| b.bottom - b.top);
        let (w, h) = (b.right - b.left, b.bottom - b.top);
        let tall = area.h / h.max(letter);
        let across = (area.w / w).min(tall);
        let down = (across * stretch).min(tall);
        let (cx, cy) = area.center();
        let next = Matrix3x2::translation(-(b.left + w / 2.0), -(b.top + h / 2.0))
            * Matrix3x2::scale(across, down)
            * Matrix3x2::translation(cx, cy)
            * self.current();
        self.transforms.push(next);
        self.apply();
        if let Some(rim) = rim.and_then(|rim| self.brush(rim)) {
            let style = self.round_stroke();
            for shape in &shapes {
                // SAFETY: Drawing between BeginDraw and EndDraw.
                unsafe {
                    self.gpu
                        .dc
                        .DrawGeometry(shape, &rim, size * 0.05, style.as_ref())
                };
            }
        }
        // After the rim's: both are the same brush, in another colour.
        let brush = self.brush(c);
        for shape in &shapes {
            let Some(brush) = &brush else { break };
            // SAFETY: Drawing between BeginDraw and EndDraw.
            unsafe { self.gpu.dc.FillGeometry(shape, brush, None) };
        }
        self.pop_transform();
    }

    /// `text` in letters of clear glass: what is under them shows through
    /// (or `wall`, a picture of it laid over a rectangle, when there is
    /// one), their rounded edge lit from the top left and shaded at the
    /// bottom right. `size` is the letters' height.
    pub fn text_glass(
        &mut self,
        text: &str,
        rect: Rect,
        style: TextStyle,
        size: f32,
        wall: Option<(u64, &IconImage, Rect)>,
    ) {
        if text.is_empty() || self.opacity <= 0.003 {
            return;
        }
        let shapes = self.letters(text, rect, style);
        self.glass_shapes(&shapes, rect, size, wall, None);
    }

    /// The shape through `points` (which fills `rect`) in the same glass,
    /// coloured `tint` from its top to its bottom.
    pub fn shape_glass(&mut self, points: &[(f32, f32)], rect: Rect, tint: (Color, Color)) {
        if points.len() < 3 || self.opacity <= 0.003 {
            return;
        }
        let shape = self
            .path_through(points, true)
            .and_then(|path| path.cast::<ID2D1Geometry>().ok());
        if let Some(shape) = shape {
            self.glass_shapes(&[shape], rect, rect.h, None, Some(tint));
        }
    }

    fn glass_shapes(
        &mut self,
        shapes: &[ID2D1Geometry],
        rect: Rect,
        size: f32,
        wall: Option<(u64, &IconImage, Rect)>,
        tint: Option<(Color, Color)>,
    ) {
        let white = |a: f32| Color::rgba(1.0, 1.0, 1.0, a);
        let black = |a: f32| Color::rgba(0.0, 0.0, 0.0, a);
        let (top, bottom) = ((rect.x, rect.y), (rect.x, rect.bottom()));
        let end = (rect.x + rect.w, rect.bottom());
        let seen = wall.and_then(|(key, image, full)| {
            let bitmap = self.bitmap(key, image)?;
            let (iw, ih) = (image.width as f32, image.height as f32);
            let scale = (full.w / iw).max(full.h / ih);
            let ox = full.x + (full.w - iw * scale) / 2.0;
            let oy = full.y + (full.h - ih * scale) / 2.0;
            // SAFETY: Brush and bitmap belong to this device context.
            unsafe {
                let brush = self.gpu.dc.CreateBitmapBrush(&bitmap, None, None).ok()?;
                brush.SetInterpolationMode1(D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC);
                brush.SetOpacity(self.opacity);
                brush.SetTransform(
                    &(Matrix3x2::scale(scale, scale) * Matrix3x2::translation(ox, oy)),
                );
                brush.cast::<ID2D1Brush>().ok()
            }
        });
        let (from, to) = tint.unwrap_or((white(0.42), white(0.2)));
        let (Some(body), Some(rim), Some(light), Some(shade), Some(inner), Some(shadow)) = (
            self.gradient(top, bottom, from, to),
            self.gradient(top, end, white(0.95), white(0.45)),
            self.brush(white(0.45)),
            self.brush(black(0.22)),
            self.brush(white(0.10)),
            self.brush(black(0.022)),
        ) else {
            return;
        };
        let join = self.round_stroke();
        let dc = &self.gpu.dc;
        let here = self.current();
        let bevel = (size * 0.022).max(1.0);
        for shape in shapes {
            // SAFETY: Drawing between BeginDraw and EndDraw, on objects of
            // this device; every layer pushed is popped.
            unsafe {
                // A soft shadow under the letters, for light wallpapers.
                dc.SetTransform(&(Matrix3x2::translation(0.0, bevel * 0.8) * here));
                for step in 1..=12 {
                    dc.DrawGeometry(shape, &shadow, bevel * 0.75 * step as f32, join.as_ref());
                }
                dc.SetTransform(&here);
                if let Some(seen) = &seen {
                    dc.FillGeometry(shape, seen, None);
                }
                dc.FillGeometry(shape, &body, None);
                // The bevel, only inside the letters: strokes moved towards
                // the light and away from it leave a lit and a dark edge.
                let mut layer = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: D2D_RECT_F {
                        left: rect.x - size,
                        top: rect.y - size,
                        right: rect.right() + size,
                        bottom: rect.bottom() + size,
                    },
                    geometricMask: std::mem::ManuallyDrop::new(Some(shape.clone())),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: 1.0,
                    opacityBrush: std::mem::ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                };
                dc.PushLayer(&layer, None);
                dc.DrawGeometry(shape, &inner, bevel * 7.0, join.as_ref());
                dc.SetTransform(&(Matrix3x2::translation(-bevel * 0.7, -bevel * 0.7) * here));
                dc.DrawGeometry(shape, &shade, bevel * 2.4, join.as_ref());
                dc.SetTransform(&(Matrix3x2::translation(bevel * 0.7, bevel * 0.7) * here));
                dc.DrawGeometry(shape, &light, bevel * 2.4, join.as_ref());
                dc.SetTransform(&here);
                dc.DrawGeometry(shape, &rim, (bevel * 1.1).max(2.0), join.as_ref());
                dc.PopLayer();
                std::mem::ManuallyDrop::drop(&mut layer.geometricMask);
            }
        }
        self.apply();
    }

    /// Draws only the edges of `text`'s letters, laid out like [`text`]:
    /// hollow letters with a `width` stroke. `dotted` strokes them with
    /// round dots instead of a line.
    pub fn text_outline(
        &mut self,
        text: &str,
        rect: Rect,
        style: TextStyle,
        width: f32,
        c: Color,
        dotted: bool,
    ) {
        if text.is_empty() || c.a <= 0.0 || width <= 0.0 {
            return;
        }
        let shapes = self.letters(text, rect, style);
        let Some(brush) = self.brush(c) else { return };
        let stroke = if dotted {
            let dashes = [0.0, 2.2];
            // SAFETY: Plain factory call; the dashes outlive it.
            unsafe {
                self.gpu.d2d_factory.CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES1 {
                        startCap: D2D1_CAP_STYLE_ROUND,
                        endCap: D2D1_CAP_STYLE_ROUND,
                        dashCap: D2D1_CAP_STYLE_ROUND,
                        lineJoin: D2D1_LINE_JOIN_ROUND,
                        dashStyle: D2D1_DASH_STYLE_CUSTOM,
                        ..Default::default()
                    },
                    Some(&dashes),
                )
            }
            .ok()
            .and_then(|s| s.cast().ok())
        } else {
            self.round_stroke()
        };
        for shape in &shapes {
            // SAFETY: Drawing between BeginDraw and EndDraw.
            unsafe {
                self.gpu
                    .dc
                    .DrawGeometry(shape, &brush, width, stroke.as_ref())
            };
        }
    }

    /// A Material Symbols glyph centred on `(cx, cy)`. `fill` 0–1 morphs
    /// between the outlined and filled styles.
    pub fn icon(&mut self, glyph: char, cx: f32, cy: f32, size: f32, fill: f32, c: Color) {
        self.icon_weighted(glyph, cx, cy, size, fill, 400.0, c);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn icon_weighted(
        &mut self,
        glyph: char,
        cx: f32,
        cy: f32,
        size: f32,
        fill: f32,
        weight: f32,
        c: Color,
    ) {
        if c.a <= 0.0 {
            return;
        }
        let Some(format) = self.format(Family::Icon, size, weight, fill.clamp(0.0, 1.0)) else {
            return;
        };
        let Some(brush) = self.brush(c) else { return };
        let mut buffer = [0u16; 2];
        let text = glyph.encode_utf16(&mut buffer);
        let box_size = size * 2.0;
        let key = hashed((
            "icon",
            glyph,
            size.to_bits(),
            weight.to_bits(),
            fill.to_bits(),
        ));
        // SAFETY: Plain factory calls on owned objects.
        let make = || unsafe {
            let layout = self
                .gpu
                .dwrite
                .CreateTextLayout(text, &format, box_size, box_size)
                .ok()?;
            let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            Some(layout)
        };
        let Some(layout) = with_cache(|cache| cache.layout(key, make)) else {
            return;
        };
        // SAFETY: As in `text`.
        unsafe {
            self.gpu.dc.DrawTextLayout(
                Vector2 {
                    X: cx - box_size / 2.0,
                    Y: cy - box_size / 2.0,
                },
                &layout,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
        }
    }

    fn bitmap(&self, key: u64, image: &IconImage) -> Option<ID2D1Bitmap1> {
        with_cache(|cache| {
            if let Some((bitmap, _)) = cache.images.get(&key) {
                return Some(bitmap.clone());
            }
            if image.width == 0 || image.height == 0 {
                return None;
            }
            // SAFETY: `bgra` holds width*height*4 premultiplied bytes.
            let bitmap = unsafe {
                self.gpu.dc.CreateBitmap(
                    D2D_SIZE_U {
                        width: image.width,
                        height: image.height,
                    },
                    Some(image.bgra.as_ptr().cast()),
                    image.width * 4,
                    &D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: 96.0,
                        dpiY: 96.0,
                        bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                        ..Default::default()
                    },
                )
            }
            .ok()?;
            let bytes = image.width as usize * image.height as usize * 4;
            cache.images.insert(key, (bitmap.clone(), bytes));
            cache.image_order.push_back(key);
            cache.image_bytes += bytes;
            // The oldest go first; the one just made always stays.
            while cache.image_bytes > IMAGE_BUDGET && cache.image_order.len() > 1 {
                let Some(old) = cache.image_order.pop_front() else {
                    break;
                };
                if old == key {
                    cache.image_order.push_back(old);
                    continue;
                }
                if let Some((_, size)) = cache.images.remove(&old) {
                    cache.image_bytes = cache.image_bytes.saturating_sub(size);
                }
            }
            // Keys forgotten earlier leave stale entries: drop them now and
            // then so the queue doesn't grow.
            if cache.image_order.len() > cache.images.len() * 2 + 64 {
                let images = &cache.images;
                cache.image_order.retain(|k| images.contains_key(k));
            }
            Some(bitmap)
        })
    }

    /// Draws `image` covering `rect` (cropping to keep its aspect), with
    /// rounded corners. `key` identifies the image in the cache.
    pub fn image(&mut self, key: u64, image: &IconImage, rect: Rect, radius: f32) {
        let Some(bitmap) = self.bitmap(key, image) else {
            return;
        };
        let (iw, ih) = (image.width as f32, image.height as f32);
        let scale = (rect.w / iw).max(rect.h / ih);
        let (dw, dh) = (iw * scale, ih * scale);
        let ox = rect.x + (rect.w - dw) / 2.0;
        let oy = rect.y + (rect.h - dh) / 2.0;
        // SAFETY: Brush and bitmap belong to this device context.
        unsafe {
            let Ok(brush): windows::core::Result<ID2D1BitmapBrush1> =
                self.gpu.dc.CreateBitmapBrush(&bitmap, None, None)
            else {
                return;
            };
            brush.SetInterpolationMode1(D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC);
            brush.SetOpacity(self.opacity);
            brush.SetTransform(&(Matrix3x2::scale(scale, scale) * Matrix3x2::translation(ox, oy)));
            self.gpu
                .dc
                .FillRoundedRectangle(&rounded(rect, radius), &brush);
        }
    }

    /// Fills `rect` (rounded) with the part of `image` that falls there
    /// when the whole image covers `full`: a window onto a picture laid
    /// over the screen, as frosted glass shows the wallpaper behind it.
    pub fn image_window(
        &mut self,
        key: u64,
        image: &IconImage,
        full: Rect,
        rect: Rect,
        radius: f32,
    ) {
        if let Some(bitmap) = self.bitmap(key, image) {
            self.window(&bitmap, (image.width, image.height), full, rect, radius);
        }
    }

    /// The same with only a `part` of a picture of `size`, made by `make`
    /// when it has to be uploaded: nothing else keeps it.
    pub fn image_part_of(
        &mut self,
        key: u64,
        size: (u32, u32),
        part: norbanner_shell::subject::Part,
        make: impl FnOnce() -> Option<IconImage>,
        full: Rect,
        rect: Rect,
    ) {
        // Where that part lies, laid out as the whole picture.
        let (w, h) = (size.0 as f32, size.1 as f32);
        let scale = (full.w / w).max(full.h / h);
        let place = Rect::new(
            full.x + (full.w - w * scale) / 2.0 + part.x as f32 * scale,
            full.y + (full.h - h * scale) / 2.0 + part.y as f32 * scale,
            part.width as f32 * scale,
            part.height as f32 * scale,
        );
        let (x, y) = (rect.x.max(place.x), rect.y.max(place.y));
        let shown = Rect::new(
            x,
            y,
            rect.right().min(place.right()) - x,
            rect.bottom().min(place.bottom()) - y,
        );
        if shown.w <= 0.0 || shown.h <= 0.0 {
            return;
        }
        let bitmap = with_cache(|cache| cache.images.get(&key).map(|(b, _)| b.clone()))
            .or_else(|| self.bitmap(key, &make()?));
        if let Some(bitmap) = bitmap {
            self.window(&bitmap, (part.width, part.height), place, shown, 0.0);
        }
    }

    fn window(
        &mut self,
        bitmap: &ID2D1Bitmap1,
        (iw, ih): (u32, u32),
        full: Rect,
        rect: Rect,
        radius: f32,
    ) {
        let (iw, ih) = (iw as f32, ih as f32);
        let scale = (full.w / iw).max(full.h / ih);
        let ox = full.x + (full.w - iw * scale) / 2.0;
        let oy = full.y + (full.h - ih * scale) / 2.0;
        // SAFETY: As in `image`.
        unsafe {
            let Ok(brush): windows::core::Result<ID2D1BitmapBrush1> =
                self.gpu.dc.CreateBitmapBrush(bitmap, None, None)
            else {
                return;
            };
            // Pixel for pixel, the quick way looks the same.
            brush.SetInterpolationMode1(if (scale * self.dpi_scale() - 1.0).abs() < 1.0e-4 {
                D2D1_INTERPOLATION_MODE_LINEAR
            } else {
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC
            });
            brush.SetOpacity(self.opacity);
            brush.SetTransform(&(Matrix3x2::scale(scale, scale) * Matrix3x2::translation(ox, oy)));
            self.gpu
                .dc
                .FillRoundedRectangle(&rounded(rect, radius), &brush);
        }
    }

    /// The edge of a rounded rectangle, `width` thick.
    pub fn outline(&mut self, r: Rect, radius: f32, width: f32, c: Color) {
        if c.a <= 0.0 || width <= 0.0 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let Some(brush) = self.brush(c) else { return };
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            self.gpu
                .dc
                .DrawRoundedRectangle(&rounded(r, radius), &brush, width, None);
        }
    }

    /// A straight line from `a` to `b` with round ends.
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), width: f32, c: Color) {
        if c.a <= 0.0 || width <= 0.0 {
            return;
        }
        let Some(brush) = self.brush(c) else { return };
        let stroke = self.round_stroke();
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            self.gpu.dc.DrawLine(
                Vector2 { X: a.0, Y: a.1 },
                Vector2 { X: b.0, Y: b.1 },
                &brush,
                width,
                stroke.as_ref(),
            );
        }
    }

    /// Draws a GPU bitmap (a video wallpaper's frame) covering `rect`,
    /// cropped to keep its aspect.
    pub fn bitmap_cover(&mut self, bitmap: &ID2D1Bitmap1, rect: Rect) {
        // SAFETY: The bitmap belongs to this device context.
        unsafe {
            let size = bitmap.GetSize();
            if size.width <= 0.0 || size.height <= 0.0 || rect.w <= 0.0 || rect.h <= 0.0 {
                return;
            }
            let scale = (rect.w / size.width).max(rect.h / size.height);
            let (sw, sh) = (rect.w / scale, rect.h / scale);
            let sx = (size.width - sw) / 2.0;
            let sy = (size.height - sh) / 2.0;
            let source = D2D_RECT_F {
                left: sx,
                top: sy,
                right: sx + sw,
                bottom: sy + sh,
            };
            let dest = D2D_RECT_F {
                left: rect.x,
                top: rect.y,
                right: rect.right(),
                bottom: rect.bottom(),
            };
            self.gpu.dc.DrawBitmap(
                bitmap,
                Some(&dest),
                self.opacity,
                windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_LINEAR,
                Some(&source),
                None,
            );
        }
    }

    /// Draws `image` fitted inside `rect` without cropping (app icons).
    pub fn image_fit(&mut self, key: u64, image: &IconImage, rect: Rect) {
        let Some(bitmap) = self.bitmap(key, image) else {
            return;
        };
        let (iw, ih) = (image.width as f32, image.height as f32);
        let scale = (rect.w / iw).min(rect.h / ih);
        let (dw, dh) = (iw * scale, ih * scale);
        let dest = Rect::new(
            rect.x + (rect.w - dw) / 2.0,
            rect.y + (rect.h - dh) / 2.0,
            dw,
            dh,
        );
        // SAFETY: As in `image`.
        unsafe {
            self.gpu.dc.DrawBitmap(
                &bitmap,
                Some(&d2d_rect(dest)),
                self.opacity,
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                None,
                None,
            );
        }
    }

    /// The colours from stop to stop, kept for the next frames.
    fn ramp(&self, stops: &[D2D1_GRADIENT_STOP]) -> Option<ID2D1GradientStopCollection1> {
        // To a 255th: a smaller difference does not show.
        let part = |v: f32| (v * 255.0).round() as i32;
        let key = hashed(
            stops
                .iter()
                .map(|s| {
                    let c = s.color;
                    (
                        (s.position * 1000.0).round() as i32,
                        [part(c.r), part(c.g), part(c.b), part(c.a)],
                    )
                })
                .collect::<Vec<_>>(),
        );
        with_cache(|cache| {
            let now = cache.frame;
            if let Some((ramp, used)) = cache.ramps.get_mut(&key) {
                *used = now;
                return Some(ramp.clone());
            }
            // SAFETY: Creates a resource of this device from a valid slice.
            let ramp = unsafe {
                self.gpu.dc.CreateGradientStopCollection(
                    stops,
                    D2D1_COLOR_SPACE_SRGB,
                    D2D1_COLOR_SPACE_SRGB,
                    D2D1_BUFFER_PRECISION_8BPC_UNORM,
                    D2D1_EXTEND_MODE_CLAMP,
                    D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
                )
            }
            .ok()?;
            cache.ramps.insert(key, (ramp.clone(), now));
            Some(ramp)
        })
    }

    /// A linear gradient brush from `from` at `(x1, y1)` to `to` at `(x2, y2)`.
    fn gradient(
        &self,
        (x1, y1): (f32, f32),
        (x2, y2): (f32, f32),
        from: Color,
        to: Color,
    ) -> Option<ID2D1LinearGradientBrush> {
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: color(from),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: color(to),
            },
        ];
        // SAFETY: Creates brush resources on this device context for one draw.
        unsafe {
            let collection = self.ramp(&stops)?;
            let brush = self
                .gpu
                .dc
                .CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: Vector2 { X: x1, Y: y1 },
                        endPoint: Vector2 { X: x2, Y: y2 },
                    },
                    None,
                    &collection,
                )
                .ok()?;
            brush.SetOpacity(self.opacity);
            Some(brush)
        }
    }

    /// A rounded rectangle filled with a diagonal gradient (top-left `from`,
    /// bottom-right `to`).
    /// `r` filled from `from` at its top to `to` at its bottom.
    pub fn rect_vgradient(&mut self, r: Rect, radius: f32, from: Color, to: Color) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let o = self.opacity;
        let (from, to) = (from.with_alpha(from.a * o), to.with_alpha(to.a * o));
        let Some(brush) = self.gradient((r.x, r.y), (r.x, r.bottom()), from, to) else {
            return;
        };
        let brush: ID2D1Brush = brush.into();
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            self.gpu
                .dc
                .FillRoundedRectangle(&rounded(r, radius), &brush)
        };
    }

    /// `r` filled from `from` at its left to `to` at its right.
    pub fn rect_hgradient(&mut self, r: Rect, radius: f32, from: Color, to: Color) {
        let Some(brush) = self.gradient((r.x, r.y), (r.right(), r.y), from, to) else {
            return;
        };
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            self.gpu
                .dc
                .FillRoundedRectangle(&rounded(r, radius), &brush)
        };
    }

    /// Many bars, each filled from `from` at its top to `to` at its bottom,
    /// with one brush for all of them.
    pub fn bars_vgradient(&mut self, bars: &[Rect], from: Color, to: Color) {
        let Some(brush) = self.gradient((0.0, 0.0), (0.0, 1.0), from, to) else {
            return;
        };
        for r in bars.iter().filter(|r| r.w > 0.0 && r.h > 0.0) {
            // SAFETY: Drawing between BeginDraw and EndDraw; each draw takes
            // the brush as it is at that moment.
            unsafe {
                brush.SetStartPoint(Vector2 { X: r.x, Y: r.y });
                brush.SetEndPoint(Vector2 {
                    X: r.x,
                    Y: r.bottom(),
                });
                self.gpu
                    .dc
                    .FillRoundedRectangle(&rounded(*r, r.w / 2.0), &brush);
            }
        }
    }

    /// `r` filled from `from` at its top-left corner to `to` at its
    /// bottom-right one.
    pub fn rect_gradient(&mut self, r: Rect, radius: f32, from: Color, to: Color) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let Some(brush) = self.gradient((r.x, r.y), (r.right(), r.bottom()), from, to) else {
            return;
        };
        let brush: ID2D1Brush = brush.into();
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            self.gpu
                .dc
                .FillRoundedRectangle(&rounded(r, radius), &brush)
        };
    }

    /// A disc around `(cx, cy)` filled with light: `stops` go from the
    /// middle (0) to the rim (1).
    pub fn radial(&mut self, cx: f32, cy: f32, radius: f32, stops: &[(f32, Color)]) {
        if radius <= 0.0 || stops.is_empty() {
            return;
        }
        let stops: Vec<D2D1_GRADIENT_STOP> = stops
            .iter()
            .map(|&(position, c)| D2D1_GRADIENT_STOP {
                position,
                color: color(c),
            })
            .collect();
        let centre = Vector2 { X: cx, Y: cy };
        // SAFETY: Creates brush resources on this device context for one
        // draw, between BeginDraw and EndDraw.
        unsafe {
            let Some(collection) = self.ramp(&stops) else {
                return;
            };
            let Ok(brush) = self.gpu.dc.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: centre,
                    gradientOriginOffset: Vector2 { X: 0.0, Y: 0.0 },
                    radiusX: radius,
                    radiusY: radius,
                },
                None,
                &collection,
            ) else {
                return;
            };
            brush.SetOpacity(self.opacity);
            let brush: ID2D1Brush = brush.into();
            self.gpu.dc.FillEllipse(
                &D2D1_ELLIPSE {
                    point: centre,
                    radiusX: radius,
                    radiusY: radius,
                },
                &brush,
            );
        }
    }

    /// Builds a path through `points`, closed and filled or open.
    fn path_through(
        &self,
        points: &[(f32, f32)],
        closed: bool,
    ) -> Option<windows::Win32::Graphics::Direct2D::ID2D1PathGeometry1> {
        let (&first, rest) = points.split_first()?;
        let to = |(x, y): (f32, f32)| Vector2 { X: x, Y: y };
        // SAFETY: Geometry is built within this frame.
        unsafe {
            let path = self.gpu.d2d_factory.CreatePathGeometry().ok()?;
            let sink = path.Open().ok()?;
            sink.BeginFigure(
                to(first),
                if closed {
                    D2D1_FIGURE_BEGIN_FILLED
                } else {
                    D2D1_FIGURE_BEGIN_HOLLOW
                },
            );
            let rest: Vec<Vector2> = rest.iter().map(|&p| to(p)).collect();
            sink.AddLines(&rest);
            sink.EndFigure(if closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
            sink.Close().ok()?;
            Some(path)
        }
    }

    /// The shape through `points`, filled from `top` at its highest point
    /// to `bottom` at its lowest, with a rim of `outline` (width, colour).
    pub fn shape(
        &mut self,
        points: &[(f32, f32)],
        top: Color,
        bottom: Color,
        outline: Option<(f32, Color)>,
    ) {
        if points.len() < 3 {
            return;
        }
        let Some(path) = self.path_through(points, true) else {
            return;
        };
        let (y0, y1) = points.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| {
            (lo.min(p.1), hi.max(p.1))
        });
        let x = points[0].0;
        if let Some(fill) = self.gradient((x, y0), (x, y1.max(y0 + 1.0)), top, bottom) {
            let fill: ID2D1Brush = fill.into();
            // SAFETY: Drawing between BeginDraw and EndDraw.
            unsafe { self.gpu.dc.FillGeometry(&path, &fill, None) };
        }
        if let Some((width, c)) = outline
            && let Some(brush) = self.brush(c)
        {
            let style = self.round_stroke();
            // SAFETY: As above.
            unsafe {
                self.gpu
                    .dc
                    .DrawGeometry(&path, &brush, width, style.as_ref())
            };
        }
    }

    /// A line through `points`, with round joins and caps.
    pub fn polyline(&mut self, points: &[(f32, f32)], width: f32, c: Color) {
        if points.len() < 2 || c.a <= 0.0 {
            return;
        }
        let Some(path) = self.path_through(points, false) else {
            return;
        };
        let Some(brush) = self.brush(c) else { return };
        let style = self.round_stroke();
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            self.gpu
                .dc
                .DrawGeometry(&path, &brush, width, style.as_ref())
        };
    }

    /// Many lines drawn as one, once for each width and colour: where they
    /// meet or cross, their colour does not add up.
    pub fn polylines(&mut self, lines: &[Vec<(f32, f32)>], strokes: &[(f32, Color)]) {
        let Some(path) = self.lines_path(lines) else {
            return;
        };
        let style = self.round_stroke();
        for &(width, c) in strokes.iter().filter(|(_, c)| c.a > 0.0) {
            let Some(brush) = self.brush(c) else { return };
            // SAFETY: Drawing between BeginDraw and EndDraw.
            unsafe {
                self.gpu
                    .dc
                    .DrawGeometry(&path, &brush, width, style.as_ref())
            };
        }
    }

    fn lines_path(&self, lines: &[Vec<(f32, f32)>]) -> Option<ID2D1PathGeometry1> {
        let to = |&(x, y): &(f32, f32)| Vector2 { X: x, Y: y };
        // SAFETY: Geometry is built within this frame.
        unsafe {
            let path = self.gpu.d2d_factory.CreatePathGeometry().ok()?;
            let sink = path.Open().ok()?;
            for line in lines.iter().filter(|l| l.len() > 1) {
                sink.BeginFigure(to(&line[0]), D2D1_FIGURE_BEGIN_HOLLOW);
                let rest: Vec<Vector2> = line[1..].iter().map(to).collect();
                sink.AddLines(&rest);
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close().ok()?;
            Some(path)
        }
    }

    /// The light of lines, spread by `spread` and kept inside `r`: drawn once
    /// in a small picture that the graphics card blurs, which costs far less
    /// than many wide strokes.
    pub fn glow_lines(
        &mut self,
        lines: &[Vec<(f32, f32)>],
        r: Rect,
        spread: f32,
        (width, c): (f32, Color),
    ) {
        let real = self.current().M11.abs() * self.dpi_scale();
        // As small as the blur lets it be without showing.
        let scale = real / (spread * real / 2.0).clamp(1.0, 4.0);
        let size = ((r.w * scale).ceil() as u32, (r.h * scale).ceil() as u32);
        if size.0 == 0 || size.1 == 0 || spread <= 0.0 {
            return;
        }
        let Some(path) = self.lines_path(lines) else {
            return;
        };
        // One not drawn from yet in this frame, or a new one.
        let reused = with_cache(|cache| {
            let frame = cache.frame;
            let at = cache
                .glows
                .iter()
                .position(|(glow, used)| glow.size == size && *used != frame)?;
            Some(cache.glows.swap_remove(at).0)
        });
        let Some(glow) = reused.or_else(|| Glow::new(&self.gpu.dc, size).ok()) else {
            return;
        };
        let place = Matrix3x2::translation(-r.x, -r.y) * Matrix3x2::scale(scale, scale);
        let style = self.round_stroke();
        if glow
            .fill(&path, style.as_ref(), place, width, c, spread * scale)
            .is_err()
        {
            return;
        }
        let shown = Rect::new(r.x, r.y, size.0 as f32 / scale, size.1 as f32 / scale);
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            self.gpu.dc.DrawBitmap(
                &glow.blurred,
                Some(&d2d_rect(shown)),
                self.opacity,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        }
        with_cache(|cache| {
            let now = cache.frame;
            cache.glows.push((glow, now));
            if cache.glows.len() > 4 {
                cache.glows.remove(0);
            }
        });
    }

    /// A soft glow around `r`: stacked, fading outlines.
    pub fn glow(&mut self, r: Rect, radius: f32, c: Color, spread: f32) {
        const STEPS: usize = 7;
        for i in (1..=STEPS).rev() {
            let k = i as f32 / STEPS as f32;
            let grow = spread * k;
            let alpha = c.a * (1.0 - k).powi(2) * 0.35;
            self.rect(
                Rect::new(r.x - grow, r.y - grow, r.w + grow * 2.0, r.h + grow * 2.0),
                radius + grow,
                c.with_alpha(alpha),
            );
        }
    }

    /// Text filled with a vertical gradient.
    pub fn text_gradient(
        &mut self,
        text: &str,
        rect: Rect,
        style: TextStyle,
        from: Color,
        to: Color,
    ) {
        self.text_gradient_within(text, rect, style, (rect.y, rect.bottom()), from, to);
    }

    /// Text filled with a gradient from `from` at `top` to `to` at `bottom`,
    /// which may be only part of `rect`.
    pub fn text_gradient_within(
        &mut self,
        text: &str,
        rect: Rect,
        style: TextStyle,
        (top, bottom): (f32, f32),
        from: Color,
        to: Color,
    ) {
        if text.is_empty() {
            return;
        }
        let Some(layout) = self.layout(text, style, rect.w, rect.h) else {
            return;
        };
        let Some(brush) = self.gradient((rect.x, top), (rect.x, bottom), from, to) else {
            return;
        };
        let brush: ID2D1Brush = brush.into();
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            self.gpu.dc.DrawTextLayout(
                Vector2 {
                    X: rect.x,
                    Y: rect.y,
                },
                &layout,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }

    /// Text coloured `from` up to `x1` and `to` from `x2`, blending in
    /// between: a soft edge sweeping across a word as it is sung.
    #[allow(clippy::too_many_arguments)]
    pub fn text_sweep(
        &mut self,
        text: &str,
        rect: Rect,
        style: TextStyle,
        (x1, x2): (f32, f32),
        from: Color,
        to: Color,
    ) {
        if text.is_empty() {
            return;
        }
        let Some(layout) = self.layout(text, style, rect.w, rect.h) else {
            return;
        };
        let o = self.opacity;
        let (from, to) = (from.with_alpha(from.a * o), to.with_alpha(to.a * o));
        let Some(brush) = self.gradient((x1, rect.y), (x2.max(x1 + 0.5), rect.y), from, to) else {
            return;
        };
        let brush: ID2D1Brush = brush.into();
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            self.gpu.dc.DrawTextLayout(
                Vector2 {
                    X: rect.x,
                    Y: rect.y,
                },
                &layout,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }

    /// Fills `rect` (rounded) with `image` enlarged by `zoom` and turned by
    /// `degrees` around the rectangle's middle: a slowly turning backdrop.
    pub fn image_turned(
        &mut self,
        key: u64,
        image: &IconImage,
        rect: Rect,
        radius: f32,
        degrees: f32,
        zoom: f32,
    ) {
        let Some(bitmap) = self.bitmap(key, image) else {
            return;
        };
        let (iw, ih) = (image.width as f32, image.height as f32);
        let scale = (rect.w / iw).max(rect.h / ih) * zoom;
        let (cx, cy) = rect.center();
        // SAFETY: As in `image`.
        unsafe {
            let Ok(brush): windows::core::Result<ID2D1BitmapBrush1> =
                self.gpu.dc.CreateBitmapBrush(&bitmap, None, None)
            else {
                return;
            };
            brush.SetInterpolationMode1(D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC);
            brush.SetOpacity(self.opacity);
            brush.SetTransform(
                &(Matrix3x2::translation(-iw / 2.0, -ih / 2.0)
                    * Matrix3x2::scale(scale, scale)
                    * Matrix3x2::rotation(degrees)
                    * Matrix3x2::translation(cx, cy)),
            );
            self.gpu
                .dc
                .FillRoundedRectangle(&rounded(rect, radius), &brush);
        }
    }

    /// `r` in the target's physical pixels.
    fn physical(&self, r: Rect) -> RECT {
        let m = self.current();
        let s = self.dpi_scale();
        RECT {
            left: ((r.x * m.M11 + m.M31) * s).floor() as i32,
            top: ((r.y * m.M22 + m.M32) * s).floor() as i32,
            right: ((r.right() * m.M11 + m.M31) * s).ceil() as i32,
            bottom: ((r.bottom() * m.M22 + m.M32) * s).ceil() as i32,
        }
    }

    /// A pane of liquid glass over what was drawn so far. `false` when the
    /// theme is off or it cannot go here (a widget turned in depth): the
    /// caller draws its usual card.
    pub fn lens(&mut self, r: Rect, radius: f32) -> bool {
        let Some((look, colour)) = self.glass.clone() else {
            return false;
        };
        let m = self.current();
        if self.tilted || m.M12.abs() > 1.0e-4 || m.M21.abs() > 1.0e-4 {
            return false;
        }
        let Some((rtv, width, height)) = self.gpu.target.borrow().clone() else {
            return false;
        };
        if r.w < 1.0 || r.h < 1.0 || self.opacity <= 0.003 {
            return true;
        }
        let s = self.dpi_scale() * m.M11;
        let dpi = self.dpi_scale();
        let rect = Rect::new(
            (r.x * m.M11 + m.M31) * dpi,
            (r.y * m.M22 + m.M32) * dpi,
            r.w * s,
            r.h * m.M22 * dpi,
        );
        let half = rect.w.min(rect.h) / 2.0;
        let shadow = 16.0 * s;
        let mut clip = RECT {
            left: ((rect.x - shadow).floor() as i32).max(0),
            top: ((rect.y - shadow).floor() as i32).max(0),
            right: ((rect.right() + shadow).ceil() as i32).min(width as i32),
            bottom: ((rect.bottom() + shadow).ceil() as i32).min(height as i32),
        };
        if let Some(outer) = self.clips.last() {
            clip.left = clip.left.max(outer.left);
            clip.top = clip.top.max(outer.top);
            clip.right = clip.right.min(outer.right);
            clip.bottom = clip.bottom.min(outer.bottom);
        }
        if clip.right <= clip.left || clip.bottom <= clip.top {
            return true;
        }
        let scene = BlobScene {
            scene: Scene {
                blobs: vec![Blob {
                    rect,
                    radius: (radius * s).min(half),
                }],
                ..Default::default()
            },
            color: colour,
            shadow_size: shadow,
            shadow_alpha: 0.28,
            liquid: Some(Liquid {
                bezel: (look.bezel * s).min(half * 0.9),
                depth: look.depth * s,
                blur: look.blur * s,
                ..look
            }),
            ..Default::default()
        };
        // Direct2D's work so far goes first: the pane is drawn on it.
        // SAFETY: Between BeginDraw and EndDraw, on the shared device.
        let flushed = unsafe { self.gpu.dc.Flush(None, None) };
        flushed.is_ok()
            && self
                .gpu
                .blob
                .paint(
                    &self.gpu.ctx,
                    &rtv,
                    width,
                    height,
                    &scene,
                    Some((clip, self.opacity)),
                    None,
                )
                .is_ok()
    }

    /// `lens` with the glass's blur replaced for this card: lets a view ask
    /// for a softer or sharper pane than the frame's glass.
    pub fn lens_with_blur(&mut self, r: Rect, radius: f32, blur: f32) -> bool {
        let saved = self.glass.clone();
        if let Some((look, _)) = &mut self.glass {
            look.blur = blur.max(0.0);
        }
        let ok = self.lens(r, radius);
        self.glass = saved;
        ok
    }

    /// Liquid that drips, over what was drawn so far, inside `within`; a
    /// widget turned in depth can have it too. `false` when it cannot be
    /// drawn.
    pub fn gel(
        &mut self,
        what: &super::gel::Gel,
        cover: Option<(u64, &IconImage)>,
        within: Rect,
    ) -> bool {
        let m = self.current();
        if m.M12.abs() > 1.0e-4 || m.M21.abs() > 1.0e-4 {
            return false;
        }
        if self.opacity <= 0.003 {
            return true;
        }
        if !super::gel::ready() {
            return false;
        }
        let made = self.gpu.gel.get_or_init(|| {
            super::gel::Pipeline::new(&self.gpu.d3d)
                .inspect_err(|error| {
                    norbanner_shell::log::line(&format!("the liquid's shader failed: {error:#}"));
                })
                .ok()
        });
        let Some(pipeline) = made else { return false };
        let Some(((rtv, width, height), place, clip)) = self.under(within) else {
            return false;
        };
        if clip.right <= clip.left || clip.bottom <= clip.top {
            return true;
        }
        pipeline
            .paint(
                &self.gpu.d3d,
                &self.gpu.ctx,
                &self.gpu.blob,
                &rtv,
                (width, height),
                what,
                cover,
                place,
                clip,
                self.opacity,
            )
            .is_ok()
    }

    /// Where Direct3D can draw over what there is so far, inside `within`:
    /// the target and its size, where logical pixels fall on it, and the
    /// part of it.
    #[allow(clippy::type_complexity)]
    fn under(
        &self,
        within: Rect,
    ) -> Option<((ID3D11RenderTargetView, u32, u32), super::gel::Place, RECT)> {
        let m = self.current();
        // Direct2D's work so far goes first.
        // SAFETY: Between BeginDraw and EndDraw, on the shared device.
        unsafe { self.gpu.dc.Flush(None, None) }.ok()?;
        let (rtv, width, height) = if self.tilted {
            self.own_target()
        } else {
            self.gpu.target.borrow().clone()
        }?;
        let dpi = self.dpi_scale();
        let place = super::gel::Place {
            scale: m.M11 * dpi,
            offset: (m.M31 * dpi, m.M32 * dpi),
        };
        let edge = |v: f32, o: f32| v * place.scale + o;
        let mut clip = RECT {
            left: (edge(within.x, place.offset.0).floor() as i32).max(0),
            top: (edge(within.y, place.offset.1).floor() as i32).max(0),
            right: (edge(within.right(), place.offset.0).ceil() as i32).min(width as i32),
            bottom: (edge(within.bottom(), place.offset.1).ceil() as i32).min(height as i32),
        };
        if let Some(outer) = self.clips.last() {
            clip.left = clip.left.max(outer.left);
            clip.top = clip.top.max(outer.top);
            clip.right = clip.right.min(outer.right);
            clip.bottom = clip.bottom.min(outer.bottom);
        }
        Some(((rtv, width, height), place, clip))
    }

    /// The mascot, `scale` logical pixels to a unit of hers and her origin at
    /// `origin`, inside `within`. `false` when she cannot be drawn.
    pub fn puppet(
        &mut self,
        frame: &norbanner_mascot::Frame,
        origin: (f32, f32),
        scale: f32,
        within: Rect,
    ) -> bool {
        if self.opacity <= 0.003 {
            return true;
        }
        let made = self.gpu.puppet.get_or_init(|| {
            super::puppet::Pipeline::new(&self.gpu.d3d, &self.gpu.d2d_factory, &self.gpu.dc)
                .inspect_err(|error| {
                    norbanner_shell::log::line(&format!("the mascot cannot be drawn: {error:#}"));
                })
                .ok()
        });
        let Some(pipeline) = made else { return false };
        let Some(((rtv, width, height), place, clip)) = self.under(within) else {
            return false;
        };
        if clip.right <= clip.left || clip.bottom <= clip.top {
            return true;
        }
        let place = super::gel::Place {
            scale: place.scale * scale,
            offset: (
                place.offset.0 + origin.0 * place.scale,
                place.offset.1 + origin.1 * place.scale,
            ),
        };
        pipeline
            .paint(
                &self.gpu.d3d,
                &self.gpu.ctx,
                &self.gpu.blob,
                &rtv,
                (width, height),
                frame,
                place,
                clip,
                self.opacity,
            )
            .inspect_err(|error| {
                norbanner_shell::log::line(&format!("could not draw the mascot: {error:#}"));
            })
            .is_ok()
    }

    /// The bitmap Direct2D draws into now, as Direct3D sees it.
    fn own_target(&self) -> Option<(ID3D11RenderTargetView, u32, u32)> {
        let mut view = None;
        // SAFETY: The bitmap was made on this device as a target.
        unsafe {
            let bitmap: ID2D1Bitmap1 = self.gpu.dc.GetTarget().ok()?.cast().ok()?;
            let size = bitmap.GetPixelSize();
            let texture: ID3D11Texture2D = bitmap.GetSurface().ok()?.cast().ok()?;
            self.gpu
                .d3d
                .CreateRenderTargetView(&texture, None, Some(&mut view))
                .ok()?;
            Some((view?, size.width, size.height))
        }
    }

    pub fn clip(&mut self, r: Rect) {
        // SAFETY: Balanced by `unclip`.
        unsafe {
            self.gpu
                .dc
                .PushAxisAlignedClip(&d2d_rect(r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
        let mut clip = self.physical(r);
        if let Some(outer) = self.clips.last() {
            clip.left = clip.left.max(outer.left);
            clip.top = clip.top.max(outer.top);
            clip.right = clip.right.min(outer.right).max(clip.left);
            clip.bottom = clip.bottom.min(outer.bottom).max(clip.top);
        }
        self.clips.push(clip);
    }

    pub fn unclip(&mut self) {
        if self.clips.pop().is_some() {
            // SAFETY: Pops a clip pushed by `clip`.
            unsafe { self.gpu.dc.PopAxisAlignedClip() };
        }
    }

    fn current(&self) -> Matrix3x2 {
        self.transforms
            .last()
            .copied()
            .unwrap_or_else(Matrix3x2::identity)
    }

    fn apply(&self) {
        // SAFETY: Sets the transform for subsequent drawing.
        unsafe { self.gpu.dc.SetTransform(&self.current()) };
    }

    /// Draws `f` rotated by `degrees` around `(cx, cy)`.
    pub fn rotated(&mut self, degrees: f32, cx: f32, cy: f32, f: impl FnOnce(&mut Self)) {
        let next = Matrix3x2::translation(-cx, -cy)
            * Matrix3x2::rotation(degrees)
            * Matrix3x2::translation(cx, cy)
            * self.current();
        self.transforms.push(next);
        self.apply();
        f(self);
        self.transforms.pop();
        self.apply();
    }

    /// Starts drawing what falls inside `r` into its own bitmap, to be
    /// turned in depth by `end_tilt`: `degrees` around the vertical axis,
    /// `pitch` around the horizontal one. `None` (draw as usual) when flat.
    /// Physical pixels per logical pixel in this frame.
    pub fn dpi_scale(&self) -> f32 {
        let (mut dpi_x, mut dpi_y) = (96.0, 96.0);
        // SAFETY: Reads the device context's DPI.
        unsafe { self.gpu.dc.GetDpi(&mut dpi_x, &mut dpi_y) };
        dpi_x / 96.0
    }

    pub fn begin_tilt(&mut self, r: Rect, degrees: f32, pitch: f32) -> Option<Tilt> {
        if (degrees.abs() < 0.5 && pitch.abs() < 0.5)
            || !self.clips.is_empty()
            || r.w < 1.0
            || r.h < 1.0
        {
            return None;
        }
        let dc = self.gpu.dc.clone();
        // SAFETY: The bitmap is this device's; `end_tilt` puts the previous
        // target back.
        unsafe {
            let (mut dpi_x, mut dpi_y) = (96.0, 96.0);
            dc.GetDpi(&mut dpi_x, &mut dpi_y);
            let scale = dpi_x / 96.0;
            let size = D2D_SIZE_U {
                width: (r.w * scale).ceil() as u32 + 1,
                height: (r.h * scale).ceil() as u32 + 1,
            };
            let properties = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi_x,
                dpiY: dpi_y,
                bitmapOptions: windows::Win32::Graphics::Direct2D::D2D1_BITMAP_OPTIONS_TARGET,
                ..Default::default()
            };
            let reused = with_cache(|cache| {
                let frame = cache.frame;
                let at = cache.tilt_pool.iter().position(|(w, h, used, _)| {
                    *w == size.width && *h == size.height && *used != frame
                })?;
                Some(cache.tilt_pool.swap_remove(at).3)
            });
            let bitmap = match reused {
                Some(bitmap) => bitmap,
                None => dc.CreateBitmap(size, None, 0, &properties).ok()?,
            };
            let previous = dc.GetTarget().ok()?;
            dc.SetTarget(&bitmap);
            self.tilted = true;
            dc.Clear(Some(&D2D1_COLOR_F::default()));
            self.transforms
                .push(Matrix3x2::translation(-r.x, -r.y) * self.current());
            self.apply();
            Some(Tilt {
                bitmap,
                previous,
                rect: r,
                degrees,
                pitch,
            })
        }
    }

    /// Draws what was drawn since `begin_tilt`, turned in depth, in
    /// perspective: positive degrees bring the left side closer and send the
    /// right side back; positive pitch brings the top closer.
    pub fn end_tilt(&mut self, tilt: Option<Tilt>) {
        let Some(Tilt {
            bitmap,
            previous,
            rect: r,
            degrees,
            pitch,
        }) = tilt
        else {
            return;
        };
        self.transforms.pop();
        let dc = self.gpu.dc.clone();
        // SAFETY: Puts back the target `begin_tilt` replaced, then draws.
        unsafe {
            dc.SetTarget(&previous);
            self.tilted = false;
            // Drawn at the origin so the turn is about the widget's middle.
            self.transforms
                .push(Matrix3x2::translation(r.x, r.y) * self.current());
            self.apply();
            let turn = turned(r, degrees, pitch);
            dc.DrawBitmap(
                &bitmap,
                Some(&D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: r.w,
                    bottom: r.h,
                }),
                self.opacity,
                // Perspective draws refuse the cubic filters (E_INVALIDARG).
                windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                Some(&turn),
            );
            self.transforms.pop();
            self.apply();
        }
        // Kept for the next frames; the oldest go past a handful.
        // SAFETY: Reads the bitmap's size.
        let size = unsafe { bitmap.GetPixelSize() };
        with_cache(|cache| {
            let frame = cache.frame;
            cache
                .tilt_pool
                .push((size.width, size.height, frame, bitmap));
            while cache.tilt_pool.len() > 16 {
                let oldest = cache
                    .tilt_pool
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, (_, _, used, _))| *used)
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                cache.tilt_pool.swap_remove(oldest);
            }
        });
    }

    /// The key of what `what` describes, at the size it is drawn now.
    pub fn keep_key(&self, what: impl Hash) -> u64 {
        hashed((
            what,
            self.current().M11.to_bits(),
            self.dpi_scale().to_bits(),
        ))
    }

    /// `r` grown to whole pixels, so a picture kept of it stays sharp.
    pub fn whole_pixels(&self, r: Rect) -> Rect {
        let m = self.current();
        let s = m.M11 * self.dpi_scale();
        if s <= 0.0 {
            return r;
        }
        let (ox, oy) = (m.M31 * self.dpi_scale(), m.M32 * self.dpi_scale());
        let (x0, y0) = ((r.x * s + ox).floor(), (r.y * s + oy).floor());
        let (x1, y1) = ((r.right() * s + ox).ceil(), (r.bottom() * s + oy).ceil());
        Rect::new((x0 - ox) / s, (y0 - oy) / s, (x1 - x0) / s, (y1 - y0) / s)
    }

    /// Starts drawing what falls inside `r` apart, until `end_layer`. `None`
    /// inside a clip, where it cannot be.
    pub fn begin_layer(&mut self, r: Rect) -> Option<Layer> {
        if !self.clips.is_empty() || r.w < 1.0 || r.h < 1.0 {
            return None;
        }
        let dc = self.gpu.dc.clone();
        let zoom = self.current().M11;
        let dpi = self.dpi_scale();
        let size = (
            (r.w * dpi * zoom).round().max(1.0) as u32,
            (r.h * dpi * zoom).round().max(1.0) as u32,
        );
        let reused = with_cache(|cache| {
            let frame = cache.frame;
            let at = cache
                .tilt_pool
                .iter()
                .position(|(w, h, used, _)| (*w, *h) == size && *used != frame)?;
            Some(cache.tilt_pool.swap_remove(at).3)
        });
        // SAFETY: The bitmap is this device's; `end_layer` puts the previous
        // target back.
        unsafe {
            let bitmap = match reused {
                Some(bitmap) => bitmap,
                None => dc
                    .CreateBitmap(
                        D2D_SIZE_U {
                            width: size.0,
                            height: size.1,
                        },
                        None,
                        0,
                        &D2D1_BITMAP_PROPERTIES1 {
                            pixelFormat: D2D1_PIXEL_FORMAT {
                                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                            },
                            dpiX: dpi * 96.0,
                            dpiY: dpi * 96.0,
                            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                            ..Default::default()
                        },
                    )
                    .ok()?,
            };
            let previous = dc.GetTarget().ok()?;
            dc.SetTarget(&bitmap);
            dc.Clear(Some(&D2D1_COLOR_F::default()));
            self.transforms
                .push(Matrix3x2::translation(-r.x, -r.y) * Matrix3x2::scale(zoom, zoom));
            self.apply();
            let layer = Layer {
                bitmap,
                previous,
                tilted: self.tilted,
                opacity: self.opacity,
            };
            self.tilted = true;
            self.opacity = 1.0;
            Some(layer)
        }
    }

    /// What was drawn since `begin_layer`; it is good for this frame.
    pub fn end_layer(&mut self, layer: Layer) -> ID2D1Bitmap1 {
        self.transforms.pop();
        // SAFETY: Puts back the target `begin_layer` replaced, and reads the
        // bitmap's size.
        let size = unsafe {
            self.gpu.dc.SetTarget(&layer.previous);
            layer.bitmap.GetPixelSize()
        };
        self.apply();
        self.tilted = layer.tilted;
        self.opacity = layer.opacity;
        with_cache(|cache| {
            let entry = (size.width, size.height, cache.frame, layer.bitmap.clone());
            cache.tilt_pool.push(entry);
            if cache.tilt_pool.len() > 16 {
                cache.tilt_pool.remove(0);
            }
        });
        layer.bitmap
    }

    pub fn show_layer(&mut self, layer: &ID2D1Bitmap1, r: Rect) {
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            self.gpu.dc.DrawBitmap(
                layer,
                Some(&d2d_rect(r)),
                self.opacity,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        }
    }

    /// A drawing in `r` in the `light` of what is behind it, lifted by
    /// `gain`: `much` of it (0–1), and as `solid` as told.
    pub fn lit_layer(
        &mut self,
        drawing: &ID2D1Bitmap1,
        light: &ID2D1Bitmap1,
        r: Rect,
        gain: f32,
        much: f32,
        solid: f32,
    ) {
        if self.light(drawing, light, r, gain, much, solid).is_err() {
            self.show_layer(drawing, r);
        }
    }

    fn light(
        &mut self,
        drawing: &ID2D1Bitmap1,
        light: &ID2D1Bitmap1,
        r: Rect,
        gain: f32,
        much: f32,
        solid: f32,
    ) -> windows::core::Result<()> {
        let dc = self.gpu.dc.clone();
        let made = with_cache(|cache| cache.lights.clone());
        // SAFETY: Effects of this device context, over bitmaps of its own.
        unsafe {
            let (level, both) = match made {
                Some(made) => made,
                None => {
                    let made = (
                        dc.CreateEffect(&CLSID_D2D1ColorMatrix)?,
                        dc.CreateEffect(&CLSID_D2D1ArithmeticComposite)?,
                    );
                    with_cache(|cache| cache.lights = Some(made.clone()));
                    made
                }
            };
            // The light at half its strength, see through by half: doubled
            // below, a shine can go over a drawing's own colour and its
            // edges stay as they are.
            let half = gain / 2.0;
            let matrix: [f32; 20] = [
                half, 0.0, 0.0, 0.0, //
                0.0, half, 0.0, 0.0, //
                0.0, 0.0, half, 0.0, //
                0.0, 0.0, 0.0, 0.5, //
                0.0, 0.0, 0.0, 0.0,
            ];
            set_floats(
                &level,
                D2D1_COLORMATRIX_PROP_COLOR_MATRIX.0 as u32,
                D2D1_PROPERTY_TYPE_MATRIX_5X4,
                &matrix,
            )?;
            let as_kept = D2D1_COLORMANAGEMENT_ALPHA_MODE_STRAIGHT.0 as u32;
            level.SetValue(
                D2D1_COLORMATRIX_PROP_ALPHA_MODE.0 as u32,
                D2D1_PROPERTY_TYPE_ENUM,
                &as_kept.to_ne_bytes(),
            )?;
            level.SetInput(0, light, true);
            both.SetInput(0, drawing, true);
            both.SetInput(1, &level.GetOutput()?, true);
            let solid = solid * self.opacity;
            let mix = [2.0 * much * solid, (1.0 - much) * solid, 0.0, 0.0];
            set_floats(
                &both,
                D2D1_ARITHMETICCOMPOSITE_PROP_COEFFICIENTS.0 as u32,
                D2D1_PROPERTY_TYPE_VECTOR4,
                &mix,
            )?;
            let size = drawing.GetSize();
            self.transforms.push(
                Matrix3x2::scale(r.w / size.width, r.h / size.height)
                    * Matrix3x2::translation(r.x, r.y)
                    * self.current(),
            );
            self.apply();
            dc.DrawImage(
                &both.GetOutput()?,
                None,
                None,
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
            self.transforms.pop();
            self.apply();
            both.SetInput(0, None, true);
            level.SetInput(0, None, true);
        }
        Ok(())
    }

    /// Shows the picture kept under `key` in `r`; `false` when there is
    /// none (yet).
    pub fn draw_kept(&mut self, key: u64, r: Rect) -> bool {
        let Some(bitmap) = with_cache(|cache| {
            let now = cache.frame;
            let (bitmap, used) = cache.kept.get_mut(&key)?;
            *used = now;
            Some(bitmap.clone())
        }) else {
            return false;
        };
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe {
            self.gpu.dc.DrawBitmap(
                &bitmap,
                Some(&d2d_rect(r)),
                self.opacity,
                windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        }
        true
    }

    /// Starts drawing what falls inside `r` into a picture to keep under
    /// `key`, until `end_keep`. `None` when it is kept already, or inside a
    /// clip, where it cannot be made.
    pub fn begin_keep(&mut self, key: u64, r: Rect) -> Option<Keep> {
        if !self.clips.is_empty()
            || r.w < 1.0
            || r.h < 1.0
            || with_cache(|cache| cache.kept.contains_key(&key))
        {
            return None;
        }
        let dc = self.gpu.dc.clone();
        let zoom = self.current().M11;
        // SAFETY: The bitmap is this device's; `end_keep` puts the previous
        // target back.
        unsafe {
            let (mut dpi_x, mut dpi_y) = (96.0, 96.0);
            dc.GetDpi(&mut dpi_x, &mut dpi_y);
            let scale = dpi_x / 96.0 * zoom;
            let bitmap = dc
                .CreateBitmap(
                    D2D_SIZE_U {
                        width: (r.w * scale).round().max(1.0) as u32,
                        height: (r.h * scale).round().max(1.0) as u32,
                    },
                    None,
                    0,
                    &D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: dpi_x,
                        dpiY: dpi_y,
                        bitmapOptions:
                            windows::Win32::Graphics::Direct2D::D2D1_BITMAP_OPTIONS_TARGET,
                        ..Default::default()
                    },
                )
                .ok()?;
            let previous = dc.GetTarget().ok()?;
            dc.SetTarget(&bitmap);
            dc.Clear(Some(&D2D1_COLOR_F::default()));
            self.transforms
                .push(Matrix3x2::translation(-r.x, -r.y) * Matrix3x2::scale(zoom, zoom));
            self.apply();
            let keep = Keep {
                key,
                bitmap,
                previous,
                tilted: self.tilted,
                opacity: self.opacity,
            };
            self.tilted = true;
            self.opacity = 1.0;
            Some(keep)
        }
    }

    pub fn end_keep(&mut self, keep: Keep) {
        self.transforms.pop();
        // SAFETY: Puts back the target `begin_keep` replaced.
        unsafe { self.gpu.dc.SetTarget(&keep.previous) };
        self.apply();
        self.tilted = keep.tilted;
        self.opacity = keep.opacity;
        with_cache(|cache| {
            let now = cache.frame;
            cache.kept.insert(keep.key, (keep.bitmap, now));
        });
    }

    /// Empties `r` (what was drawn there is gone), for a frame that only
    /// draws some parts again.
    pub fn wipe(&mut self, r: Rect) {
        self.clip(r);
        // SAFETY: Drawing between BeginDraw and EndDraw.
        unsafe { self.gpu.dc.Clear(Some(&D2D1_COLOR_F::default())) };
        self.unclip();
    }

    /// Scales what is drawn next by `scale` around `(cx, cy)`, until
    /// `pop_transform` (for drawing code that cannot be a closure).
    pub fn push_scale(&mut self, scale: f32, cx: f32, cy: f32) {
        let next = Matrix3x2::translation(-cx, -cy)
            * Matrix3x2::scale(scale, scale)
            * Matrix3x2::translation(cx, cy)
            * self.current();
        self.transforms.push(next);
        self.apply();
    }

    /// Like `push_scale`, with its own scale across (`sx`) and down (`sy`).
    pub fn push_scale_xy(&mut self, sx: f32, sy: f32, cx: f32, cy: f32) {
        let next = Matrix3x2::translation(-cx, -cy)
            * Matrix3x2::scale(sx, sy)
            * Matrix3x2::translation(cx, cy)
            * self.current();
        self.transforms.push(next);
        self.apply();
    }

    /// Undoes the last `push_scale`.
    pub fn pop_transform(&mut self) {
        self.transforms.pop();
        self.apply();
    }

    /// Draws `f` scaled by `scale` around `(cx, cy)`.
    pub fn scaled(&mut self, scale: f32, cx: f32, cy: f32, f: impl FnOnce(&mut Self)) {
        if (scale - 1.0).abs() < 0.001 {
            f(self);
            return;
        }
        let next = Matrix3x2::translation(-cx, -cy)
            * Matrix3x2::scale(scale, scale)
            * Matrix3x2::translation(cx, cy)
            * self.current();
        self.transforms.push(next);
        self.apply();
        f(self);
        self.transforms.pop();
        self.apply();
    }

    /// Draws `f` at `opacity` (multiplied with the current opacity).
    pub fn faded(&mut self, opacity: f32, f: impl FnOnce(&mut Self)) {
        let before = self.opacity;
        self.opacity *= opacity.clamp(0.0, 1.0);
        if self.opacity > 0.003 {
            f(self);
        }
        self.opacity = before;
    }
}

impl Drop for Painter<'_> {
    fn drop(&mut self) {
        while !self.clips.is_empty() {
            self.unclip();
        }
        // SAFETY: Leaves the context untransformed for the next frame.
        unsafe { self.gpu.dc.SetTransform(&Matrix3x2::identity()) };
    }
}

/// A widget being drawn for a turn in depth (see `Painter::begin_tilt`).
pub struct Tilt {
    bitmap: ID2D1Bitmap1,
    previous: windows::Win32::Graphics::Direct2D::ID2D1Image,
    rect: Rect,
    degrees: f32,
    pitch: f32,
}

/// The turn in depth of a widget in `r`, drawn at the origin.
fn turned(r: Rect, degrees: f32, pitch: f32) -> windows_numerics::Matrix4x4 {
    let (cx, cy) = (r.w / 2.0, r.h / 2.0);
    windows_numerics::Matrix4x4::translation(-cx, -cy, 0.0)
        * windows_numerics::Matrix4x4::rotation_y(degrees)
        * rotation_x(pitch)
        * windows_numerics::Matrix4x4::perspective_projection(r.w.max(r.h) * 1.6)
        * windows_numerics::Matrix4x4::translation(cx, cy, 0.0)
}

/// A turn of `degrees` around the horizontal axis (row vectors, as
/// Direct2D's): positive brings the top closer.
fn rotation_x(degrees: f32) -> windows_numerics::Matrix4x4 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    windows_numerics::Matrix4x4 {
        M11: 1.0,
        M12: 0.0,
        M13: 0.0,
        M14: 0.0,
        M21: 0.0,
        M22: cos,
        M23: -sin,
        M24: 0.0,
        M31: 0.0,
        M32: sin,
        M33: cos,
        M34: 0.0,
        M41: 0.0,
        M42: 0.0,
        M43: 0.0,
        M44: 1.0,
    }
}
