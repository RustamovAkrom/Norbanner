//! The Notification Center: Windows' own notifications, one card per
//! application, the one that spoke last on top.

use std::time::{SystemTime, UNIX_EPOCH};

use norbanner_core::geom::Rect;

use super::{
    control::age,
    style::{BADGE, BUTTON, EDGE, GAP, Look, PAD},
};
use crate::{
    actions::Action,
    icons,
    notifications::{NotificationAccess, NotificationItem, NotificationState},
    render::paint::TextStyle,
    strings::word,
    ui::Ui,
};

const HEADER: f32 = 40.0;
/// Everything around the list.
const CHROME: f32 = 2.0 * EDGE + HEADER;
/// The list's height with only a message in it.
const EMPTY: f32 = 200.0;
/// How far one turn of the wheel moves the list.
const STEP: f32 = 64.0;
/// Notifications a closed group shows, a line each.
const PREVIEW: usize = 3;

const CARD_PAD: f32 = 12.0;
const HEAD: f32 = 20.0;
const LINE: f32 = 19.0;
const BODY: f32 = 31.0;
const BODY_LINE: f32 = 16.0;
/// A body of no more characters than this is kept to one line.
const SHORT: usize = 44;
const BETWEEN: f32 = 10.0;

struct Group<'a> {
    application: &'a str,
    items: Vec<&'a NotificationItem>,
}

/// `items` come newest first, so groups come by their newest.
fn groups(items: &[NotificationItem]) -> Vec<Group<'_>> {
    let mut groups: Vec<Group<'_>> = Vec::new();
    for item in items {
        match groups
            .iter_mut()
            .find(|g| g.application == item.application)
        {
            Some(group) => group.items.push(item),
            None => groups.push(Group {
                application: &item.application,
                items: vec![item],
            }),
        }
    }
    groups
}

fn open(state: &NotificationState, group: &Group<'_>) -> bool {
    group.items.len() > 1 && state.expanded.iter().any(|a| a == group.application)
}

/// A notification shown in full: its title and, if any, two lines under it.
fn full(item: &NotificationItem) -> f32 {
    LINE + body_height(&item.body)
}

fn body_height(body: &str) -> f32 {
    if body.is_empty() {
        0.0
    } else if body.contains('\n') || body.chars().count() > SHORT {
        BODY
    } else {
        BODY_LINE
    }
}

fn card_height(group: &Group<'_>, open: bool) -> f32 {
    let inside = if open {
        group.items.iter().map(|i| full(i) + BETWEEN).sum::<f32>() - BETWEEN
    } else if group.items.len() == 1 {
        full(group.items[0])
    } else {
        group.items.len().min(PREVIEW) as f32 * LINE
    };
    (CARD_PAD + HEAD + 4.0 + inside + CARD_PAD).max(2.0 * CARD_PAD + BADGE)
}

fn list_height(state: &NotificationState) -> f32 {
    if state.access != NotificationAccess::Allowed || state.items.is_empty() {
        return EMPTY;
    }
    groups(&state.items)
        .iter()
        .map(|g| card_height(g, open(state, g)) + GAP)
        .sum::<f32>()
        - GAP
}

/// The panel's height: what there is to show, never above `room`.
#[must_use]
pub fn height_for(room: f32, state: &NotificationState) -> f32 {
    let error = if state.action_error.is_some() || state.error.is_some() {
        20.0
    } else {
        0.0
    };
    (CHROME + list_height(state) + error)
        .max(CHROME + EMPTY)
        .min(room)
}

/// How many wheel steps the list scrolls in a panel `height` high.
#[must_use]
pub fn max_scroll(height: f32, state: &NotificationState) -> usize {
    ((list_height(state) - (height - CHROME)).max(0.0) / STEP).ceil() as usize
}

pub fn draw(ui: &mut Ui<'_, '_>, look: &Look, drawer: Rect, state: &NotificationState) {
    let area = look.area(ui, drawer);
    let font = ui.t.font.small;
    header(ui, look, area, state);
    let mut list = Rect::new(area.x, area.y + HEADER, area.w, (area.h - HEADER).max(1.0));

    match state.access {
        NotificationAccess::Unspecified => message(
            ui,
            look,
            list,
            word("nc_ask"),
            &[(word("nc_allow"), Action::RequestNotificationAccess)],
        ),
        NotificationAccess::Requesting => {
            message(ui, look, list, word("nc_waiting"), &[]);
        }
        NotificationAccess::Denied => message(
            ui,
            look,
            list,
            word("nc_denied"),
            &[
                (word("nc_open_settings"), Action::OpenNotificationSettings),
                (word("nc_check"), Action::RefreshNotifications),
            ],
        ),
        NotificationAccess::Unavailable => message(
            ui,
            look,
            list,
            state.error.as_deref().unwrap_or(word("nc_unavailable")),
            &[(word("nc_retry"), Action::RefreshNotifications)],
        ),
        NotificationAccess::Allowed => {
            if let Some(error) = state.action_error.as_deref().or(state.error.as_deref()) {
                list.h -= 20.0;
                ui.p.text(
                    error,
                    Rect::new(list.x + 4.0, list.bottom() + 2.0, list.w - 8.0, 18.0),
                    TextStyle::new(font * 0.78),
                    look.error,
                );
            }
            if state.items.is_empty() {
                let words = if state.refreshing {
                    word("nc_loading")
                } else if state.error.is_some() {
                    word("nc_unread")
                } else {
                    word("nc_none")
                };
                message(ui, look, list, words, &[]);
                return;
            }
            cards(ui, look, list, state);
        }
    }
}

fn cards(ui: &mut Ui<'_, '_>, look: &Look, list: Rect, state: &NotificationState) {
    let total = list_height(state);
    let hidden = (total - list.h).max(0.0);
    let offset = (state.scroll as f32 * STEP).min(hidden);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);

    // The wheel's region goes under the cards' own.
    if hidden > 0.0 {
        ui.scroll(list, Action::NotificationScroll(1));
    }
    let first_hit = ui.hits.len();
    ui.p.clip(list);
    let mut y = list.y - offset;
    for group in groups(&state.items) {
        let open = open(state, &group);
        let rect = Rect::new(list.x, y, list.w, card_height(&group, open));
        if rect.bottom() > list.y && rect.y < list.bottom() {
            card(ui, look, rect, &group, open, now);
        }
        y = rect.bottom() + GAP;
    }
    ui.p.unclip();
    for hit in &mut ui.hits[first_hit..] {
        let r = hit.rect;
        let (top, bottom) = (r.y.max(list.y), r.bottom().min(list.bottom()));
        hit.rect = Rect::new(r.x, top, r.w, (bottom - top).max(0.0));
    }
}

fn card(ui: &mut Ui<'_, '_>, look: &Look, rect: Rect, group: &Group<'_>, open: bool, now: i64) {
    let font = ui.t.font.small;
    look.card(ui, rect);
    let count = group.items.len();
    // One notification opens its app; several open the group first.
    ui.button(
        rect,
        super::style::CARD,
        look.text,
        if count > 1 {
            Action::ToggleNotificationGroup(group.application.to_string())
        } else {
            Action::OpenNotification(group.items[0].id)
        },
    );

    let badge = Rect::new(rect.x + CARD_PAD, rect.y + CARD_PAD, BADGE, BADGE);
    // The application's icon, or its initial while it has none.
    let key = group.items[0].icon_key();
    let logo = (!key.is_empty())
        .then(|| ui.state.icons.get(&key))
        .flatten();
    if let Some(image) = logo {
        ui.p.image_fit(crate::state::image_key(&key), &image, badge);
    } else {
        ui.p.rect(badge, BADGE / 2.0, look.tonal);
        let initial: String = group
            .application
            .chars()
            .find(|c| c.is_alphanumeric())
            .map_or_else(|| "•".into(), |c| c.to_uppercase().collect());
        ui.p.text(
            &initial,
            badge,
            TextStyle::new(font * 1.15).weight(700.0).center(),
            look.on_tonal,
        );
    }

    let x = badge.right() + 10.0;
    let right = rect.right() - CARD_PAD;
    let w = (right - x).max(1.0);
    let top = rect.y + CARD_PAD;
    let cross = |top: f32| Rect::new(right - 20.0, top, 20.0, 20.0);

    // The application, how long ago, how many, and the group's cross.
    let newest = group.items[0];
    let dismiss = if count > 1 {
        Action::DismissNotificationGroup(group.application.to_string())
    } else {
        Action::DismissNotification(newest.id)
    };
    look.close(ui, cross(top), dismiss);
    let mut end = right - 24.0;
    if count > 1 {
        let words = count.to_string();
        let style = TextStyle::new(font * 0.74).weight(700.0);
        let (width, _) = ui.p.measure(&words, style);
        let chip = Rect::new(end - width - 28.0, top, width + 28.0, 20.0);
        ui.p.rect(chip, 10.0, look.tile);
        ui.p.text(
            &words,
            Rect::new(chip.x + 8.0, chip.y, width + 1.0, 20.0),
            style,
            look.text,
        );
        ui.p.icon(
            if open {
                icons::EXPAND_LESS
            } else {
                icons::CHEVRON_RIGHT
            },
            chip.right() - 11.0,
            top + 10.0,
            15.0,
            0.0,
            look.text,
        );
        end = chip.x - 8.0;
    }
    let small = TextStyle::new(font * 0.74);
    let when = age(newest.created_unix_seconds, now);
    let name = TextStyle::new(font * 0.78).weight(600.0);
    let (name_w, _) = ui.p.measure(group.application, name);
    let (when_w, _) = ui.p.measure(&when, small);
    let name_w = (name_w + 1.0).min((end - x - when_w - 10.0).max(1.0));
    ui.p.text(
        group.application,
        Rect::new(x, top, name_w, HEAD),
        name,
        look.dim,
    );
    ui.p.text(
        &when,
        Rect::new(x + name_w + 8.0, top, when_w + 1.0, HEAD),
        small,
        look.dim,
    );

    let mut y = top + HEAD + 4.0;
    let title = TextStyle::new(font * 0.9).weight(700.0);
    let body = TextStyle::new(font * 0.8);
    let lines = |ui: &mut Ui<'_, '_>, text: &str, y: f32| {
        let height = body_height(text);
        let style = if height > BODY_LINE {
            body.wrap()
        } else {
            body
        };
        let text = text.replace('\n', " · ");
        let at = Rect::new(x, y, w, height);
        ui.p.clip(at);
        ui.p.text(&text, at, style, look.dim);
        ui.p.unclip();
    };
    if open {
        for item in &group.items {
            ui.button(
                Rect::new(x - 4.0, y, w + 4.0, full(item)),
                8.0,
                look.text,
                Action::OpenNotification(item.id),
            );
            ui.p.text(
                &item.title,
                Rect::new(x, y, w - 24.0, LINE),
                title,
                look.text,
            );
            look.close(ui, cross(y), Action::DismissNotification(item.id));
            if !item.body.is_empty() {
                lines(ui, &item.body, y + LINE);
            }
            y += full(item) + BETWEEN;
        }
    } else if count == 1 {
        ui.p.text(&newest.title, Rect::new(x, y, w, LINE), title, look.text);
        if !newest.body.is_empty() {
            lines(ui, &newest.body, y + LINE);
        }
    } else {
        for item in group.items.iter().take(PREVIEW) {
            let (title_w, _) = ui.p.measure(&item.title, title);
            let title_w = (title_w + 1.0).min(w * if item.body.is_empty() { 1.0 } else { 0.55 });
            ui.p.text(
                &item.title,
                Rect::new(x, y, title_w, LINE),
                title,
                look.text,
            );
            let rest = (w - title_w - 6.0).max(1.0);
            ui.p.text(
                &item.body.replace('\n', " "),
                Rect::new(x + title_w + 6.0, y, rest, LINE),
                body,
                look.dim,
            );
            y += LINE;
        }
    }
}

fn header(ui: &mut Ui<'_, '_>, look: &Look, area: Rect, state: &NotificationState) {
    let style = TextStyle::new(ui.t.font.normal).weight(700.0);
    let count = state.items.len();
    let title = match (state.access == NotificationAccess::Allowed, count) {
        (true, 1) => word("nc_one").to_string(),
        (true, n) if n > 1 => word("nc_many").replace("{}", &n.to_string()),
        _ => word("nc_title").to_string(),
    };
    let side = 32.0;
    ui.p.text(
        &title,
        Rect::new(area.x + 6.0, area.y, area.w - 90.0, side),
        style,
        look.text,
    );
    if state.access != NotificationAccess::Allowed {
        return;
    }
    let mut x = area.right() - side;
    if count > 0 {
        look.round(
            ui,
            Rect::new(x, area.y, side, side),
            icons::DELETE,
            look.tile,
            look.error,
            Action::ClearNotifications,
        );
        x -= side + GAP;
    }
    look.round(
        ui,
        Rect::new(x, area.y, side, side),
        icons::CACHED,
        look.tile,
        look.dim,
        Action::RefreshNotifications,
    );
}

/// A mark and a message in the middle of the list, its buttons under them.
fn message(ui: &mut Ui<'_, '_>, look: &Look, list: Rect, words: &str, buttons: &[(&str, Action)]) {
    let height = 112.0 + buttons.len() as f32 * (BUTTON + GAP);
    let top = list.y + ((list.h - height) / 2.0).max(0.0);
    let cx = list.x + list.w / 2.0;
    ui.p.icon(icons::CHAT, cx, top + 24.0, 44.0, 0.0, look.dim.fade(0.6));
    ui.p.text(
        words,
        Rect::new(list.x + PAD, top + 56.0, list.w - 2.0 * PAD, 48.0),
        TextStyle::new(ui.t.font.small * 0.95).center().wrap(),
        look.dim,
    );
    for (i, (label, action)) in buttons.iter().enumerate() {
        let rect = Rect::new(
            list.x + 24.0,
            top + 112.0 + i as f32 * (BUTTON + GAP),
            list.w - 48.0,
            BUTTON,
        );
        look.button(ui, rect, None, label, action.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(applications: &[&str]) -> NotificationState {
        NotificationState {
            access: NotificationAccess::Allowed,
            items: applications
                .iter()
                .zip(0..)
                .map(|(app, id)| NotificationItem {
                    id,
                    application: (*app).into(),
                    title: "Title".into(),
                    body: "Body".into(),
                    ..NotificationItem::default()
                })
                .collect(),
            ..NotificationState::default()
        }
    }

    #[test]
    fn each_application_has_one_card_ordered_by_its_newest() {
        let state = state(&["Mail", "Chat", "Mail", "Mail"]);
        let found = groups(&state.items);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].application, "Mail");
        assert_eq!(found[0].items.len(), 3);
    }

    #[test]
    fn an_open_group_is_taller_and_the_panel_scrolls_only_past_its_room() {
        let mut state = state(&["Mail"; 8]);
        let closed = height_for(2000.0, &state);
        assert_eq!(max_scroll(closed, &state), 0);
        state.expanded.push("Mail".into());
        assert!(height_for(2000.0, &state) > closed);
        assert_eq!(height_for(400.0, &state), 400.0);
        assert!(max_scroll(400.0, &state) > 0);
    }

    #[test]
    fn an_empty_list_keeps_room_for_its_message() {
        let height = height_for(2000.0, &state(&[]));
        assert_eq!(height, CHROME + EMPTY);
        assert_eq!(height_for(100.0, &state(&[])), 100.0);
    }
}
