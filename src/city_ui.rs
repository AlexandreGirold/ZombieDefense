//! The city screen [M]: progress per city, where to go on, the unlock switch and reset.

use crate::keys::Act;
use crate::progress::{TIERS, UNLOCKS, VETERAN};
use crate::sim::{stage_badge, Item, Mode, Mutator};
use crate::ui::{panel, text, DIM, INK};
use crate::{App, MAPS};
use macroquad::prelude::*;

#[derive(Clone, Copy)]
pub enum CityAct {
    Play(usize, usize),
    UnlockAll,
    Mode(Mode),
    Mutator(Mutator),
    Reset,
    Back,
    TwoPlayers,
}

#[derive(Clone, Copy)]
pub struct CityPage {
    /// Stages per entry of `MAPS`.
    pub stages: [usize; MAPS.len()],
    /// Reset was clicked once.
    pub confirm: bool,
}

fn left() -> f32 {
    ((screen_width() - 900.0) * 0.5).max(10.0)
}

fn row_y(i: usize) -> f32 {
    110.0 + i as f32 * 112.0
}

fn title(city: &str) -> String {
    city.split('-').map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join(" ")
}

fn buttons(app: &App, page: &CityPage) -> Vec<(Rect, String, CityAct, bool)> {
    let x = left();
    let mut out = Vec::new();
    for (i, m) in MAPS.iter().enumerate() {
        let next = app.progress.next_stage(m.0, page.stages[i]);
        // A Hardcore run can only be started from stage 1.
        let last = if app.rules.mode.wipes() { 1 } else { page.stages[i] };
        // Six stages fit the row with narrower buttons and shorter words.
        let (step, stage) = if page.stages[i] > 4 { (147.0, "") } else { (220.0, "Stage ") };
        for s in 1..=last {
            if app.progress.stage_open(m.0, s) {
                let label = match app.progress.best(m.0, s) {
                    Some(v) => format!("{stage}{s}: {} {v:.0}%", stage_badge(v, s)),
                    None if s == next => format!("{stage}{s}: continue"),
                    None => format!("Stage {s}"),
                };
                out.push((Rect::new(x + 10.0 + (s - 1) as f32 * step, row_y(i) + 40.0, step - 8.0, 34.0), label, CityAct::Play(i, s), s == next));
            }
        }
    }
    let y = row_y(MAPS.len()) + 8.0;
    let unlock = format!("Unlock everything: {}", if app.progress.unlock_all { "ON" } else { "OFF" });
    out.push((Rect::new(x, y, 300.0, 36.0), unlock, CityAct::UnlockAll, app.progress.unlock_all));
    let reset = if page.confirm { "Click again to erase all wins" } else { "Reset progress" };
    out.push((Rect::new(x + 320.0, y, 300.0, 36.0), reset.into(), CityAct::Reset, page.confirm));
    if crate::versus::ON {
        // Beside the title: the modes and mutators fill the space under the list.
        out.push((Rect::new(x + 600.0, 28.0, 300.0, 40.0), "TWO PLAYERS on your network".into(), CityAct::TwoPlayers, true));
    }
    out.push((Rect::new(x + 720.0, y, 180.0, 36.0), format!("[{}] Close", app.keys.label(Act::Cancel)), CityAct::Back, false));
    for (i, m) in Mode::ALL.into_iter().enumerate() {
        let shut = if m.wipes() && !app.hardcore_open() { " (locked)" } else { "" };
        out.push((Rect::new(x + 100.0 + i as f32 * 202.0, y + 48.0, 196.0, 32.0), format!("{}{shut}", m.name()), CityAct::Mode(m), app.rules.mode == m));
    }
    for (i, m) in Mutator::ALL.into_iter().enumerate() {
        let (col, row) = ((i % 4) as f32, (i / 4) as f32);
        out.push((Rect::new(x + 100.0 + col * 202.0, y + 88.0 + row * 38.0, 196.0, 32.0), m.name().into(), CityAct::Mutator(m), app.rules.has(m)));
    }
    out
}

pub fn input(app: &mut App, page: CityPage) {
    if app.hit(Act::Cancel) || app.hit(Act::SwitchMap) {
        app.cities = None;
    } else if is_mouse_button_pressed(MouseButton::Left) {
        let hit = buttons(app, &page).into_iter().find(|b| b.0.contains(app.mouse));
        app.city_act(page, hit.map(|b| b.2));
    }
}

pub fn loading() {
    let (w, h) = (screen_width(), screen_height());
    draw_rectangle(0.0, h * 0.5 - 40.0, w, 80.0, Color::new(0.0, 0.0, 0.0, 0.9));
    text("Loading", w * 0.5 - crate::ui::width("Loading", 40.0) * 0.5, h * 0.5 + 12.0, 40.0, GOLD);
}

/// `size`, or smaller if `s` would not fit in `room` pixels.
fn fit(s: &str, size: f32, room: f32) -> f32 {
    (size * room / crate::ui::width(s, size).max(1.0)).min(size).floor()
}

pub fn screen(app: &App, page: &CityPage) {
    let x = left();
    draw_rectangle(0.0, 0.0, screen_width(), screen_height(), Color::new(0.04, 0.04, 0.06, 0.98));
    text("CITIES", x, 60.0, 34.0, GOLD);
    let wins = app.progress.wins();
    let next = if app.progress.unlock_all {
        "everything is open".into()
    } else if let Some(tier) = TIERS.get(wins) {
        let mut names: Vec<&str> = tier.iter().map(|i| i.name()).collect();
        names.extend(VETERAN.iter().filter(|v| v.0 == wins + 1).map(|v| v.1));
        format!("win {}: {}", wins + 1, names.join(", "))
    } else {
        "all weapons and cards earned".into()
    };
    text(&format!("{wins} stages won. Next: {next}"), x + 130.0, 58.0, 18.0, INK);
    let note = if app.progress.locked { "The old save cannot be read. It is kept untouched: nothing is saved until you reset." } else { "Win a stage to clear it. Cleared stages show your best badge and score." };
    text(note, x, 88.0, 19.0, if app.progress.locked { RED } else { DIM });
    for (i, m) in MAPS.iter().enumerate() {
        let y = row_y(i);
        panel(Rect::new(x, y, 900.0, 104.0));
        let done = (1..=page.stages[i]).filter(|&s| app.progress.best(m.0, s).is_some()).count();
        text(&format!("{}   {done}/{} stages cleared", title(m.0), page.stages[i]), x + 10.0, y + 26.0, 24.0, INK);
        let marks: Vec<String> = (1..=page.stages[i])
            .filter_map(|s| {
                let by: Vec<&str> = [("", "Normal"), ("adaptive", "Adaptive"), ("hardcore", "Hardcore"), ("ultra", "Ultra"), ("free", "Free Play")].into_iter().filter(|t| app.progress.won_as(m.0, s, t.0)).map(|t| t.1).collect();
                (!by.is_empty()).then(|| format!("{s}: {}", by.join(" + ")))
            })
            .collect();
        if !marks.is_empty() {
            text(&format!("Won on  {}", marks.join(",  ")), x + 340.0, y + 26.0, 16.0, GOLD);
        }
        let stages = |c: &str| MAPS.iter().position(|m| m.0 == c).map_or(1, |i| page.stages[i]);
        let perks: Vec<String> = UNLOCKS.iter().filter(|u| u.1 == m.0).map(|&(p, _, n)| {
            let when = if app.progress.unlocked(Item::Perk(p), stages) { "open".into() } else if n == 0 { "clear all stages".into() } else { format!("clear stage {n}") };
            format!("{} ({when})", Item::Perk(p).name())
        }).collect();
        let line = format!("Perks: {}", perks.join(",  "));
        text(&line, x + 10.0, y + 94.0, fit(&line, 14.0, 880.0), DIM);
    }
    let y = row_y(MAPS.len()) + 8.0;
    text("Mode", x, y + 70.0, 20.0, INK);
    text("Mutators", x, y + 110.0, 20.0, INK);
    for (r, label, act, active) in buttons(app, page) {
        let lit = active || r.contains(app.mouse);
        if let CityAct::Mutator(m) = act {
            if r.contains(app.mouse) {
                text(m.about(), x + 100.0, y + 182.0, 18.0, GOLD);
            }
        }
        draw_rectangle(r.x, r.y, r.w, r.h, if lit { Color::new(0.16, 0.36, 0.42, 1.0) } else { Color::new(0.11, 0.11, 0.15, 1.0) });
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, if active { INK } else { DIM });
        text(&label, r.x + 10.0, r.y + r.h * 0.5 + 6.0, fit(&label, 19.0, r.w - 20.0), INK);
    }
}
