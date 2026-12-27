//! More looks for the desktop clock: flip cards, neon, the time in words,
//! rings, LED dots, an orbit, a big gradient, a retro LCD and hollow
//! outlined numbers, or huge ones. Each can go in two pieces, its hours and
//! its minutes. The date is a widget of its own ([`date_widget`]).
//! Any of them can have the wallpaper's subject over it.

use std::f32::consts::{PI, TAU};

use norbanner_config::Widget;
use norbanner_core::geom::Rect;
use norbanner_theme::Color;

use crate::{
    render::paint::TextStyle,
    state::{Clock, format_date},
    ui::Ui,
};

/// Seconds a flip card takes to turn.
const FLIP: f32 = 0.6;

/// Draws `widget` in one of these looks; false when its style is not one.
pub fn draw(ui: &mut Ui, widget: &Widget, r: Rect, main: Color) -> bool {
    match widget.style.as_str() {
        "flip" => flip(ui, widget, r, main),
        "neon" => neon(ui, widget, r, main),
        "words" => words(ui, widget, r, main),
        "rings" => rings(ui, widget, r, main),
        "dots" => dots(ui, widget, r, main),
        "orbit" => orbit(ui, widget, r, main),
        "gradient" => gradient(ui, widget, r, main),
        "lcd" => lcd(ui, widget, r, main),
        "outline" => outline(ui, widget, r, main),
        _ => return false,
    }
    true
}

/// Whether a flip clock has a card turning now or about to (it needs
/// frames then): every second when it shows seconds, otherwise around the
/// change of minute.
pub fn flipping(widget: &Widget) -> bool {
    if widget.style != "flip" {
        return false;
    }
    let (clock, ms) = Clock::now_ms();
    widget.shows("seconds") || clock.second >= 59 || (clock.second == 0 && ms < 800)
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::rgba(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

fn white(a: f32) -> Color {
    Color::rgba(1.0, 1.0, 1.0, a)
}

pub fn black(a: f32) -> Color {
    Color::rgba(0.0, 0.0, 0.0, a)
}

fn twelve(ui: &Ui) -> bool {
    ui.config.services.use_twelve_hour_clock
}

/// The time as text: `10:15`, or `10:15:42` with the seconds; only `10`
/// or `15` (`15:42`) for a clock whose hours and minutes are apart.
fn time_text(ui: &Ui, widget: &Widget, c: &Clock) -> String {
    piece_text(widget, c, twelve(ui)).unwrap_or_else(|| whole_time(ui, widget, c))
}

/// The hours or the minutes alone, while one is drawn apart.
pub fn piece_text(widget: &Widget, c: &Clock, twelve: bool) -> Option<String> {
    match widget.piece {
        1 => Some(c.hour_text(twelve)),
        2 if widget.shows("seconds") => Some(format!("{:02}:{:02}", c.minute, c.second)),
        2 => Some(format!("{:02}", c.minute)),
        _ => None,
    }
}

fn whole_time(ui: &Ui, widget: &Widget, c: &Clock) -> String {
    if widget.shows("seconds") {
        format!(
            "{}:{:02}:{:02}",
            c.hour_text(twelve(ui)),
            c.minute,
            c.second
        )
    } else {
        format!("{}:{:02}", c.hour_text(twelve(ui)), c.minute)
    }
}

// ---- flip ----------------------------------------------------------------

/// A card of a flip clock showing `digit`: dark see-through glass, a
/// touch of the theme's colour, a faint rim and a light digit.
fn face(ui: &mut Ui, card: Rect, digit: char, style: TextStyle, main: Color) {
    let radius = card.w * 0.12;
    let top = mix(Color::rgba(0.1, 0.1, 0.13, 0.5), main, 0.12);
    let bottom = mix(Color::rgba(0.03, 0.03, 0.05, 0.68), main, 0.06);
    ui.p.rect_vgradient(card, radius, top, bottom);
    ui.p.outline(card, radius, 1.0, white(0.1));
    ui.p.text(
        &digit.to_string(),
        card,
        style,
        mix(white(0.95), main, 0.12),
    );
}

fn flip(ui: &mut Ui, widget: &Widget, r: Rect, main: Color) {
    let (now, ms) = Clock::now_ms();
    let seconds = widget.shows("seconds");
    let twelve = twelve(ui);
    let total = now.hour * 3600 + now.minute * 60 + now.second;
    let earlier = (total + 86_399) % 86_400;
    let before = Clock {
        hour: earlier / 3600,
        minute: earlier / 60 % 60,
        second: earlier % 60,
        ..now
    };
    let digits = |c: &Clock| -> Vec<char> {
        if let Some(piece) = piece_text(widget, c, twelve) {
            return piece.chars().filter(char::is_ascii_digit).collect();
        }
        let mut text = format!("{}{:02}", c.hour_text(twelve), c.minute);
        if seconds {
            text.push_str(&format!("{:02}", c.second));
        }
        text.chars().collect()
    };
    let (new, old) = (digits(&now), digits(&before));
    let turned = ms as f32 / 1000.0 / FLIP;

    let pairs = new.len() / 2;
    // Cards in pairs, a little apart; the pairs further apart.
    let units = pairs as f32 * 2.08 + (pairs as f32 - 1.0) * 0.3;
    let cw = (r.h * 0.72 * 0.95).min(r.w / units);
    let ch = cw / 0.72;
    let width = cw * units;
    let top = r.y + (r.h - ch) / 2.0;
    let style = TextStyle::new(ch * 0.74)
        .weight(800.0)
        .center()
        .face(&widget.font);
    let mut x = r.x + (r.w - width) / 2.0;
    for (i, (&now_digit, &old_digit)) in new.iter().zip(&old).enumerate() {
        let card = Rect::new(x, top, cw, ch);
        let (cx, mid) = (card.x + cw / 2.0, card.y + ch / 2.0);
        let upper = Rect::new(card.x, card.y, cw, ch / 2.0);
        let lower = Rect::new(card.x, mid, cw, ch / 2.0);
        // A soft shadow under it.
        ui.p.glow(
            Rect::new(card.x + 3.0, card.y + 6.0, cw - 6.0, ch - 4.0),
            cw * 0.12,
            black(0.25),
            cw * 0.12,
        );
        if now_digit != old_digit && turned < 1.0 {
            // The flap: the old top folds down to the middle, then the new
            // bottom unfolds from it, darker while edge-on.
            let (half, digit, open) = if turned < 0.5 {
                (upper, old_digit, (turned / 0.5 * PI / 2.0).cos())
            } else {
                (lower, now_digit, ((turned - 0.5) / 0.5 * PI / 2.0).sin())
            };
            // Behind it: the new digit's top and the old one's bottom, only
            // where the flap does not cover them (the glass is see-through).
            let covered = ch / 2.0 * open;
            let (top_shown, bottom_shown) = if turned < 0.5 {
                (Rect::new(card.x, card.y, cw, ch / 2.0 - covered), lower)
            } else {
                (
                    upper,
                    Rect::new(card.x, mid + covered, cw, ch / 2.0 - covered),
                )
            };
            for (shown, digit) in [(top_shown, now_digit), (bottom_shown, old_digit)] {
                if shown.h > 0.5 {
                    ui.p.clip(shown);
                    face(ui, card, digit, style, main);
                    ui.p.unclip();
                }
            }
            ui.p.push_scale_xy(1.0, open.max(0.001), cx, mid);
            ui.p.clip(half);
            face(ui, card, digit, style, main);
            ui.p.rect(half, 0.0, black(0.35 * (1.0 - open)));
            ui.p.unclip();
            ui.p.pop_transform();
        } else {
            face(ui, card, now_digit, style, main);
        }
        // The split across the middle, and the hinges at its ends.
        ui.p.rect(Rect::new(card.x, mid - 1.0, cw, 2.0), 0.0, black(0.6));
        for hinge_x in [card.x - 1.5, card.right() - 2.5] {
            ui.p.rect(
                Rect::new(hinge_x, mid - ch * 0.06, 4.0, ch * 0.12),
                2.0,
                mix(Color::rgba(0.22, 0.22, 0.26, 1.0), main, 0.2),
            );
        }
        // A light on the top edge.
        ui.p.rect(
            Rect::new(card.x + cw * 0.15, card.y + 1.0, cw * 0.7, 1.0),
            0.5,
            white(0.25),
        );
        x += cw + if i % 2 == 1 { cw * 0.3 } else { cw * 0.08 };
    }
}

// ---- neon ----------------------------------------------------------------

fn neon(ui: &mut Ui, widget: &Widget, r: Rect, main: Color) {
    let c = ui.state.clock;
    let time = time_text(ui, widget, &c);
    let size = (r.h * 0.5).min(r.w / (time.len() as f32 * 0.56));
    let at = Rect::new(r.x, r.y + (r.h - size * 1.2) / 2.0, r.w, size * 1.2);
    let style = TextStyle::new(size)
        .weight(500.0)
        .center()
        .face(&widget.font);
    neon_text(ui, &time, at, style, main);
}

/// `text` as a neon tube lit in `main`.
pub fn neon_text(ui: &mut Ui, text: &str, at: Rect, style: TextStyle, main: Color) {
    let size = style.size;
    // The glow: the words again, faint, all around them.
    for (reach, alpha) in [
        (size * 0.09, 0.07),
        (size * 0.05, 0.12),
        (size * 0.02, 0.22),
    ] {
        for k in 0..8 {
            let a = k as f32 / 8.0 * TAU;
            ui.p.text(
                text,
                at.offset(a.cos() * reach, a.sin() * reach),
                style,
                main.with_alpha(alpha),
            );
        }
    }
    ui.p.text(text, at, style, mix(main, white(1.0), 0.72));
}

// ---- words ---------------------------------------------------------------

const GRID_ES: [&str; 10] = [
    "ESONELASUNA",
    "DOSITRESORE",
    "CUATROCINCO",
    "SEISASIETEN",
    "OCHONUEVEPM",
    "LADIEZSONCE",
    "DOCELYMENOS",
    "OVEINTEDIEZ",
    "VEINTICINCO",
    "MEDIACUARTO",
];

const GRID_EN: [&str; 10] = [
    "ITLISASAMPM",
    "ACQUARTERDC",
    "TWENTYFIVEX",
    "HALFSTENFTO",
    "PASTERUNINE",
    "ONESIXTHREE",
    "FOURFIVETWO",
    "EIGHTELEVEN",
    "SEVENTWELVE",
    "TENSEOCLOCK",
];

/// The words lit for `hour:minute` in Spanish: (row, first, last column).
fn lit_es(hour: u32, minute: u32) -> Vec<(usize, usize, usize)> {
    let five = minute / 5 * 5;
    let (hour, before, minutes) = if five > 30 {
        (hour + 1, true, 60 - five)
    } else {
        (hour, false, five)
    };
    let hour = match hour % 12 {
        0 => 12,
        h => h,
    };
    let mut lit = if hour == 1 {
        vec![(0, 0, 1), (0, 5, 6), (0, 8, 10)]
    } else {
        vec![(0, 1, 3), (0, 5, 7)]
    };
    lit.extend(match hour {
        2 => Some((1, 0, 2)),
        3 => Some((1, 4, 7)),
        4 => Some((2, 0, 5)),
        5 => Some((2, 6, 10)),
        6 => Some((3, 0, 3)),
        7 => Some((3, 5, 9)),
        8 => Some((4, 0, 3)),
        9 => Some((4, 4, 8)),
        10 => Some((5, 2, 5)),
        11 => Some((5, 7, 10)),
        12 => Some((6, 0, 3)),
        _ => None,
    });
    if minutes > 0 {
        lit.push(if before { (6, 6, 10) } else { (6, 5, 5) });
        lit.extend(match minutes {
            5 => Some((8, 6, 10)),
            10 => Some((7, 7, 10)),
            15 => Some((9, 5, 10)),
            20 => Some((7, 1, 6)),
            25 => Some((8, 0, 10)),
            30 => Some((9, 0, 4)),
            _ => None,
        });
    }
    lit
}

/// The words lit for `hour:minute` in English.
fn lit_en(hour: u32, minute: u32) -> Vec<(usize, usize, usize)> {
    let five = minute / 5 * 5;
    let (hour, to, minutes) = if five > 30 {
        (hour + 1, true, 60 - five)
    } else {
        (hour, false, five)
    };
    let hour = match hour % 12 {
        0 => 12,
        h => h,
    };
    let mut lit = vec![(0, 0, 1), (0, 3, 4)];
    match minutes {
        0 => lit.push((9, 5, 10)),
        5 => lit.push((2, 6, 9)),
        10 => lit.push((3, 5, 7)),
        15 => lit.extend([(1, 0, 0), (1, 2, 8)]),
        20 => lit.push((2, 0, 5)),
        25 => lit.extend([(2, 0, 5), (2, 6, 9)]),
        _ => lit.push((3, 0, 3)),
    }
    if minutes > 0 {
        lit.push(if to { (3, 9, 10) } else { (4, 0, 3) });
    }
    lit.push(match hour {
        1 => (5, 0, 2),
        2 => (6, 8, 10),
        3 => (5, 6, 10),
        4 => (6, 0, 3),
        5 => (6, 4, 7),
        6 => (5, 3, 5),
        7 => (8, 0, 4),
        8 => (7, 0, 4),
        9 => (4, 7, 10),
        10 => (9, 0, 2),
        11 => (7, 5, 10),
        _ => (8, 5, 10),
    });
    lit
}

/// Whether lit letters tell the minutes (`QUARTER PAST`, `Y CUARTO`), not
/// the hour.
fn tells_minutes(spanish: bool, (row, from, _): (usize, usize, usize)) -> bool {
    if spanish {
        row > 6 || (row == 6 && from >= 5)
    } else {
        matches!(row, 1..=3) || (row == 4 && from == 0)
    }
}

/// The rows of the grid a piece of the clock needs: all of them for the
/// whole time, or those with its hours or its minutes.
fn rows_of(spanish: bool, piece: u8) -> Vec<usize> {
    match (piece, spanish) {
        (1, true) => (0..=6).collect(),
        (2, true) => (6..=9).collect(),
        (1, false) => std::iter::once(0).chain(4..=9).collect(),
        (2, false) => (1..=4).collect(),
        _ => (0..10).collect(),
    }
}

fn words(ui: &mut Ui, widget: &Widget, r: Rect, main: Color) {
    let c = ui.state.clock;
    let spanish = crate::strings::language() == 1;
    let (grid, mut lit) = if spanish {
        (GRID_ES, lit_es(c.hour, c.minute))
    } else {
        (GRID_EN, lit_en(c.hour, c.minute))
    };
    if widget.piece != 0 {
        lit.retain(|&word| tells_minutes(spanish, word) == (widget.piece == 2));
    }
    let rows = rows_of(spanish, widget.piece);
    let height = rows.len() as f32;
    let cell = (r.w / 11.0).min(r.h / (height + 0.6));
    let x0 = r.x + (r.w - cell * 11.0) / 2.0;
    let y0 = r.y + (r.h - cell * height) / 2.0;
    let style = TextStyle::new(cell * 0.62)
        .weight(650.0)
        .center()
        .face(&widget.font);
    let off = ui.pal.on_surface.with_alpha(0.14);
    for (line, row) in rows.into_iter().enumerate() {
        for (col, letter) in grid[row].chars().enumerate() {
            let on = lit
                .iter()
                .any(|&(r, from, to)| r == row && (from..=to).contains(&col));
            let at = Rect::new(x0 + col as f32 * cell, y0 + line as f32 * cell, cell, cell);
            if on {
                ui.p.text(
                    &letter.to_string(),
                    at.offset(0.0, 1.0),
                    style,
                    main.with_alpha(0.35),
                );
            }
            ui.p.text(&letter.to_string(), at, style, if on { main } else { off });
        }
    }
    if widget.piece == 1 {
        return;
    }
    // The minutes between the fives: a dot each, in the corners.
    let extra = c.minute % 5;
    let d = cell * 0.12;
    let corners = [
        (x0 - cell * 0.2, y0 - cell * 0.2),
        (x0 + cell * 11.2, y0 - cell * 0.2),
        (x0 + cell * 11.2, y0 + cell * (height + 0.2)),
        (x0 - cell * 0.2, y0 + cell * (height + 0.2)),
    ];
    for (k, (x, y)) in corners.into_iter().enumerate() {
        let on = (k as u32) < extra;
        ui.p.circle(x, y, d, if on { main } else { off });
    }
}

// ---- rings ---------------------------------------------------------------

fn rings(ui: &mut Ui, widget: &Widget, r: Rect, main: Color) {
    let c = ui.state.clock;
    let p = *ui.pal;
    let alone = widget.piece != 0;
    let radius = (r.h / 2.0).min(r.w * if alone { 0.5 } else { 0.27 });
    let cx = if alone { r.center().0 } else { r.x + radius };
    let cy = r.y + r.h / 2.0;
    let width = radius * 0.15;
    let seconds = c.second as f32;
    let minutes = c.minute as f32 + seconds / 60.0;
    let hours = (c.hour % 12) as f32 + minutes / 60.0;
    let mut rings = match widget.piece {
        1 => vec![(hours / 12.0, main)],
        2 => vec![(minutes / 60.0, p.tertiary)],
        _ => vec![(hours / 12.0, main), (minutes / 60.0, p.tertiary)],
    };
    if widget.shows("seconds") && widget.piece != 1 {
        rings.push((seconds / 60.0, p.secondary));
    }
    for (k, (done, colour)) in rings.into_iter().enumerate() {
        let at = radius - width / 2.0 - k as f32 * width * 1.45;
        ui.p.arc(cx, cy, at, 0.0, TAU, width, p.on_surface.with_alpha(0.08));
        ui.p.arc(cx, cy, at, 0.0, (done * TAU).max(0.01), width, colour);
    }
    if alone {
        // Its number inside its ring.
        let text = if widget.piece == 1 {
            c.hour_text(twelve(ui))
        } else {
            format!("{:02}", c.minute)
        };
        let style = TextStyle::new(radius * 0.8)
            .weight(700.0)
            .center()
            .face(&widget.font);
        let place = Rect::new(cx - radius, cy - radius * 0.5, radius * 2.0, radius);
        ui.p.text(&text, place, style, p.on_surface);
        return;
    }
    // The time beside the rings.
    let x = cx + radius + radius * 0.3;
    let w = r.right() - x;
    if w > 20.0 {
        let size = (r.h * 0.36).min(w * 0.5);
        let top = r.y + (r.h - size * 2.1) / 2.0;
        let style = TextStyle::new(size).weight(700.0).face(&widget.font);
        ui.p.text(
            &c.hour_text(twelve(ui)),
            Rect::new(x, top, w, size * 1.05),
            style,
            p.on_surface,
        );
        ui.p.text(
            &format!("{:02}", c.minute),
            Rect::new(x, top + size * 1.05, w, size * 1.05),
            style,
            main,
        );
    }
}

// ---- dots ----------------------------------------------------------------

const DIGITS: [[&str; 7]; 10] = [
    [
        "01110", "10001", "10011", "10101", "11001", "10001", "01110",
    ],
    [
        "00100", "01100", "00100", "00100", "00100", "00100", "01110",
    ],
    [
        "01110", "10001", "00001", "00010", "00100", "01000", "11111",
    ],
    [
        "11111", "00010", "00100", "00010", "00001", "10001", "01110",
    ],
    [
        "00010", "00110", "01010", "10010", "11111", "00010", "00010",
    ],
    [
        "11111", "10000", "11110", "00001", "00001", "10001", "01110",
    ],
    [
        "00110", "01000", "10000", "11110", "10001", "10001", "01110",
    ],
    [
        "11111", "00001", "00010", "00100", "01000", "01000", "01000",
    ],
    [
        "01110", "10001", "10001", "01110", "10001", "10001", "01110",
    ],
    [
        "01110", "10001", "10001", "01111", "00001", "00010", "01100",
    ],
];

fn dots(ui: &mut Ui, widget: &Widget, r: Rect, main: Color) {
    let c = ui.state.clock;
    let p = *ui.pal;
    let text: Vec<u32> = time_text(ui, widget, &c)
        .chars()
        .filter_map(|ch| ch.to_digit(10))
        .collect();
    let colons = text.len() / 2 - 1;
    // Columns: 5 a digit, 1 between digits, 3 for each colon.
    let columns = text.len() * 5 + (text.len() - 1) + colons * 2;
    let step = (r.w / columns as f32).min(r.h / 7.6);
    let dot = step * 0.36;
    let width = step * columns as f32;
    let top = r.y + (r.h - step * 7.0) / 2.0;
    let mut x = r.x + (r.w - width) / 2.0 + step / 2.0;
    let off = p.on_surface.with_alpha(0.07);
    for (i, digit) in text.iter().enumerate() {
        for (row, bits) in DIGITS[*digit as usize].iter().enumerate() {
            for (col, bit) in bits.chars().enumerate() {
                let on = bit == '1';
                ui.p.circle(
                    x + col as f32 * step,
                    top + step / 2.0 + row as f32 * step,
                    dot,
                    if on { p.on_surface } else { off },
                );
            }
        }
        x += step * 6.0;
        if i % 2 == 1 && i + 1 < text.len() {
            for row in [2.0, 4.0] {
                ui.p.circle(x, top + step / 2.0 + row * step, dot, main);
            }
            x += step * 2.0;
        }
    }
}

// ---- orbit ---------------------------------------------------------------

fn orbit(ui: &mut Ui, widget: &Widget, r: Rect, main: Color) {
    let c = ui.state.clock;
    let p = *ui.pal;
    let side = r.w.min(r.h);
    let (cx, cy) = r.center();
    let seconds = c.second as f32;
    let minutes = c.minute as f32 + seconds / 60.0;
    let hours = (c.hour % 12) as f32 + minutes / 60.0;
    // The sun.
    ui.p.radial(
        cx,
        cy,
        side * 0.13,
        &[(0.0, main.with_alpha(0.55)), (1.0, main.with_alpha(0.0))],
    );
    ui.p.circle(cx, cy, side * 0.05, mix(main, white(1.0), 0.35));
    let mut planets = Vec::new();
    if widget.piece != 2 {
        planets.push((hours / 12.0, side * 0.22, main, side * 0.045));
    }
    if widget.piece != 1 {
        planets.push((minutes / 60.0, side * 0.34, p.tertiary, side * 0.035));
    }
    if widget.shows("seconds") && widget.piece != 1 {
        planets.push((seconds / 60.0, side * 0.45, p.secondary, side * 0.022));
    }
    for (turn, reach, colour, size) in planets {
        ui.p.arc(cx, cy, reach, 0.0, TAU, 1.2, p.on_surface.with_alpha(0.14));
        let a = turn * TAU;
        let (x, y) = (cx + a.sin() * reach, cy - a.cos() * reach);
        ui.p.radial(
            x,
            y,
            size * 2.6,
            &[
                (0.0, colour.with_alpha(0.45)),
                (1.0, colour.with_alpha(0.0)),
            ],
        );
        ui.p.circle(x, y, size, colour);
    }
    // The time, small, in a corner.
    let size = side * 0.1;
    let time = match widget.piece {
        1 => c.hour_text(twelve(ui)),
        2 => format!("{:02}", c.minute),
        _ => format!("{}:{:02}", c.hour_text(twelve(ui)), c.minute),
    };
    ui.p.text(
        &time,
        Rect::new(r.x, r.y, r.w, size * 1.3),
        TextStyle::new(size).weight(650.0).face(&widget.font),
        p.on_surface,
    );
}

// ---- gradient ------------------------------------------------------------

fn gradient(ui: &mut Ui, widget: &Widget, r: Rect, main: Color) {
    let c = ui.state.clock;
    let p = *ui.pal;
    let time = time_text(ui, widget, &c);
    let size = (r.h * 0.62).min(r.w / (time.len() as f32 * 0.6));
    let at = Rect::new(r.x, r.y + (r.h - size * 1.15) / 2.0, r.w, size * 1.15);
    ui.p.text_gradient(
        &time,
        at,
        TextStyle::new(size)
            .weight(900.0)
            .center()
            .face(&widget.font),
        main,
        p.tertiary,
    );
}

// ---- lcd -----------------------------------------------------------------

fn lcd(ui: &mut Ui, widget: &Widget, r: Rect, main: Color) {
    let c = ui.state.clock;
    let panel = r.inset(r.h * 0.04);
    let glass = mix(black(0.85), main, 0.14);
    ui.p.rect(panel, panel.h * 0.1, glass);
    ui.p.outline(panel, panel.h * 0.1, 1.5, main.with_alpha(0.25));
    let time = time_text(ui, widget, &c);
    let ghost: String = time
        .chars()
        .map(|ch| if ch == ':' { ':' } else { '8' })
        .collect();
    let size = (panel.h * 0.58).min(panel.w / (time.len() as f32 * 0.6));
    let face = if widget.font.is_empty() {
        "Bahnschrift"
    } else {
        widget.font.as_str()
    };
    let style = TextStyle::new(size).weight(400.0).center().face(face);
    let at = Rect::new(panel.x, panel.y + panel.h * 0.12, panel.w, panel.h * 0.8);
    // The segments that are off, faintly, as on a real LCD.
    ui.p.text(&ghost, at, style, main.with_alpha(0.1));
    ui.p.text(&time, at.offset(0.0, 1.5), style, main.with_alpha(0.3));
    ui.p.text(&time, at, style, mix(main, white(1.0), 0.25));
    // With the time apart, it goes with the hours.
    if twelve(ui) && widget.piece != 2 {
        let small = TextStyle::new(panel.h * 0.11).weight(700.0);
        let label = Rect::new(
            panel.x + panel.h * 0.12,
            panel.y + panel.h * 0.06,
            panel.w,
            panel.h * 0.16,
        );
        ui.p.text(if c.hour < 12 { "AM" } else { "PM" }, label, small, main);
    }
}

// ---- outline -------------------------------------------------------------

/// Hollow numbers: only their edges, in white.
fn outline(ui: &mut Ui, widget: &Widget, r: Rect, _main: Color) {
    let c = ui.state.clock;
    let time = time_text(ui, widget, &c);
    let size = (r.h * 0.62).min(r.w / (time.len() as f32 * 0.6));
    let at = Rect::new(r.x, r.y + (r.h - size * 1.15) / 2.0, r.w, size * 1.15);
    let style = TextStyle::new(size)
        .weight(800.0)
        .center()
        .face(&widget.font);
    let width = (size * 0.035).clamp(1.5, 4.0);
    // A soft dark edge behind the white one, so it reads on light walls.
    ui.p.text_outline(&time, at, style, width * 2.6, black(0.22), false);
    ui.p.text_outline(&time, at, style, width, white(1.0), false);
}

// ---- liquid --------------------------------------------------------------

/// Numbers made of clear glass: the wallpaper (moving or not) shows through
/// them, and only their bevel catches the light.
pub fn liquid(ui: &mut Ui, widget: &Widget, r: Rect, bounds: Rect) {
    let c = ui.state.clock;
    let time = time_text(ui, widget, &c);
    let style = |size: f32| {
        TextStyle::new(size)
            .weight(850.0)
            .center()
            .face(&widget.font)
    };
    let (wide, _) = ui.p.measure(&time, style(100.0));
    let size = (r.h * 0.86).min(r.w * 96.0 / wide.max(1.0));
    let height = size * 1.15;
    let at = Rect::new(r.x, r.y + (r.h - height) / 2.0, r.w, height);
    glass_text(ui, &time, at, style(size), bounds);
}

/// `text` in letters of clear glass over the wallpaper, which fills `bounds`.
pub fn glass_text(ui: &mut Ui, text: &str, at: Rect, style: TextStyle, bounds: Rect) {
    // Seen through a lens: slightly larger, about the middle.
    let (cx, cy) = at.center();
    let zoom = 1.08;
    let seen = Rect::new(
        cx - (cx - bounds.x) * zoom,
        cy - (cy - bounds.y) * zoom,
        bounds.w * zoom,
        bounds.h * zoom,
    );
    let wall = crate::ui::still_wallpaper(ui.config, ui.state)
        .then(|| ui.state.wallpaper.clone())
        .flatten();
    let wall = wall.as_ref().map(|(number, image)| {
        let key = crate::state::image_key(&format!("desk-wallpaper:{number}"));
        (key, &**image, seen)
    });
    ui.p.text_glass(text, at, style, style.size, wall);
}

// ---- depth ---------------------------------------------------------------

/// Big numbers on the wallpaper, behind what stands out in it: whoever is
/// in the picture covers part of the time, as on a phone's lock screen.
pub fn huge(ui: &mut Ui, widget: &Widget, r: Rect, ink: Color) -> Rect {
    let c = ui.state.clock;
    let time = time_text(ui, widget, &c);
    // As large as the place lets it, whatever the font's width.
    let style = |size: f32| {
        TextStyle::new(size)
            .weight(900.0)
            .center()
            .face(&widget.font)
    };
    let (wide, _) = ui.p.measure(&time, style(100.0));
    let size = (r.h * 0.95).min(r.w * 97.0 / wide.max(1.0));
    let style = style(size);
    let height = size * 1.1;
    let digits = Rect::new(r.x, r.y + (r.h - height) / 2.0, r.w, height);
    ui.p.text_gradient(&time, digits, style, ink, ink.with_alpha(0.82));
    digits
}

/// The date widget: the day in words, as large as its place lets it.
pub fn date_widget(ui: &mut Ui, widget: &Widget, r: Rect, ink: Color) {
    let c = ui.state.clock;
    let text = capitalized(&format_date(c.year, c.month, c.day, "dddd, d MMMM"));
    let style = |size: f32| {
        TextStyle::new(size)
            .weight(700.0)
            .center()
            .face(&widget.font)
    };
    let (wide, _) = ui.p.measure(&text, style(100.0));
    let size = (r.h * 0.62).min(r.w * 96.0 / wide.max(1.0)).max(6.0);
    let shade = Rect::new(r.x, r.y + size * 0.06, r.w, r.h);
    ui.p.text(&text, shade, style(size), black(0.35));
    ui.p.text(&text, r, style(size), ink);
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + chars.as_str()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_split_clock_shows_its_hours_or_its_minutes() {
        let c = Clock {
            hour: 15,
            minute: 7,
            second: 9,
            ..Clock::default()
        };
        let piece = |piece: u8, seconds: bool| {
            let mut w = Widget {
                kind: "clock".into(),
                piece,
                ..Widget::default()
            };
            w.set_part("seconds", seconds);
            piece_text(&w, &c, false)
        };
        assert_eq!(piece(0, false), None);
        assert_eq!(piece(1, false).as_deref(), Some("15"));
        assert_eq!(piece(2, false).as_deref(), Some("07"));
        assert_eq!(piece(2, true).as_deref(), Some("07:09"));
    }

    /// The phrase the lit letters spell, word by word.
    fn phrase(grid: &[&str; 10], lit: &[(usize, usize, usize)]) -> String {
        let mut words: Vec<(usize, usize, String)> = lit
            .iter()
            .map(|&(row, from, to)| (row, from, grid[row][from..=to].to_string()))
            .collect();
        words.sort();
        words
            .into_iter()
            .map(|(_, _, w)| w)
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn words_split_into_the_hour_and_the_minutes() {
        let say = |spanish: bool, piece: u8, h, m| {
            let (grid, mut lit) = if spanish {
                (&GRID_ES, lit_es(h, m))
            } else {
                (&GRID_EN, lit_en(h, m))
            };
            lit.retain(|&word| tells_minutes(spanish, word) == (piece == 2));
            let rows = rows_of(spanish, piece);
            assert!(lit.iter().all(|(row, ..)| rows.contains(row)));
            phrase(grid, &lit)
        };
        assert_eq!(say(true, 1, 12, 47), "ES LA UNA");
        assert_eq!(say(true, 2, 12, 47), "MENOS CUARTO");
        assert_eq!(say(true, 1, 12, 5), "SON LAS DOCE");
        assert_eq!(say(false, 1, 9, 25), "IT IS NINE");
        assert_eq!(say(false, 2, 9, 25), "TWENTY FIVE PAST");
        for (h, m) in (0..24).flat_map(|h| (0..60).map(move |m| (h, m))) {
            for spanish in [true, false] {
                assert!(!say(spanish, 1, h, m).is_empty());
                assert_eq!(say(spanish, 2, h, m).is_empty(), m < 5);
            }
        }
    }

    #[test]
    fn spanish_words_tell_the_time() {
        let say = |h, m| phrase(&GRID_ES, &lit_es(h, m));
        assert_eq!(say(10, 15), "SON LAS DIEZ Y CUARTO");
        assert_eq!(say(13, 0), "ES LA UNA");
        assert_eq!(say(12, 47), "ES LA UNA MENOS CUARTO");
        assert_eq!(say(7, 30), "SON LAS SIETE Y MEDIA");
        assert_eq!(say(23, 55), "SON LAS DOCE MENOS CINCO");
        assert_eq!(say(4, 25), "SON LAS CUATRO Y VEINTICINCO");
        assert_eq!(say(9, 20), "SON LAS NUEVE Y VEINTE");
    }

    #[test]
    fn english_words_tell_the_time() {
        let say = |h, m| phrase(&GRID_EN, &lit_en(h, m));
        assert_eq!(say(10, 15), "IT IS A QUARTER PAST TEN");
        assert_eq!(say(13, 0), "IT IS ONE OCLOCK");
        assert_eq!(say(7, 30), "IT IS HALF PAST SEVEN");
        assert_eq!(say(23, 55), "IT IS FIVE TO TWELVE");
        assert_eq!(say(4, 25), "IT IS TWENTY FIVE PAST FOUR");
    }
}
