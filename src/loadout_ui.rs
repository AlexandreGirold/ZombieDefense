//! The loadout screen [Tab]: three rows of slots, a list to fill them from, and the hint that points at it.

use crate::versus::Cmd;
use crate::sim::{Card, Deploy, Item, Kind, VKind, MAX_LEVEL, ROWS};
use crate::ui::{panel, text, DIM, INK};
use crate::keys::Act;
use crate::App;
use macroquad::prelude::*;

/// The actions of the seven slots, in planning and in battle.
pub const SLOTS: [Act; 7] = [Act::Slot1, Act::Slot2, Act::Slot3, Act::Slot4, Act::Slot5, Act::Slot6, Act::Slot7];
const GAP: f32 = 8.0;
const TOPS: [f32; 3] = [108.0, 340.0, 532.0];
const HEIGHTS: [f32; 3] = [170.0, 150.0, 76.0];
const TINTS: [Color; 3] = [Color::new(0.30, 0.55, 1.0, 1.0), Color::new(1.0, 0.36, 0.33, 1.0), Color::new(0.35, 0.85, 0.45, 1.0)];
const LIST_COLUMNS: usize = 4;

fn width() -> f32 {
    (screen_width() - 48.0).min(1400.0)
}

fn slot_rect(row: usize, i: usize) -> Rect {
    let n = ROWS[row] as f32;
    let w = (width() - GAP * (n - 1.0)) / n;
    // Rows close up on short windows.
    let k = ((screen_height() - 20.0) / 680.0).min(1.0);
    // Whole pixels, or the thin outlines lose a side.
    Rect::new(((screen_width() - width()) * 0.5 + i as f32 * (w + GAP)).floor(), (TOPS[row] * k).floor(), w.floor(), (HEIGHTS[row] * k).floor())
}

fn back_rect() -> Rect {
    let r = slot_rect(2, 0);
    Rect::new(r.x, r.y + r.h + 18.0, 250.0, 34.0)
}

fn under(at: Vec2) -> Option<(usize, usize)> {
    (0..3).flat_map(|row| (0..ROWS[row]).map(move |i| (row, i))).find(|&(row, i)| slot_rect(row, i).contains(at))
}

/// The list's entries with their boxes: everything for the row that is not in a slot already.
fn choices(app: &App, row: usize) -> Vec<(Item, Rect)> {
    let items: Vec<Item> = Item::all(row).into_iter().filter(|&it| !app.game.equipped[row].contains(&Some(it))).collect();
    let (w, h) = ((width() - GAP * 3.0) / LIST_COLUMNS as f32, 106.0);
    let lines = items.len().div_ceil(LIST_COLUMNS) as f32;
    let (x0, y0) = ((screen_width() - width()) * 0.5, ((screen_height() - lines * (h + GAP)) * 0.5).max(40.0));
    items.into_iter().enumerate().map(|(n, it)| (it, Rect::new(x0 + (n % LIST_COLUMNS) as f32 * (w + GAP), y0 + (n / LIST_COLUMNS) as f32 * (h + GAP), w, h))).collect()
}

pub fn input(app: &mut App) {
    let at = app.mouse;
    let left = is_mouse_button_pressed(MouseButton::Left);
    let right = is_mouse_button_pressed(MouseButton::Right);
    if left {
        app.sound.click();
    }
    if let Some((row, i)) = app.picker {
        if left || right || app.hit(Act::Cancel) {
            let hit = choices(app, row).into_iter().find(|c| c.1.contains(at));
            app.picker = None;
            if let Some((item, _)) = hit.filter(|_| left) {
                if !app.open(item) {
                    return app.say(Err("Locked: win more stages"));
                }
                let r = match Item::all(row).iter().position(|&x| x == item) {
                    Some(n) => app.run(Cmd::Choose(row, i, n)),
                    None => Ok(()),
                };
                app.say(r);
            }
        }
        return;
    }
    if app.hit(Act::Cancel) || left && back_rect().contains(at) {
        app.loadout = false;
        return;
    }
    if left {
        if let Some((c, more)) = under(at).and_then(|(row, i)| match app.game.equipped[row][i] {
            Some(Item::Card(c)) => {
                let (minus, plus) = plus_minus(slot_rect(row, i));
                (minus.contains(at) || plus.contains(at)).then(|| (c, plus.contains(at)))
            }
            _ => None,
        }) {
            let r = app.run(if more { Cmd::Buy(c.index()) } else { Cmd::Sell(c.index()) });
            app.say(r);
            return;
        }
        app.grab = under(at);
    }
    if right {
        if let Some((row, i)) = under(at) {
            let r = app.run(Cmd::Unequip(row, i));
            app.say(r);
        }
    }
    if is_mouse_button_released(MouseButton::Left) {
        match (app.grab.take(), under(at)) {
            // Dropped on another slot of the same row: swap.
            (Some(a), Some(b)) if a != b => {
                if a.0 == b.0 {
                    let _ = app.run(Cmd::Swap(a.0, a.1, b.1));
                }
            }
            (Some(_), Some((row, i))) => match app.game.equipped[row][i] {
                // A card already there goes up one level; anything else opens the list.
                Some(Item::Card(c)) => {
                    let r = app.run(Cmd::Buy(c.index()));
                    app.say(r);
                }
                _ => app.picker = Some((row, i)),
            },
            _ => {}
        }
    }
}

/// Draw `s` wrapped to `w`, one line every `size` pixels, not below `bottom`.
fn wrapped(s: &str, x: f32, mut y: f32, w: f32, bottom: f32, size: f32, color: Color) {
    let mut line = String::new();
    for word in s.split_whitespace() {
        let longer = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if measure_text(&longer, None, size as u16, 1.0).width > w && !line.is_empty() {
            if y > bottom {
                return;
            }
            text(&line, x, y, size, color);
            y += size;
            line = word.to_string();
        } else {
            line = longer;
        }
    }
    if y <= bottom {
        text(&line, x, y, size, color);
    }
}

fn price(app: &App, item: Item) -> String {
    let t = &app.game.tune;
    let cash = |k: Kind| t.weapons[k as usize].cost;
    match item {
        _ if !app.open(item) => "LOCKED".into(),
        Item::Deploy(Deploy::Unit(Kind::Garrison)) => format!("${}-{}", cash(Kind::Garrison), 15 * cash(Kind::Garrison)),
        Item::Deploy(Deploy::Unit(k)) => format!("${}", cash(k)),
        Item::Deploy(Deploy::Ship) => format!("${}+", t.vehicles[VKind::Battleship as usize].cost),
        Item::Card(c) if app.game.level(c) >= MAX_LEVEL => "max".into(),
        Item::Card(c) => format!("{} SP", app.game.card_cost(c)),
        Item::Perk(_) => "MAP".into(),
    }
}

/// What the player already has of it.
fn owned_line(app: &App, item: Item) -> String {
    let g = &app.game;
    match item {
        _ if !app.open(item) => match crate::progress::wins_needed(item) {
            0 => "see the city screen".into(),
            1 => "opens after 1 win".into(),
            n => format!("opens after {n} wins"),
        },
        Item::Deploy(Deploy::Unit(k)) => format!("({} on the map)", g.units.iter().filter(|u| u.kind == k && !u.dead).count()),
        Item::Deploy(Deploy::Ship) => format!("({} on the map)", g.vehicles.iter().filter(|v| v.kind == VKind::Battleship).count()),
        Item::Card(c) if g.level(c) >= MAX_LEVEL => "max".into(),
        Item::Card(c) if g.card_cost(c) > g.sp => format!("needs {} SP, you have {}", g.card_cost(c), g.sp),
        Item::Card(c) if g.level(c) == 0 => "click to buy".into(),
        Item::Card(c) => format!("+1 costs {} SP", g.card_cost(c)),
        Item::Perk(_) => String::new(),
    }
}

/// The boxes of a battle card's - and + buttons; the number of uses sits between them.
fn plus_minus(r: Rect) -> (Rect, Rect) {
    let y = r.y + r.h - 48.0;
    (Rect::new(r.x + 6.0, y, 26.0, 24.0), Rect::new(r.x + 82.0, y, 26.0, 24.0))
}

fn card(app: &App, item: Item, r: Rect, tint: Color, key: &str) {
    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(tint.r * 0.22, tint.g * 0.22, tint.b * 0.22, 1.0));
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, tint);
    text(key, r.x + 6.0, r.y + 16.0, 17.0, DIM);
    let p = price(app, item);
    text(&p, r.x + r.w - 6.0 - measure_text(&p, None, 17, 1.0).width, r.y + 16.0, 17.0, GOLD);
    text(item.name(), r.x + 6.0, r.y + 36.0, 19.0, INK);
    // Perks have no line at the bottom, so their text may use the room.
    let owned = owned_line(app, item);
    let foot = if owned.is_empty() { 6.0 } else { 22.0 };
    wrapped(&item.about().replace("{stance}", &app.keys.label(Act::Corridor)), r.x + 6.0, r.y + 56.0, r.w - 12.0, r.y + r.h - foot, 15.0, Color::new(0.8, 0.82, 0.88, 1.0));
    let mut color = INK;
    if let Item::Card(c) = item {
        if app.open(item) && app.game.level(c) < MAX_LEVEL && app.game.card_cost(c) > app.game.sp {
            color = TINTS[1];
        }
        // How many uses are bought, between the - and + buttons. The list of choices has none.
        if !key.is_empty() {
            let (minus, plus) = plus_minus(r);
            for (b, sign, on) in [(minus, "-", app.game.level(c) > 0), (plus, "+", app.game.level(c) < MAX_LEVEL && app.game.card_cost(c) <= app.game.sp)] {
                panel(b);
                draw_rectangle_lines(b.x, b.y, b.w, b.h, 1.0, if on { INK } else { DIM });
                text(sign, b.x + 9.0, b.y + 18.0, 24.0, if on { INK } else { DIM });
            }
            let n = format!("x{}", app.game.uses_left(c));
            text(&n, (minus.x + minus.w + plus.x) * 0.5 - measure_text(&n, None, 24, 1.0).width * 0.5, minus.y + 18.0, 24.0, GOLD);
        }
    }
    text(&owned, r.x + 6.0, r.y + r.h - 7.0, 15.0, color);
}

pub fn screen(app: &App) {
    let g = &app.game;
    draw_rectangle(0.0, 0.0, screen_width(), screen_height(), Color::new(0.04, 0.04, 0.06, 0.97));
    let x = (screen_width() - width()) * 0.5;
    let top = slot_rect(0, 0).y;
    text("LOADOUT", x, top - 62.0, 30.0, GOLD);
    text(&format!("Choose what sits on the keys {}, in planning and in battle.", SLOTS.map(|a| app.keys.label(a)).join(" ")), x, top - 40.0, 18.0, DIM);
    let spent = (g.sp_base + g.tune.skill_points).saturating_sub(g.sp);
    for (row, title) in ["PLANNING - placed with money", "BATTLE - bought with skill points", "PERKS - rules for the whole map"].into_iter().enumerate() {
        let used = g.equipped[row].iter().flatten().count();
        let y = slot_rect(row, 0).y - 8.0;
        text(&format!("{title}   {used}/{}", ROWS[row]), x, y, 18.0, TINTS[row]);
        if row == 1 {
            text(&format!("SP {} unspent of {} ({spent} spent)", g.sp, g.sp + spent), x, y - 20.0, 18.0, INK);
        }
        for i in 0..ROWS[row] {
            let r = slot_rect(row, i);
            let key = if row == 2 { String::new() } else { app.keys.label(SLOTS[i]) };
            let key = key.as_str();
            match g.equipped[row][i] {
                Some(item) => card(app, item, r, TINTS[row], key),
                None => {
                    draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, TINTS[row]);
                    text(key, r.x + 6.0, r.y + 16.0, 17.0, DIM);
                    text("+ CHOOSE", r.x + r.w * 0.5 - 34.0, r.y + r.h * 0.5 + 6.0, 18.0, DIM);
                }
            }
        }
    }
    let b = back_rect();
    panel(b);
    draw_rectangle_lines(b.x, b.y, b.w, b.h, 1.0, TINTS[2]);
    text(&format!("[{}] BACK TO PLANNING", app.keys.label(Act::Loadout)), b.x + 14.0, b.y + 22.0, 19.0, INK);
    text("Click a slot to choose. + and - buy and give back uses. Drag to swap. Right-click: one less, or remove.", b.x, b.y + b.h + 24.0, 17.0, DIM);
    if let Some((row, _)) = app.picker {
        draw_rectangle(0.0, 0.0, screen_width(), screen_height(), Color::new(0.0, 0.0, 0.0, 0.85));
        for (item, r) in choices(app, row) {
            card(app, item, r, TINTS[row], "");
        }
    }
    // The card being dragged follows the cursor.
    if let Some(item) = app.grab.filter(|&a| under(app.mouse) != Some(a)).and_then(|(row, i)| g.equipped[row][i]) {
        text(item.name(), app.mouse.x + 12.0, app.mouse.y, 20.0, GOLD);
    }
}

/// "NEW: ..." while the player can afford a vehicle or troops and owns none.
pub fn hint(app: &App) -> Option<(Card, Rect)> {
    let g = &app.game;
    // The first-stage checklist speaks first.
    if app.hint_closed || g.stage == 1 && g.starter_ticks().contains(&false) || Card::ALL.iter().any(|&c| g.level(c) > 0) {
        return None;
    }
    let pick = [Card::Vehicle(VKind::Apc), Card::Vehicle(VKind::Tank), Card::Paratroopers].into_iter().find(|&c| app.open(Item::Card(c)) && g.card_cost(c) <= g.sp)?;
    Some((pick, Rect::new(8.0, 52.0, 330.0, 50.0)))
}

pub fn draw_hint(app: &App) {
    let Some((card, r)) = hint(app) else { return };
    panel(r);
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, GOLD);
    text(&format!("NEW: {}", card.name()), r.x + 8.0, r.y + 19.0, 18.0, GOLD);
    text(&format!("Buy {} in the LOADOUT ({})", card.name(), app.keys.label(Act::Loadout)), r.x + 8.0, r.y + 40.0, 18.0, INK);
}
