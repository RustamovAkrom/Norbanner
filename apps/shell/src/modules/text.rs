//! The text widget: whatever the user writes, on as many lines as they
//! like and as large as its place lets it, plain, from one colour to
//! another, or in the clock's neon, outline and glass.

use norbanner_config::Widget;
use norbanner_core::geom::Rect;
use norbanner_theme::Color;

use crate::{
    actions::{Action, Desk},
    modules::{
        clocks::{black, glass_text, neon_text},
        widgets::{DeskView, accent, accent_of},
    },
    render::paint::TextStyle,
    strings::word,
    ui::Ui,
};

/// The most letters one can have: it is a sign, not a note.
pub const MOST: usize = 300;

/// Room left around the letters, for their light and what sticks out.
const EDGE: f32 = 6.0;

/// The size at which text that measures `wide` by `tall` at size 100 fills
/// a place of `w` by `h`.
fn filling((wide, tall): (f32, f32), w: f32, h: f32) -> f32 {
    (w * 97.0 / wide.max(1.0))
        .min(h * 100.0 / tall.max(1.0))
        .max(4.0)
}

/// Draws text widget `index` in `card`; a click on it starts writing.
pub fn draw(ui: &mut Ui, widget: &Widget, card: Rect, bounds: Rect, index: usize, view: DeskView) {
    if !view.editing {
        ui.click(card, Action::Desk(Desk::WriteNote(index)));
    }
    let writing = view.note == Some(index);
    let empty = widget.text.is_empty() && !writing;
    let shown = if empty {
        word("text_hint")
    } else {
        widget.text.as_str()
    };
    // On a card, clear of its round corners.
    let edge = if widget.background == "none" {
        EDGE
    } else {
        ui.t.padding.large.min(card.h * 0.2)
    };
    let r = card.inset(edge);
    let weight = match widget.style.as_str() {
        "neon" => 500.0,
        "liquid" => 850.0,
        "duotone" | "outline" => 800.0,
        _ => 700.0,
    };
    let style = |size: f32| {
        TextStyle::new(size)
            .weight(weight)
            .center()
            .face(&widget.font)
    };
    // With nothing written yet, room for the caret.
    let sized = if shown.is_empty() { "H" } else { shown };
    let measured = ui.p.measure(sized, style(100.0));
    let size = filling(measured, r.w, r.h);
    let style = style(size);
    let height = measured.1 * size / 100.0 + 1.0;
    let at = Rect::new(r.x, r.y + (r.h - height) / 2.0, r.w, height);
    let (main, _, _) = accent(ui, widget);
    let line = height / sized.split('\n').count() as f32;
    if writing && view.caret {
        caret(ui, shown, at, line, style, main);
    }
    if empty {
        ui.p.text(shown, at, style, main.with_alpha(0.55));
        return;
    }
    match widget.style.as_str() {
        "duotone" => {
            let (end, _, _) = accent_of(ui, &widget.color2);
            // From the top of the first letters to the foot of the last.
            let span = (at.y + line * 0.2, at.bottom() - line * 0.2);
            ui.p.text_gradient_within(shown, at, style, span, main, end);
        }
        "neon" => neon_text(ui, shown, at, style, main),
        "outline" => {
            let width = (size * 0.035).clamp(1.0, 4.0);
            // A soft dark edge behind, so it reads on light walls.
            ui.p.text_outline(shown, at, style, width * 2.6, black(0.22), false);
            ui.p.text_outline(shown, at, style, width, main, false);
        }
        "liquid" => glass_text(ui, shown, at, style, bounds),
        _ => {
            ui.p.text(shown, at.offset(0.0, size * 0.04), style, black(0.35));
            ui.p.text(shown, at, style, main);
        }
    }
}

/// The caret after the last letter of `text`, whose lines are `line` tall
/// and centred in `at`.
fn caret(ui: &mut Ui, text: &str, at: Rect, line: f32, style: TextStyle, c: Color) {
    let last = text.rsplit('\n').next().unwrap_or_default();
    // Spaces at the end do not count when a line is centred.
    let letters = ui.p.measure(last.trim_end(), style).0;
    let all = ui.p.measure(last, style).0;
    let width = (style.size * 0.03).clamp(1.5, 5.0);
    let x = (at.center().0 - letters / 2.0 + all + width).min(at.right());
    let y = at.bottom() - line * 0.9;
    ui.p.rect(Rect::new(x, y, width, line * 0.8), width / 2.0, c);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_fill_the_side_they_reach_first() {
        // A long line is held by its width, a short one by its height.
        assert_eq!(filling((970.0, 120.0), 200.0, 200.0), 20.0);
        assert_eq!(filling((50.0, 100.0), 500.0, 80.0), 80.0);
        assert_eq!(filling((0.0, 0.0), 0.0, 0.0), 4.0);
    }
}
