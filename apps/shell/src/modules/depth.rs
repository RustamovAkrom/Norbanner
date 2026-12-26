//! Widgets in depth: behind what stands out in the wallpaper, as the time on
//! a phone's lock screen; and the brush the user chooses that front with.

use norbanner_core::geom::Rect;
use norbanner_shell::subject::{Choice, Stroke, Subject};
use norbanner_theme::Color;

use crate::{
    actions::{Action, Desk, Pick},
    icons,
    render::paint::TextStyle,
    strings::{text, word},
    ui::Ui,
};

/// How far looking for a wallpaper's front has gone.
#[derive(Default)]
pub struct Search {
    /// A worker is on it.
    pub busy: bool,
    /// Changes with each choice of the user's.
    pub version: u32,
    /// The choice the one found follows.
    pub found: u32,
}

/// The front of the wallpaper being painted by hand.
pub struct Brush {
    /// The screen whose wallpaper it is.
    pub screen: u32,
    /// It paints the front, or the back.
    pub front: bool,
    /// It reaches the edges of what it touches.
    pub fit: bool,
    /// Its width, as a fraction of the picture's.
    pub size: f32,
    /// The stroke being painted.
    pub stroke: Option<Stroke>,
    /// Those the picture does not show yet.
    pub fresh: Vec<Stroke>,
    /// What was chosen before each change, to undo it.
    pub before: Vec<Choice>,
    /// Opened on its own, not while editing the desktop: done with it, the
    /// desktop is as it was.
    pub alone: bool,
    /// Where the tools are held from, while they are moved.
    pub held: Option<(f32, f32)>,
}

impl Default for Brush {
    fn default() -> Self {
        Self {
            screen: 0,
            front: true,
            fit: true,
            size: 0.025,
            stroke: None,
            fresh: Vec::new(),
            before: Vec::new(),
            alone: false,
            held: None,
        }
    }
}

impl Brush {
    /// Makes it wider or narrower, a step at a time.
    pub fn resize(&mut self, steps: i32) {
        self.size = (self.size * 1.25_f32.powi(steps)).clamp(0.004, 0.2);
    }
}

/// The cut out subject of the wallpaper with this number, in the pictures'
/// cache.
pub fn subject_key(number: u32) -> u64 {
    crate::state::image_key(&format!("desk-subject:{number}"))
}

/// How a picture of `size` covers `bounds`: its scale, and where it starts.
fn laid((w, h): (u32, u32), bounds: Rect) -> (f32, f32, f32) {
    let (w, h) = (w as f32, h as f32);
    let scale = (bounds.w / w).max(bounds.h / h);
    let x = bounds.x + (bounds.w - w * scale) / 2.0;
    let y = bounds.y + (bounds.h - h * scale) / 2.0;
    (scale, x, y)
}

/// The place in the picture, from 0 to 1 both ways, under `at`.
pub fn in_picture(size: (u32, u32), bounds: Rect, at: (f32, f32)) -> [f32; 2] {
    let (scale, x, y) = laid(size, bounds);
    [
        (at.0 - x) / (size.0 as f32 * scale),
        (at.1 - y) / (size.1 as f32 * scale),
    ]
}

/// Why a widget at `r` with its depth on shows none, as a word's key.
pub fn note(ui: &Ui, r: Rect, bounds: Rect) -> Option<&'static str> {
    if !crate::ui::still_wallpaper(ui.config, ui.state) {
        return Some("depth_moving");
    }
    let Some((number, _)) = &ui.state.wallpaper else {
        return Some("depth_missing");
    };
    match &ui.state.subject {
        Some((of, Some(subject))) if of == number => {
            (!subject_under(subject, r, bounds)).then_some("depth_apart")
        }
        Some((of, None)) if of == number => Some("depth_none"),
        _ => Some("depth_wait"),
    }
}

/// Whether any of `subject`, its picture laid over `bounds`, falls in `r`.
fn subject_under(subject: &Subject, r: Rect, bounds: Rect) -> bool {
    const LOOKS: usize = 24;
    let (iw, ih) = (subject.width as f32, subject.height as f32);
    let (scale, ox, oy) = laid((subject.width, subject.height), bounds);
    (0..LOOKS * LOOKS).any(|n| {
        let along = |n: usize| (n as f32 + 0.5) / LOOKS as f32;
        let x = (r.x + r.w * along(n % LOOKS) - ox) / scale;
        let y = (r.y + r.h * along(n / LOOKS) - oy) / scale;
        (0.0..iw).contains(&x) && (0.0..ih).contains(&y) && subject.is_at(x as usize, y as usize)
    })
}

/// The wallpaper's subject again over `r`, exactly where the wallpaper (over
/// `bounds`) has it: what was drawn there ends up behind it.
pub fn subject_over(ui: &mut Ui, r: Rect, bounds: Rect) {
    if let (Some((of, Some(subject))), Some((number, wall))) =
        (&ui.state.subject, &ui.state.wallpaper)
        && of == number
    {
        ui.p.image_part_of(
            subject_key(*number),
            (subject.width, subject.height),
            subject.part,
            || subject.cut_out(wall),
            bounds,
            r,
        );
    }
}

/// The wallpaper with its back darkened, the strokes and the brush: what the
/// desktop shows while the front is chosen by hand.
pub fn draw(ui: &mut Ui, bounds: Rect, safe: Rect, brush: &Brush) {
    super::widgets::wallpaper(ui, bounds);
    ui.p.rect(bounds, 0.0, Color::rgba(0.0, 0.0, 0.0, 0.62));
    subject_over(ui, bounds, bounds);
    let Some((_, wall)) = ui.state.wallpaper.clone() else {
        return;
    };
    let size = (wall.width, wall.height);
    let (scale, x, y) = laid(size, bounds);
    let (w, h) = (size.0 as f32 * scale, size.1 as f32 * scale);
    let colour = |front: bool| {
        if front {
            Color::rgba(0.25, 0.9, 0.55, 1.0)
        } else {
            Color::rgba(1.0, 0.35, 0.35, 1.0)
        }
    };
    for (stroke, strength) in brush
        .fresh
        .iter()
        .map(|s| (s, 0.35))
        .chain(brush.stroke.iter().map(|s| (s, 0.6)))
    {
        let c = colour(stroke.front).with_alpha(strength);
        let at = |p: &[f32; 2]| (x + p[0] * w, y + p[1] * h);
        match stroke.points.as_slice() {
            [one] => {
                let (cx, cy) = at(one);
                ui.p.circle(cx, cy, stroke.size * w / 2.0, c);
            }
            points => {
                let points: Vec<_> = points.iter().map(at).collect();
                ui.p.polyline(&points, stroke.size * w, c);
            }
        }
    }
    let first = ui.hits.len();
    toolbar(ui, bounds, safe, brush);
    // The brush, where it is not over a button.
    if let Some((px, py)) = ui.pointer
        && !ui.hits[first..].iter().any(|hit| hit.rect.contains(px, py))
    {
        let side = brush.size * w;
        let ring = |by: f32| {
            let side = side + by * 2.0;
            Rect::new(px - side / 2.0, py - side / 2.0, side, side)
        };
        ui.p.outline(
            ring(1.0),
            side / 2.0 + 1.0,
            1.0,
            Color::rgba(0.0, 0.0, 0.0, 0.6),
        );
        ui.p.outline(ring(0.0), side / 2.0, 1.6, colour(brush.front));
    }
}

/// What a tool shows as its icon.
#[derive(Clone, Copy)]
enum Mark {
    Icon(char),
    /// An arrow turning back.
    Back,
    /// A sign of the text's own.
    Sign(&'static str),
}

/// A tool of the brush.
struct Tool {
    mark: Mark,
    name: &'static str,
    on: bool,
    pick: Pick,
}

fn tools(brush: &Brush) -> [Tool; 9] {
    let tool = |mark, name, on, pick| Tool {
        mark,
        name,
        on,
        pick,
    };
    let (paints, fits) = (brush.front, brush.fit);
    [
        tool(
            Mark::Icon(icons::BRUSH),
            word("brush_front"),
            paints,
            Pick::Front(true),
        ),
        tool(
            Mark::Icon(icons::WALLPAPER),
            word("brush_back"),
            !paints,
            Pick::Front(false),
        ),
        tool(
            Mark::Sign("−"),
            word("brush_size_less"),
            false,
            Pick::Size(-1),
        ),
        tool(
            Mark::Sign("+"),
            word("brush_size_more"),
            false,
            Pick::Size(1),
        ),
        tool(
            Mark::Icon(icons::SCREENSHOT_REGION),
            word("brush_fit"),
            fits,
            Pick::Fit,
        ),
        tool(Mark::Back, word("brush_undo"), false, Pick::Undo),
        tool(
            Mark::Icon(icons::RESTART_ALT),
            word("depth_auto"),
            false,
            Pick::Auto,
        ),
        tool(
            Mark::Icon(icons::DELETE),
            word("brush_clear"),
            false,
            Pick::Clear,
        ),
        tool(Mark::Icon(icons::CHECK), text().desk_done, true, Pick::Done),
    ]
}

/// The brush's tools in a column, where the user left it (at the left at
/// first): with their names, or only their icons.
fn toolbar(ui: &mut Ui, bounds: Rect, safe: Rect, brush: &Brush) {
    const GAP: f32 = 8.0;
    const PAD: f32 = 12.0;
    /// The strip it is moved by.
    const HEAD: f32 = 26.0;
    const HINT: f32 = 60.0;
    let p = *ui.pal;
    let desktop = &ui.config.desktop;
    let (compact, x, y) = (desktop.tools_compact, desktop.tools_x, desktop.tools_y);
    let tools = tools(brush);
    let style = TextStyle::new(13.0).weight(600.0);
    // The brush's sizes share a row when there is room; compact, the button
    // that shows the names has one of its own.
    let rows = if compact { 10.0 } else { 8.0 };
    let hint = if compact { 0.0 } else { HINT };
    // Shorter on a low screen, so that all of them fit.
    let around = PAD * 2.0 + HEAD + hint + GAP * rows;
    let high = ((safe.h - 16.0 - around) / rows).clamp(20.0, 40.0);
    let wide = if compact {
        high.max(32.0)
    } else {
        tools
            .iter()
            .filter(|tool| !matches!(tool.mark, Mark::Sign(_)))
            .fold(164.0, |most: f32, tool| {
                most.max(ui.p.measure(tool.name, style).0 + 72.0)
            })
    };
    let (w, h) = (wide + PAD * 2.0, around + high * rows);
    let (x, y) = if x < 0.0 || y < 0.0 {
        (safe.x + 16.0, safe.y + (safe.h - h) / 2.0)
    } else {
        (bounds.x + x * bounds.w, bounds.y + y * bounds.h)
    };
    let bar = Rect::new(
        x.clamp(safe.x, (safe.right() - w).max(safe.x)),
        y.clamp(safe.y, (safe.bottom() - h).max(safe.y)),
        w,
        h,
    );
    let round = high / 2.0 + PAD;
    ui.p.glow(bar, round, Color::rgba(0.0, 0.0, 0.0, 0.4), 16.0);
    super::widgets::liquid_glass(ui, bar, round, bounds);
    // Nearly solid: the shade around it would show through.
    ui.p.rect(bar, round, p.solid(p.surface_container).with_alpha(0.94));
    // A press between the tools paints nothing: it moves them.
    ui.click(bar, Action::Desk(Desk::Pick(Pick::Hold)));
    let (cx, top) = (bar.center().0, bar.y + PAD);
    for n in 0..6 {
        let (column, row) = ((n % 3) as f32 - 1.0, (n / 3) as f32);
        ui.p.circle(
            cx + column * 7.0,
            top + 6.0 + row * 7.0,
            1.8,
            p.on_surface_variant,
        );
    }
    let mut y = top + HEAD;
    if compact {
        let r = Rect::new(bar.x + PAD, y, wide, high);
        let pick = Pick::Compact;
        let hovered = ui.button(r, high / 2.0, p.on_surface, Action::Desk(Desk::Pick(pick)));
        let (x, y_mid) = r.center();
        let c = p.on_surface_variant;
        ui.p.icon(icons::CHEVRON_RIGHT, x, y_mid, 20.0, 1.0, c);
        if hovered {
            tip(ui, bounds, bar, r, word("tools_expand"));
        }
        y += high + GAP;
    } else {
        let r = Rect::new(bar.right() - PAD - 26.0, top - 5.0, 26.0, 26.0);
        ui.icon_button(
            r,
            icons::CHEVRON_LEFT,
            20.0,
            1.0,
            None,
            p.on_surface_variant,
            Action::Desk(Desk::Pick(Pick::Compact)),
        );
        let waiting = ui.state.subject.is_none();
        ui.p.text(
            word(if waiting { "depth_wait" } else { "brush_hint" }),
            Rect::new(bar.x + PAD + 4.0, y, wide - 8.0, HINT),
            TextStyle::new(11.5).weight(500.0).wrap(),
            p.on_surface_variant,
        );
        y += HINT + GAP;
    }
    for tool in tools {
        let sign = matches!(tool.mark, Mark::Sign(_));
        let second = matches!(tool.pick, Pick::Size(1..));
        let (mut r, mut below) = (Rect::new(bar.x + PAD, y, wide, high), true);
        if sign && !compact {
            r.w = (wide - GAP) / 2.0;
            r.x += if second { r.w + GAP } else { 0.0 };
            below = second;
        }
        let (bg, fg) = if tool.on {
            (p.primary, p.on_primary)
        } else {
            (p.on_surface.with_alpha(0.08), p.on_surface)
        };
        ui.p.rect(r, high / 2.0, bg);
        let hovered = ui.button(r, high / 2.0, fg, Action::Desk(Desk::Pick(tool.pick)));
        let (cx, cy) = r.center();
        let named = !compact && !sign;
        mark(ui, tool.mark, if named { r.x + 22.0 } else { cx }, cy, fg);
        if named {
            // Between the icon and as much at the other side.
            ui.p.text(tool.name, r.inset_xy(34.0, 0.0), style.center(), fg);
        } else if hovered {
            tip(ui, bounds, bar, r, tool.name);
        }
        if below {
            y += high + GAP;
        }
    }
}

fn mark(ui: &mut Ui, mark: Mark, cx: f32, cy: f32, c: Color) {
    match mark {
        Mark::Icon(glyph) => ui.p.icon(glyph, cx, cy, 18.0, 1.0, c),
        Mark::Sign(sign) => {
            let r = Rect::new(cx - 12.0, cy - 12.0, 24.0, 24.0);
            let style = TextStyle::new(16.0).weight(600.0).center();
            ui.p.text(sign, r, style, c);
        }
        Mark::Back => {
            let at = |x: f32, y: f32| (cx + x, cy + y);
            ui.p.polyline(&[at(-2.5, -6.5), at(-6.0, -3.0), at(-2.5, 0.5)], 1.8, c);
            let mut turn = vec![at(-6.0, -3.0), at(1.5, -3.0)];
            turn.extend((1..=12).map(|n| {
                let angle = n as f32 / 12.0 * std::f32::consts::PI;
                at(1.5 + 4.2 * angle.sin(), 1.2 - 4.2 * angle.cos())
            }));
            turn.push(at(-3.0, 5.4));
            ui.p.polyline(&turn, 1.8, c);
        }
    }
}

/// The name of the tool at `r` beside the tools, on the side with room.
fn tip(ui: &mut Ui, bounds: Rect, bar: Rect, r: Rect, name: &str) {
    let p = *ui.pal;
    let style = TextStyle::new(12.5).weight(600.0);
    let w = ui.p.measure(name, style).0 + 24.0;
    let x = if bar.right() + 8.0 + w > bounds.right() {
        bar.x - 8.0 - w
    } else {
        bar.right() + 8.0
    };
    let at = Rect::new(x, r.center().1 - 15.0, w, 30.0);
    ui.p.rect(at, 15.0, p.solid(p.surface_container).with_alpha(0.96));
    ui.p.text(name, at, style.center(), p.on_surface);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_is_placed_in_the_picture() {
        // A picture wider than the screen, cut at both sides.
        let bounds = Rect::new(0.0, 0.0, 100.0, 100.0);
        assert_eq!(in_picture((400, 200), bounds, (50.0, 50.0)), [0.5, 0.5]);
        assert_eq!(in_picture((400, 200), bounds, (0.0, 0.0)), [0.25, 0.0]);
        assert_eq!(in_picture((400, 200), bounds, (100.0, 100.0)), [0.75, 1.0]);
    }

    #[test]
    fn the_brush_keeps_a_usable_size() {
        let mut brush = Brush::default();
        brush.resize(100);
        assert_eq!(brush.size, 0.2);
        brush.resize(-100);
        assert_eq!(brush.size, 0.004);
    }

    #[test]
    fn the_subject_is_found_where_it_shows() {
        // On the right half of a picture as wide as the screen's half.
        let Some(subject) = Subject::from_shape(100, 100, |x, _| x > 0.5) else {
            panic!("no subject");
        };
        let bounds = Rect::new(0.0, 0.0, 200.0, 100.0);
        let under = |x| subject_under(&subject, Rect::new(x, 20.0, 60.0, 40.0), bounds);
        assert!(!under(10.0));
        assert!(under(120.0));
    }
}
