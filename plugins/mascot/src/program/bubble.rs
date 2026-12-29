//! What she says, in a speech bubble drawn like her: white, with her dark
//! contour.

use anyhow::Result;
use windows::Win32::Graphics::{
    Direct2D::{
        Common::{D2D_RECT_F, D2D_SIZE_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED},
        D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL, D2D1_DRAW_TEXT_OPTIONS_NONE,
        D2D1_SWEEP_DIRECTION_CLOCKWISE, ID2D1PathGeometry,
    },
    DirectWrite::{DWRITE_TEXT_METRICS, IDWriteTextLayout},
};
use windows_numerics::Vector2;

use super::{
    gpu::{Canvas, Gpu},
    paper::{Paper, Style, write},
};

/// In logical pixels.
const WIDEST: f32 = 230.0;
const SIDES: f32 = 14.0;
const ABOVE: f32 = 9.0;
const ROUND: f32 = 14.0;
const LINE: f32 = 2.0;
/// The tail: its height and half its width.
const TAIL: (f32, f32) = (11.0, 8.0);

/// A line of hers, measured.
pub struct Words {
    layout: IDWriteTextLayout,
    text: (f32, f32),
    scale: f32,
}

impl Words {
    pub fn new(gpu: &Gpu, text: &str, scale: f32) -> Result<Self> {
        let style = Style {
            font: "Rubik",
            size: 14.0,
            weight: 500.0,
            center: true,
            wrap: true,
        };
        let layout = write(gpu, text, style, (WIDEST, 400.0))?;
        // SAFETY: Plain DirectWrite calls.
        unsafe {
            let mut size = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut size)?;
            let text = (size.width.ceil() + 1.0, size.height.ceil());
            // Centred in what it takes, not in the widest it could.
            layout.SetMaxWidth(text.0)?;
            Ok(Self {
                layout,
                text,
                scale,
            })
        }
    }

    /// Its size, in pixels.
    pub fn size(&self) -> (u32, u32) {
        let w = self.text.0 + 2.0 * (SIDES + LINE);
        let h = self.text.1 + 2.0 * (ABOVE + LINE) + TAIL.0;
        (
            (w * self.scale).ceil() as u32,
            (h * self.scale).ceil() as u32,
        )
    }

    /// Paints it, its tail pointing down at `tail` (0–1 of its width).
    pub fn draw(&self, gpu: &Gpu, canvas: &Canvas, tail: f32) -> Result<()> {
        let color = |r, g, b| [r, g, b, 1.0];
        Paper::draw(gpu, canvas, self.scale, |paper| {
            let white = paper.brush(color(1.0, 1.0, 1.0))?;
            let dark = paper.brush(color(0.149, 0.102, 0.137))?;
            let shape = self.shape(gpu, tail)?;
            // SAFETY: Between BeginDraw and EndDraw, with this device's own.
            unsafe {
                gpu.dc.FillGeometry(&shape, &white, None);
                gpu.dc.DrawGeometry(&shape, &dark, LINE, None);
                gpu.dc.DrawTextLayout(
                    Vector2 {
                        X: LINE + SIDES,
                        Y: LINE + ABOVE,
                    },
                    &self.layout,
                    &dark,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            Ok(())
        })
    }

    fn shape(&self, gpu: &Gpu, tail: f32) -> Result<ID2D1PathGeometry> {
        let half = LINE / 2.0;
        let r = D2D_RECT_F {
            left: half,
            top: half,
            right: self.text.0 + 2.0 * (SIDES + LINE) - half,
            bottom: self.text.1 + 2.0 * (ABOVE + LINE) - half,
        };
        let round = ROUND.min((r.bottom - r.top) / 2.0);
        let at = |x: f32, y: f32| Vector2 { X: x, Y: y };
        let x = (r.left + (r.right - r.left) * tail)
            .clamp(r.left + round + TAIL.1, r.right - round - TAIL.1);
        // SAFETY: The sink is closed before the geometry is used.
        unsafe {
            let shape = gpu.factory.CreatePathGeometry()?;
            let sink = shape.Open()?;
            let corner = |x: f32, y: f32| {
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: at(x, y),
                    size: D2D_SIZE_F {
                        width: round,
                        height: round,
                    },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
            };
            sink.BeginFigure(at(r.left + round, r.top), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(at(r.right - round, r.top));
            corner(r.right, r.top + round);
            sink.AddLine(at(r.right, r.bottom - round));
            corner(r.right - round, r.bottom);
            sink.AddLine(at(x + TAIL.1, r.bottom));
            sink.AddLine(at(x, r.bottom + TAIL.0 - half));
            sink.AddLine(at(x - TAIL.1, r.bottom));
            sink.AddLine(at(r.left + round, r.bottom));
            corner(r.left, r.bottom - round);
            sink.AddLine(at(r.left, r.top + round));
            corner(r.left + round, r.top);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            Ok(shape.into())
        }
    }
}
