//! HUD, clickable buttons, cursor ghost and tooltips. Small dark panels in the built-in monospace font.

use crate::map::{p, point_in, Ability, P};
use crate::sim::{badge_steps, hit_damage, BADGES, PARA_ARRIVAL, Deploy, Item, HULL, ROWS, stage_badge, magazine, Card, CALL_RADIUS, CLUSTER_RADIUS, Game, Kind, Order, Phase, Unit, GATE_COST, TALLY};
use crate::keys::{Act, TABLE};
use crate::tuning::Tuning;
use crate::view::{self, BOTTOM, TOP};
use crate::{Action, App, Sel, Tool};
use macroquad::prelude::*;

pub(crate) const INK: Color = Color::new(0.85, 0.86, 0.90, 1.0);
pub(crate) const DIM: Color = Color::new(0.52, 0.54, 0.62, 1.0);
const PANEL: Color = Color::new(0.07, 0.07, 0.10, 0.94);

pub struct Button {
    pub rect: Rect,
    pub label: String,
    /// Right-aligned note, usually the price.
    pub note: String,
    pub action: Action,
    pub active: bool,
}

pub(crate) fn button(x: f32, y: f32, w: f32, h: f32, label: impl Into<String>, note: impl Into<String>, action: Action, active: bool) -> Button {
    Button { rect: Rect::new(x, y, w, h), label: label.into(), note: note.into(), action, active }
}

// shortcut: fixed column positions, fine down to about 1250 px wide; reflow if smaller windows matter.
const COLUMNS: [(&str, f32); 3] = [("DEPLOY", 12.0), ("CIVILIANS", 396.0), ("BUILD", 580.0)];
const COLUMN_W: f32 = 176.0;

pub(crate) enum Value<'a> {
    Real(&'a mut f32),
    Whole(&'a mut u32),
}
pub(crate) type Knob = (&'static str, f32, f32, f32, fn(&mut Tuning) -> Value<'_>);

/// Every `Tuning` field: label, step, min, max.
const KNOBS: &[Knob] = &[
    ("Zombie speed min (m/s)", 2.0, 0.0, 60.0, |t| Value::Real(&mut t.zombie_speed_min)),
    ("Zombie speed max (m/s)", 2.0, 0.0, 80.0, |t| Value::Real(&mut t.zombie_speed_max)),
    ("Zombie HP grows after (s)", 15.0, 0.0, 600.0, |t| Value::Real(&mut t.zombie_hp_delay)),
    ("Zombie HP per minute", 0.5, 0.0, 30.0, |t| Value::Real(&mut t.zombie_hp_per_minute)),
    ("Zombie HP maximum", 5.0, 1.0, 200.0, |t| Value::Real(&mut t.zombie_hp_max)),
    ("Bite damage to walls /s", 2.0, 0.0, 200.0, |t| Value::Real(&mut t.bite_wall_dps)),
    ("Show outbreak places (0/1)", 1.0, 0.0, 1.0, |t| Value::Whole(&mut t.show_outbreaks)),
    ("Outbreak distance from edge", 0.05, 0.0, 0.4, |t| Value::Real(&mut t.outbreak_edge_margin)),
    ("Hordes per km2", 0.5, 0.5, 40.0, |t| Value::Real(&mut t.outbreaks_per_km2)),
    ("Fewest hordes", 1.0, 1.0, 40.0, |t| Value::Whole(&mut t.outbreaks_min)),
    ("Artillery favours zones", 0.25, 0.0, 10.0, |t| Value::Real(&mut t.target_zone_weight)),
    ("Artillery randomness", 0.1, 0.0, 3.0, |t| Value::Real(&mut t.target_randomness)),
    ("Mortar shell speed (m/s)", 10.0, 20.0, 500.0, |t| Value::Real(&mut t.mortar_shell_speed)),
    ("Zombies per outbreak", 5.0, 1.0, 500.0, |t| Value::Whole(&mut t.outbreak_size)),
    ("Civilian walk speed", 1.0, 0.0, 30.0, |t| Value::Real(&mut t.civ_calm_speed)),
    ("Civilian panic speed", 1.0, 0.0, 40.0, |t| Value::Real(&mut t.civ_panic_speed)),
    ("Civilian panic radius (m)", 5.0, 0.0, 200.0, |t| Value::Real(&mut t.civ_panic_radius)),
    ("Civilian reaction (s)", 0.1, 0.0, 5.0, |t| Value::Real(&mut t.civ_reaction)),
    ("Zombie sight (m)", 5.0, 0.0, 200.0, |t| Value::Real(&mut t.zombie_sight)),
    ("Zombie wander", 0.05, 0.0, 2.0, |t| Value::Real(&mut t.zombie_wander)),
    ("Gate detour cost (m)", 10.0, 0.0, 1000.0, |t| Value::Real(&mut t.zombie_gate_cost)),
    ("Wall detour cost (m)", 10.0, 0.0, 1000.0, |t| Value::Real(&mut t.zombie_wall_cost)),
    ("Explosive mutant share", 0.1, 0.0, 1.0, |t| Value::Real(&mut t.explosive_share)),
    ("Shielded mutant share", 0.1, 0.0, 1.0, |t| Value::Real(&mut t.shielded_share)),
    ("Swimmer mutant share", 0.1, 0.0, 1.0, |t| Value::Real(&mut t.swimmer_share)),
    ("Giant mutant share", 0.1, 0.0, 1.0, |t| Value::Real(&mut t.giant_share)),
    ("Mutant HP multiplier", 0.5, 0.5, 20.0, |t| Value::Real(&mut t.mutant_hp_multiplier)),
    ("Shield blocks damage", 1.0, 0.0, 50.0, |t| Value::Real(&mut t.shield_block)),
    ("Mosh pit every (s, 0 off)", 5.0, 0.0, 300.0, |t| Value::Real(&mut t.mosh_interval)),
    ("Wall warning at health", 0.05, 0.05, 0.9, |t| Value::Real(&mut t.wall_warning)),
    ("Die out at zombies left", 10.0, 0.0, 500.0, |t| Value::Whole(&mut t.die_out_count)),
    ("Bitten rise after (s)", 0.25, 0.0, 10.0, |t| Value::Real(&mut t.turn_delay)),
    ("Die out after quiet (s)", 10.0, 10.0, 600.0, |t| Value::Real(&mut t.die_out_wait)),
    ("Mosh pits from stage", 1.0, 1.0, 20.0, |t| Value::Whole(&mut t.mosh_from_stage)),
    ("Cash multiplier", 0.25, 0.0, 10.0, |t| Value::Real(&mut t.cash_multiplier)),
    ("Stage cash: base", 100.0, 0.0, 20000.0, |t| Value::Whole(&mut t.cash_base)),
    ("Stage cash: for the crowd", 250.0, 0.0, 50000.0, |t| Value::Whole(&mut t.cash_crowd)),
    ("Stage cash: half of it at (people)", 1000.0, 1000.0, 200000.0, |t| Value::Whole(&mut t.cash_half)),
    ("Extra skill points", 1.0, 0.0, 99.0, |t| Value::Whole(&mut t.skill_points)),
    ("Garrison damage", 1.0, 0.0, 100.0, |t| Value::Real(&mut t.weapons[Kind::Garrison as usize].damage)),
    ("Sniper damage", 5.0, 0.0, 1000.0, |t| Value::Real(&mut t.weapons[Kind::Sniper as usize].damage)),
    ("Turret damage", 1.0, 0.0, 100.0, |t| Value::Real(&mut t.weapons[Kind::Turret as usize].damage)),
    ("Railgun damage", 1.0, 0.0, 500.0, |t| Value::Real(&mut t.weapons[Kind::Railgun as usize].damage)),
    ("Mortar damage", 1.0, 0.0, 500.0, |t| Value::Real(&mut t.weapons[Kind::Mortar as usize].damage)),
    ("Mortar blast radius (m)", 5.0, 0.0, 500.0, |t| Value::Real(&mut t.weapons[Kind::Mortar as usize].radius)),
    ("Mortar reload (s)", 1.0, 0.0, 120.0, |t| Value::Real(&mut t.weapons[Kind::Mortar as usize].reload)),
    ("Howitzer damage", 5.0, 0.0, 1000.0, |t| Value::Real(&mut t.weapons[Kind::Howitzer as usize].damage)),
    ("Howitzer blast radius (m)", 10.0, 0.0, 500.0, |t| Value::Real(&mut t.weapons[Kind::Howitzer as usize].radius)),
    ("MLRS damage", 1.0, 0.0, 500.0, |t| Value::Real(&mut t.weapons[Kind::Mlrs as usize].damage)),
    ("MLRS reload (s)", 5.0, 0.0, 300.0, |t| Value::Real(&mut t.weapons[Kind::Mlrs as usize].reload)),
    ("Mine damage", 5.0, 0.0, 1000.0, |t| Value::Real(&mut t.weapons[Kind::Mine as usize].damage)),
    ("Mine blast radius (m)", 5.0, 0.0, 500.0, |t| Value::Real(&mut t.weapons[Kind::Mine as usize].radius)),
    ("C4 blast radius (m)", 10.0, 0.0, 1000.0, |t| Value::Real(&mut t.weapons[Kind::C4 as usize].radius)),
    ("Outside-zone gun delay (s)", 1.0, 0.0, 60.0, |t| Value::Real(&mut t.outside_delay)),
];

/// Page 0 is the game, page 1 the vehicles and troops.
fn knobs() -> [(usize, &'static [Knob]); 2] {
    [(0, KNOBS), (KNOBS.len(), crate::tuning_vehicles::KNOBS)]
}

pub fn turn(t: &mut Tuning, knob: usize, dir: i32) {
    let [(_, a), (n, b)] = knobs();
    let (_, step, min, max, get) = if knob < n { a[knob] } else { b[knob - n] };
    match get(t) {
        // Rounded so repeated 0.1 steps reach a clean 0.
        Value::Real(v) => *v = (((*v + step * dir as f32) * 100.0).round() / 100.0).clamp(min, max),
        Value::Whole(v) => *v = (*v as f32 + step * dir as f32).clamp(min, max) as u32,
    }
}

fn rows(page: bool) -> usize {
    knobs()[page as usize].1.len().div_ceil(2)
}

/// Rows close up on small screens so the bottom buttons stay in view.
fn row_height(page: bool) -> f32 {
    ((screen_height() - 110.0) / rows(page) as f32).clamp(16.0, 27.0)
}

fn panel_rect(page: bool) -> Rect {
    let (w, h) = (1040.0, rows(page) as f32 * row_height(page) + 110.0);
    Rect::new((screen_width() - w) * 0.5, ((screen_height() - h) * 0.5).max(0.0), w, h)
}

/// Where knob `i` of the page sits: column left edge and row top.
fn slot(page: bool, i: usize) -> (f32, f32) {
    let r = panel_rect(page);
    (r.x + 520.0 * (i / rows(page)) as f32, r.y + 56.0 + (i % rows(page)) as f32 * row_height(page))
}

fn panel_buttons(app: &App) -> Vec<Button> {
    let (page, quality) = (app.vehicle_page, app.cam.quality);
    let r = panel_rect(page);
    let (first, list) = knobs()[page as usize];
    let mut out = Vec::new();
    for i in 0..list.len() {
        let (x, y) = slot(page, i);
        out.push(button(x + 372.0, y, 32.0, row_height(page) - 3.0, " -", "", Action::Turn(first + i, -1), false));
        out.push(button(x + 472.0, y, 32.0, row_height(page) - 3.0, " +", "", Action::Turn(first + i, 1), false));
    }
    let y = r.y + r.h - 44.0;
    out.push(button(r.x + 16.0, y, 156.0, 32.0, "Reset to defaults", "", Action::ResetTuning, false));
    out.push(button(r.x + 182.0, y, 156.0, 32.0, if page { "Game rules" } else { "Vehicles" }, "", Action::Page, false));
    out.push(button(r.x + 348.0, y, 156.0, 32.0, format!("[{}] Close", app.keys.label(Act::Panel)), "", Action::Panel, true));
    out.push(button(r.x + 514.0, y, 220.0, 32.0, format!("Graphics: {}", crate::QUALITY[quality as usize]), "", Action::Quality, false));
    out
}

fn control_panel(app: &App) {
    let page = app.vehicle_page;
    let r = panel_rect(page);
    draw_rectangle(0.0, 0.0, screen_width(), screen_height(), Color::new(0.0, 0.0, 0.0, 0.45));
    panel(r);
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, DIM);
    text("CONTROL PANEL - game is paused", r.x + 16.0, r.y + 32.0, 24.0, INK);
    let mut t = app.game.tune.clone();
    for (i, (label, _, _, _, get)) in knobs()[page as usize].1.iter().enumerate() {
        let (x, top) = slot(page, i);
        let y = top + 18.0;
        text(label, x + 16.0, y, 18.0, INK);
        let value = match get(&mut t) {
            Value::Real(v) => format!("{}", (*v * 100.0).round() / 100.0),
            Value::Whole(v) => v.to_string(),
        };
        centered(&value, x + 438.0, y, 18.0, GOLD);
    }
}

/// Two columns of actions, each with its key as a button.
const KEY_ROWS: usize = TABLE.len().div_ceil(2);

fn keys_rect() -> (Rect, f32) {
    let row = ((screen_height() - 140.0) / KEY_ROWS as f32).clamp(16.0, 27.0);
    let (w, h) = (900.0, KEY_ROWS as f32 * row + 140.0);
    (Rect::new((screen_width() - w) * 0.5, ((screen_height() - h) * 0.5).max(0.0), w, h), row)
}

fn key_slot(i: usize) -> (f32, f32, f32) {
    let (r, row) = keys_rect();
    (r.x + 450.0 * (i / KEY_ROWS) as f32, r.y + 56.0 + (i % KEY_ROWS) as f32 * row, row)
}

fn key_buttons(app: &App, waiting: Option<Act>) -> Vec<Button> {
    let r = keys_rect().0;
    let mut out: Vec<Button> = TABLE
        .iter()
        .enumerate()
        .map(|(i, &(a, ..))| {
            let (x, y, row) = key_slot(i);
            let label = if waiting == Some(a) { "press a key".into() } else { app.keys.label(a) };
            button(x + 300.0, y, 130.0, row - 3.0, label, "", Action::Rebind(a), waiting == Some(a))
        })
        .collect();
    let y = r.y + r.h - 44.0;
    out.push(button(r.x + 16.0, y, 180.0, 32.0, "AZERTY preset", "", Action::Preset(true), app.keys.azerty));
    out.push(button(r.x + 206.0, y, 180.0, 32.0, "QWERTY preset", "", Action::Preset(false), !app.keys.azerty));
    out.push(button(r.x + 396.0, y, 180.0, 32.0, "Reset keys", "", Action::Preset(app.keys.azerty), false));
    out.push(button(r.x + r.w - 196.0, y, 180.0, 32.0, format!("[{}] Close", app.keys.label(Act::Cancel)), "", Action::Panel, false));
    out
}

fn key_menu(app: &App, warning: &str) {
    let r = keys_rect().0;
    draw_rectangle(0.0, 0.0, screen_width(), screen_height(), Color::new(0.0, 0.0, 0.0, 0.45));
    panel(r);
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, DIM);
    text("KEYS - click a key to change it", r.x + 16.0, r.y + 32.0, 24.0, INK);
    for (i, &(_, name, _, second)) in TABLE.iter().enumerate() {
        let (x, y, row) = key_slot(i);
        let base = y + row * 0.5 + 4.0;
        text(name, x + 16.0, base, 18.0, INK);
        if let Some(k) = second {
            let s = format!("or {}", app.keys.name(k));
            text(&s, x + 292.0 - width(&s, 16.0), base, 16.0, DIM);
        }
    }
    text(warning, r.x + 16.0, r.y + r.h - 58.0, 20.0, GOLD);
}

/// What a click with no tool selects: a sniper's icon first, then a special building's roof or footprint.
pub fn pick_at(app: &App, s: Vec2) -> Option<Sel> {
    let g = &app.game;
    let at = app.cam.to_world(s);
    let icon = (0..g.units.len())
        .filter(|&i| !g.units[i].dead)
        .map(|i| (i, view::unit_screen(&app.cam, g, &g.units[i]).distance(s)))
        .filter(|&(_, d)| d <= view::unit_size(&app.cam).max(12.0))
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((i, _)) = icon {
        return Some(Sel::Unit(i));
    }
    let reach = (view::gate_half(&app.cam) * app.cam.zoom).max(18.0);
    let gate = (0..g.gates.len())
        .map(|i| (i, app.cam.to_screen(g.gates[i].at).distance(s)))
        .filter(|&(_, d)| d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((i, _)) = gate {
        return Some(Sel::Gate(i));
    }
    let special = g.specials.iter().position(|x| {
        let b = &g.map.buildings[x.building];
        let roof: Vec<P> = b.poly.iter().map(|&q| view::lift(&app.cam, app.cam.to_screen(q), b.height)).map(|v| p(v.x, v.y)).collect();
        point_in(&roof, p(s.x, s.y)) || g.building_under(at) == Some(x.building)
    });
    if let Some(i) = special {
        return Some(Sel::Special(i));
    }
    // Anywhere else on a gun's roof.
    g.units.iter().position(|u| !u.dead && u.building.is_some() && u.building == g.building_under(at)).map(Sel::Unit)
}

/// The 30 degree field of fire of a cone weapon.
fn cone(app: &App, u: &Unit) {
    let g = &app.game;
    let (Some(half), Some((min, max))) = (u.kind.cone(), g.reach(u)) else { return };
    let r = max * g.bonus(Ability::RadioTower, u.pos, 0.5, 0.25);
    let at = |i: i32, d: f32| {
        let a = u.aim - half + 2.0 * half * i as f32 / 10.0;
        p(u.pos.x + a.cos() * d, u.pos.y + a.sin() * d)
    };
    let col = Color::new(0.8, 0.9, 1.0, 0.85);
    view::draw_seen(&app.cam, g, u, min, r, Color::new(0.75, 0.45, 1.0, 0.22));
    for i in 0..10 {
        for d in [min, r] {
            view::line(&app.cam, at(i, d), at(i + 1, d), 1.5, col);
        }
    }
    for i in [0, 10] {
        view::line(&app.cam, at(i, min), at(i, r), 1.5, col);
    }
}

fn range_of(app: &App, u: &Unit) {
    if u.kind.cone().is_some() {
        cone(app, u);
    } else {
        view::range(&app.cam, &app.game, u);
    }
}

fn effect(a: Ability) -> [&'static str; 2] {
    match a {
        Ability::Broadcast => ["Calls outside civilians calmly to your", "gates, overriding panic."],
        Ability::RadioTower => ["Units in radius get +50% firing range", "(+25% per extra tower)."],
        Ability::Police => ["Sends out an officer every 2 s (max 100)", "to guard walls or pursue."],
        Ability::Militia => ["When its zone is breached, arms 35% of", "nearby civilians (no longer saved)."],
        Ability::Speed => ["The gun on this roof fires 60% faster.", "Needs no safe zone."],
        Ability::Range => ["The gun on this roof reaches 40% further.", "Needs no safe zone."],
        Ability::Discount => ["The gun on this roof and its upgrades", "cost 60% less. Needs no safe zone."],
        Ability::Supply => ["Units in radius reload 30% faster", "(+15% per extra Supply)."],
        Ability::CommandPost => ["Guns in radius fire 25% faster", "(+12.5% per extra post)."],
        Ability::Budget => ["Placing units in radius costs 20% less", "(traps and battleships too)."],
        Ability::Repair => ["Heals standing safe zone walls in radius,", "40 HP/s (+20 per extra Repair)."],
        Ability::Medic => ["Officers in radius survive their", "first zombie bite."],
        Ability::Airlift => ["Flies 5 civilians per second out of the", "zone; they count as saved."],
        Ability::Evacuate => ["Evacuates 5 civilians per second from", "the zone; they count as saved."],
        Ability::Explosive => ["Explodes when a blast touches it,", "killing people nearby."],
    }
}

/// The other abilities a selected special building can switch between.
fn choices(app: &App, i: usize) -> Vec<Ability> {
    let class = app.game.specials[i].ability.class();
    let all: Vec<Ability> = Ability::ALL.into_iter().filter(|a| a.class() == class).collect();
    if all.len() > 1 && app.game.phase == Phase::Planning { all } else { Vec::new() }
}

/// Below the stats box, on the right.
fn info_rect(app: &App, i: usize) -> Rect {
    let n = choices(app, i).len() as f32;
    let police = (app.game.specials[i].ability == Ability::Police) as u8 as f32;
    let rows = n + police;
    Rect::new(screen_width() - 312.0, 162.0, 300.0, 160.0 + if rows > 0.0 { rows * 26.0 + 8.0 } else { 0.0 })
}

fn unit_stats(g: &Game, u: &Unit) -> Vec<(&'static str, String)> {
    let w = g.tune.weapons[u.kind as usize];
    let mut out = vec![("Damage", format!("{:.0}", hit_damage(&g.tune, u.kind, u.level)))];
    if u.kind.on_roof() {
        out.push(("Fire rate", if w.rate < 1.0 { format!("{:.0} a minute", w.rate * 60.0) } else { format!("{:.1} a second", w.rate) }));
        let (lo, hi) = g.reach(u).unwrap_or((0.0, 0.0));
        out.push(("Range", if lo > 0.0 { format!("{lo:.0}-{hi:.0} m") } else { format!("{hi:.0} m") }));
    }
    if w.radius > 0.0 {
        out.push(("Blast", format!("{:.0} m", w.radius)));
    }
    if u.kind.on_roof() {
        out.push(("Ammo", format!("{}/{}", u.ammo.min(magazine(&g.tune, u.kind, u.level)), magazine(&g.tune, u.kind, u.level))));
        out.push(("Reload", format!("{:.0} s", w.reload)));
        out.push(("Reloads left", match u.kind {
            Kind::Turret => "none".into(),
            _ if view::supplied(g, u) => "unlimited".into(),
            _ => u.reloads.to_string(),
        }));
        out.push(("Kills", u.kills.to_string()));
    }
    out.push(("Value", format!("${}", u.paid)));
    out
}

/// A garrison's upgrade is easy to overrate, so its panel says what it buys.
fn magazine_note(g: &Game, u: &Unit) -> bool {
    u.kind == Kind::Garrison && g.phase == Phase::Planning && Game::upgrade_cost(u).is_some()
}

/// Where the unit panel sits, its two buttons included.
fn unit_rect(app: &App, i: usize) -> Rect {
    let rows = app.game.units.get(i).map_or(0, |u| unit_stats(&app.game, u).len());
    let buttons = if app.game.phase == Phase::Planning { 58.0 } else { 0.0 };
    let note = if app.game.units.get(i).is_some_and(|u| magazine_note(&app.game, u)) { 19.0 } else { 0.0 };
    Rect::new(screen_width() - 312.0, 162.0, 300.0, 42.0 + rows as f32 * 19.0 + note + buttons)
}

/// One (name, placed, kills, spent) row per kind of gun or trap, plus one per other source that
/// has killed (nothing placed or spent), most kills first.
/// `split`: a row for each kind of vehicle, for the end screen.
fn kind_totals(g: &Game, split: bool) -> Vec<(&'static str, usize, u32, i32)> {
    let mut rows: Vec<(&str, usize, u32, i32)> = Vec::new();
    for u in &g.units {
        match rows.iter_mut().find(|row| row.0 == u.kind.name()) {
            Some(row) => (row.1, row.2, row.3) = (row.1 + 1, row.2 + u.kills, row.3 + u.paid),
            None => rows.push((u.kind.name(), 1, u.kills, u.paid)),
        }
    }
    let vehicles = crate::sim::VKind::CARDS.iter().chain([&crate::sim::VKind::Battleship]).map(|&v| (v.name(), g.vehicle_kills[v as usize]));
    let tally = TALLY.iter().copied().zip(g.tally).filter(|row| !(split && row.0 == "Vehicles"));
    for (name, kills) in tally.chain(vehicles.filter(|_| split)).filter(|row| row.1 > 0) {
        // Seek & Destroy crews count with their garrisons.
        match rows.iter_mut().find(|row| row.0 == name) {
            Some(row) => row.2 += kills,
            None => rows.push((name, 0, kills, 0)),
        }
    }
    rows.sort_by_key(|row| std::cmp::Reverse(row.2));
    rows
}

/// The kill totals box, under the stats.
fn totals_rect(g: &Game) -> Rect {
    let rows = kind_totals(g, false).iter().filter(|row| row.2 > 0).count();
    Rect::new(screen_width() - 200.0, 156.0, 200.0, 24.0 + rows as f32 * 19.0)
}

fn gate_rect(app: &App) -> Rect {
    let buttons = if app.game.phase == Phase::Planning { 58.0 } else { 0.0 };
    Rect::new(screen_width() - 312.0, 162.0, 300.0, 99.0 + buttons)
}

fn list_shown(app: &App) -> bool {
    app.game.phase == Phase::Battle && app.selected.is_none() && kind_totals(&app.game, false).iter().any(|row| row.2 > 0)
}

fn selection(app: &App) {
    let g = &app.game;
    // Special buildings that need a zone, live while one is drawn or a corner dragged.
    let drawn = drawn_zone(app);
    let mut zones: Vec<Vec<P>> = Vec::new();
    for (z, zone) in g.zones.iter().enumerate().filter(|(_, z)| z.closed && !z.breached) {
        let mut poly = zone.poly.clone();
        if let Some((_, i)) = app.corner.filter(|c| c.0 == z) {
            poly[i] = g.into_stage(app.cam.to_world(app.mouse));
        }
        zones.push(poly);
    }
    zones.extend(drawn);
    let zones: Vec<&[P]> = zones.iter().map(|z| &z[..]).collect();
    for (i, at, out) in view::enclosure(&app.cam, g, &zones).into_iter().filter(|_| g.phase == Phase::Planning) {
        let under = g.building_under(app.cam.to_world(app.mouse)) == Some(g.specials[i].building);
        let at = app.cam.to_screen(at);
        if app.cam.zoom < 0.5 && !under && at.distance(app.mouse) > 30.0 {
            continue;
        }
        let line = format!("{}: {out}% is outside the zone", g.specials[i].ability.name());
        let wide = measure_text(&line, None, 18, 1.0).width;
        panel(Rect::new(at.x - wide * 0.5 - 8.0, at.y - 18.0, wide + 16.0, 26.0));
        text(&line, at.x - wide * 0.5, at.y, 18.0, Color::new(1.0, 0.6, 0.4, 1.0));
    }
    // A working Broadcast shows its reach.
    for s in g.specials.iter().filter(|s| s.ability == Ability::Broadcast && s.active) {
        let (r, gr, b) = s.ability.color();
        view::circle(&app.cam, s.pos, s.radius, 2.0, Color::from_rgba(r, gr, b, 150));
    }
    match app.selected {
        Some(Sel::Unit(i)) => {
            if let Some(u) = g.units.get(i).filter(|u| !u.dead) {
                range_of(app, u);
                let q = unit_rect(app, i);
                panel(q);
                draw_rectangle_lines(q.x, q.y, q.w, q.h, 2.0, SKYBLUE);
                text(&format!("{}  level {}", u.kind.name(), u.level + 1), q.x + 10.0, q.y + 24.0, 22.0, INK);
                let now = unit_stats(g, u);
                // What one more level would change, shown beside what it is now.
                let next = (g.phase == Phase::Planning && Game::upgrade_cost(u).is_some()).then(|| unit_stats(g, &Unit { level: u.level + 1, ..u.clone() }));
                for (k, (label, value)) in now.iter().enumerate() {
                    let y = q.y + 50.0 + k as f32 * 19.0;
                    text(label, q.x + 10.0, y, 17.0, DIM);
                    text(value, q.x + 110.0, y, 17.0, INK);
                    if let Some(better) = next.as_ref().map(|n| &n[k].1).filter(|&b| b != value) {
                        text(&format!("-> {better}"), q.x + 118.0 + width(value, 17.0), y, 17.0, Color::new(0.45, 1.0, 0.55, 1.0));
                    }
                }
                if magazine_note(g, u) {
                    text("Level up: bigger magazine only", q.x + 10.0, q.y + 50.0 + now.len() as f32 * 19.0, 17.0, GOLD);
                }
            }
        }
        Some(Sel::Gate(i)) if i < g.gates.len() => {
            view::circle(&app.cam, g.gates[i].at, view::gate_half(&app.cam) * 1.3, 2.0, SKYBLUE);
            let q = gate_rect(app);
            panel(q);
            draw_rectangle_lines(q.x, q.y, q.w, q.h, 2.0, SKYBLUE);
            let level = g.gates[i].level;
            text(&format!("Gate  level {}", level + 1), q.x + 10.0, q.y + 24.0, 22.0, INK);
            let (left, full) = g.gate_hp(i);
            let next = g.gate_upgrade_cost(i).map_or("top level".into(), |_| format!("{:.0} health", Game::level_hp(level + 1)));
            for (k, (label, value)) in [("Health", format!("{left:.0} / {full:.0}")), ("Next level", next), ("Value", format!("${}", g.gates[i].paid))].into_iter().enumerate() {
                let y = q.y + 50.0 + k as f32 * 19.0;
                text(label, q.x + 10.0, y, 17.0, DIM);
                text(&value, q.x + 110.0, y, 17.0, INK);
            }
        }
        Some(Sel::Gate(_)) => {}
        Some(Sel::Special(i)) => {
            let Some(s) = g.specials.get(i) else { return };
            let (r, gr, b) = s.ability.color();
            let color = Color::from_rgba(r, gr, b, 255);
            view::fill_building(&app.cam, g, s.building, Color::new(1.0, 1.0, 1.0, 0.35));
            if s.radius > 0.0 {
                view::circle(&app.cam, s.pos, s.radius, 2.0, color);
            }
            let q = info_rect(app, i);
            panel(q);
            draw_rectangle_lines(q.x, q.y, q.w, q.h, 2.0, color);
            let x = q.x + 10.0;
            text(&format!("{} building", s.ability.class()), x, q.y + 22.0, 22.0, color);
            let height = format!("Height {:.0} m", g.map.buildings[s.building].height);
            let radius = if s.radius > 0.0 { format!("   Radius {:.0} m", s.radius) } else { String::new() };
            text(&format!("{height}{radius}"), x, q.y + 44.0, 17.0, DIM);
            text(s.ability.name(), x, q.y + 72.0, 22.0, INK);
            for (k, line) in effect(s.ability).iter().enumerate() {
                text(line, x, q.y + 94.0 + k as f32 * 18.0, 16.0, INK);
            }
            let why = g.special_off(i);
            let col = if why.is_none() { Color::new(0.45, 1.0, 0.55, 1.0) } else { Color::new(1.0, 0.6, 0.4, 1.0) };
            text(why.as_deref().unwrap_or("Active"), x, q.y + 144.0, 16.0, col);
        }
        None => {}
    }
}

pub fn buttons(app: &App) -> Vec<Button> {
    if app.panel.is_some() {
        return match &app.keys_page {
            Some(page) => key_buttons(app, page.waiting),
            None => panel_buttons(app),
        };
    }
    // The loadout screen handles its own clicks.
    if app.loadout {
        return Vec::new();
    }
    let g = &app.game;
    let (w, h) = (screen_width(), screen_height());
    let mut out = Vec::new();
    let tool = |t: Tool| (Action::Pick(t), app.tool == t);
    let k = |a: Act, what: &str| format!("[{}] {what}", app.keys.label(a));
    if app.versus.is_none() {
        out.push(button(8.0, 134.0, 118.0, 22.0, "Keys...", "", Action::Keys, false));
        if g.phase == Phase::Planning && crate::versus::ON {
            out.push(button(320.0, 134.0, 150.0, 22.0, "TWO PLAYERS", "", Action::Versus(crate::versus::VAct::Open), true));
        }
    }
    let volume = if app.sound.muted { "Sound off".into() } else { format!("Sound {}%", app.sound.volume) };
    out.push(button(130.0, 134.0, 34.0, 22.0, "-", "", Action::Volume(-1), false));
    out.push(button(168.0, 134.0, 110.0, 22.0, volume, "", Action::Mute, app.sound.muted));
    out.push(button(282.0, 134.0, 34.0, 22.0, "+", "", Action::Volume(1), false));
    // The view selector, on the left under the loadout hint.
    if matches!(g.phase, Phase::Planning | Phase::Battle) {
        for (i, label) in ["Normal".into(), k(Act::View, "Buildings"), "Ground".into()].into_iter().enumerate() {
            out.push(button(8.0 + i as f32 * 122.0, 108.0, 118.0, 22.0, label, "", Action::View(i as u8), app.view == i as u8));
        }
    }
    match g.phase {
        Phase::Planning => {
            let gate = format!("${GATE_COST}");
            let cost = |k: Kind| format!("${}", g.tune.weapons[k as usize].cost);
            let garrison = g.tune.weapons[Kind::Garrison as usize].cost;
            // The deploy column shows what the loadout has on the keys.
            let deploy = (0..ROWS[0]).filter_map(|i| {
                let Some(Item::Deploy(d)) = g.equipped[0][i] else { return None };
                let (note, t) = match d {
                    Deploy::Unit(Kind::Garrison) => (format!("${garrison}-{}", 15 * garrison), Tool::Place(Kind::Garrison)),
                    Deploy::Unit(k) => (cost(k), Tool::Place(k)),
                    Deploy::Ship => (format!("${}+", g.tune.vehicles[7].cost), Tool::Ship),
                };
                Some((k(crate::loadout_ui::SLOTS[i], Item::Deploy(d).name()), note, t))
            });
            let columns: [Vec<(String, String, Tool)>; 3] = [
                deploy.collect(),
                vec![(k(Act::Corridor, "Corridor"), "from $30".into(), Tool::Corridor), (k(Act::Hold, "Hold"), "from $32".into(), Tool::Hold)],
                vec![(k(Act::Zone, "Safe Zone"), "from $100".into(), Tool::Zone), (k(Act::Wall, "Wall"), "from $25".into(), Tool::Wall), (k(Act::Gate, "Gate"), gate, Tool::Gate), (k(Act::Upgrade, "Upgrade"), String::new(), Tool::Upgrade), (k(Act::Refund, "Refund"), String::new(), Tool::Refund)],
            ];
            for (col, rows) in columns.iter().enumerate() {
                // DEPLOY and BUILD wrap into a second sub-column after four rows.
                for (i, (label, note, t)) in rows.iter().cloned().enumerate() {
                    let (a, on) = tool(t);
                    let x = COLUMNS[col].1 + (i / 4) as f32 * (COLUMN_W + 8.0);
                    out.push(button(x, h - BOTTOM + 24.0 + (i % 4) as f32 * 23.0, COLUMN_W, 21.0, label, note, a, on));
                }
            }
            out.push(button(w - 372.0, h - BOTTOM + 24.0, 128.0, 22.0, k(Act::Classes, "Classes"), "", Action::Classes, app.classes));
            out.push(button(w - 372.0, h - BOTTOM + 70.0, 128.0, 22.0, "Ranges", "", Action::Ranges, app.ranges));
            out.push(button(w - 372.0, h - BOTTOM + 47.0, 128.0, 22.0, k(Act::Panel, "Control"), "", Action::Panel, false));
            let x = w - 232.0;
            out.push(button(x, h - BOTTOM + 18.0, 220.0, 28.0, k(Act::Ready, "READY"), "", Action::Ready, true));
            out.push(button(x, h - BOTTOM + 48.0, 220.0, 28.0, k(Act::Loadout, "LOADOUT"), format!("{} SP", g.sp), Action::Loadout, false));
            out.push(button(x, h - BOTTOM + 79.0, 220.0, 19.0, "REFUND ALL", "", Action::RefundAll, false));
            if !app.custom_map {
                out.push(button(x, h - BOTTOM + 100.0, 220.0, 19.0, k(Act::SwitchMap, "City"), g.map.name.clone(), Action::SwitchMap, false));
            }
        }
        Phase::Battle => {
            // Bought cards, bottom left, each under its slot's key.
            for (n, (i, c)) in g.owned().into_iter().enumerate() {
                let (a, on) = tool(Tool::Card(c));
                // The full name runs into the count.
                let name = if c == Card::Demolition { "Demolition" } else { c.name() };
                out.push(button(12.0 + n as f32 * 188.0, h - 48.0, 182.0, 34.0, k(crate::loadout_ui::SLOTS[i], name), match c {
                    Card::Vehicle(k) if g.rearming(k).is_some() => format!("x{} {:.0}s", g.uses_left(c), g.rearming(k).unwrap().ceil()),
                    _ if g.lock_left(c) > 0.0 => format!("x{} in {:.0}s", g.uses_left(c), g.lock_left(c).ceil()),
                    _ => format!("x{}{}", g.uses_left(c), g.recharge_in(c).map_or(String::new(), |t| format!(" +{t:.0}s"))),
                }, a, on));
            }
            let has = |k: Kind| g.units.iter().any(|u| u.kind == k && !u.dead);
            if has(Kind::C4) || has(Kind::Napalm) {
                // Napalm goes off at once; C4 alone is not armed yet.
                let left = g.tune.weapons[Kind::C4 as usize].reload - g.time;
                let wait = if left > 0.0 && !has(Kind::Napalm) { format!("in {:.0}s", left.ceil()) } else { String::new() };
                out.push(button(12.0, h - 86.0, 170.0, 34.0, k(Act::Detonate, "Detonate"), wait, Action::Detonate, false));
            }
            let x = w - 132.0;
            out.push(button(x, h - 218.0, 120.0, 26.0, k(Act::Classes, "Classes"), "", Action::Classes, app.classes));
            out.push(button(x, h - 274.0, 120.0, 26.0, "Ranges", "", Action::Ranges, app.ranges));
            out.push(button(x, h - 246.0, 120.0, 26.0, k(Act::Panel, "Control"), "", Action::Panel, false));
            for (i, (a, what, s)) in [(Act::Speed1, "1/2x", 0.5), (Act::Speed2, "1x", 1.0), (Act::Speed3, "2x", 2.0), (Act::Speed4, "4x", 4.0), (Act::Speed5, "8x", 8.0)].into_iter().enumerate() {
                out.push(button(x, h - 190.0 + i as f32 * 28.0, 120.0, 26.0, format!("{} {what}", app.keys.label(a)), "", Action::Speed(s), app.speed == s));
            }
            out.push(button(x, h - 46.0, 120.0, 34.0, k(Act::Ready, if app.paused { "Resume" } else { "Pause" }), "", Action::Pause, app.paused));
            out.push(button(x - 108.0, h - 46.0, 100.0, 34.0, k(Act::Retry, if g.rules.mode.wipes() { "Restart" } else { "Retry" }), "", Action::Retry, false));
        }
        Phase::Won | Phase::Lost => {
            let y = end_rect(g).y + 460.0 + end_extra(g);
            if g.rules.mode.wipes() {
                out.push(button(w * 0.5 - 210.0, y, 420.0, 40.0, k(Act::Retry, "Restart run at stage 1"), "", Action::Retry, true));
            } else {
                out.push(button(w * 0.5 - 210.0, y, 200.0, 40.0, k(Act::Retry, "Retry"), "", Action::Retry, true));
                out.push(button(w * 0.5 + 10.0, y, 200.0, 40.0, k(Act::NewPlan, "New plan"), "", Action::NewPlan, false));
            }
            if g.phase == Phase::Won && g.stage < g.stage_count() {
                out.push(button(w * 0.5 - 210.0, y + 48.0, 420.0, 40.0, k(Act::Confirm, "Next stage"), "", Action::NextStage, true));
            }
            if !app.custom_map {
                out.push(button(w * 0.5 - 210.0, y + 96.0, 420.0, 30.0, k(Act::SwitchMap, "City select"), "", Action::SwitchMap, false));
            }
        }
    }
    if let Some(Sel::Unit(i)) = app.selected {
        if let Some(u) = g.units.get(i).filter(|u| !u.dead && g.phase == Phase::Planning) {
            let q = unit_rect(app, i);
            let up = Game::upgrade_cost(u).map_or("top level".into(), |c| format!("${c}"));
            out.push(button(q.x + 10.0, q.y + q.h - 56.0, q.w - 20.0, 23.0, "Level up", up, Action::LevelUp(i), false));
            out.push(button(q.x + 10.0, q.y + q.h - 30.0, q.w - 20.0, 23.0, "Refund", format!("${}", u.paid), Action::SellUnit(i), false));
        }
    }
    if let Some(Sel::Gate(i)) = app.selected {
        if i < g.gates.len() && g.phase == Phase::Planning {
            let q = gate_rect(app);
            let up = g.gate_upgrade_cost(i).map_or("top level".into(), |c| format!("${c}"));
            out.push(button(q.x + 10.0, q.y + q.h - 56.0, q.w - 20.0, 23.0, "Upgrade", up, Action::LevelGate(i), false));
            out.push(button(q.x + 10.0, q.y + q.h - 30.0, q.w - 20.0, 23.0, "Refund", format!("${}", g.gates[i].paid), Action::SellGate(i), false));
        }
    }
    if let Some(Sel::Special(i)) = app.selected {
        let q = info_rect(app, i);
        for (k, a) in choices(app, i).into_iter().enumerate() {
            out.push(button(q.x + 10.0, q.y + 160.0 + k as f32 * 26.0, q.w - 20.0, 23.0, a.name(), "", Action::Ability(a), app.game.specials[i].ability == a));
        }
        let s = &app.game.specials[i];
        if s.ability == Ability::Police {
            let y = q.y + 160.0 + choices(app, i).len() as f32 * 26.0;
            let label = if s.pursue { "Orders: PURSUE (click: guard)" } else { "Orders: GUARD (click: pursue)" };
            out.push(button(q.x + 10.0, y, q.w - 20.0, 23.0, label, "", Action::Pursue(i), s.pursue));
        }
    }
    if app.versus.is_some() {
        out.retain(|b| !matches!(b.action, Action::Pause | Action::Speed(_) | Action::Retry | Action::NewPlan | Action::NextStage | Action::SwitchMap | Action::Panel));
    }
    out
}

fn ticks_shown(app: &App) -> bool {
    app.game.stage == 1 && app.game.phase == Phase::Planning && !app.loadout
}

fn ticks_rect() -> Rect {
    Rect::new(8.0, 164.0, 360.0, 112.0)
}

/// The first stage, step by step.
fn ticks(app: &App) {
    let r = ticks_rect();
    panel(r);
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, GOLD);
    text("How to start", r.x + 10.0, r.y + 20.0, 19.0, GOLD);
    let [zone, gate, gun] = app.game.starter_ticks();
    let steps = [(zone, "Draw a safe zone", Act::Zone), (gate, "Add a gate: lets people in, a weak spot", Act::Gate), (gun, "Put a garrison on a roof", Act::Slot1), (false, "Press Ready", Act::Ready)];
    for (i, (done, what, a)) in steps.into_iter().enumerate() {
        let y = r.y + 42.0 + i as f32 * 20.0;
        draw_rectangle_lines(r.x + 10.0, y - 11.0, 12.0, 12.0, 1.0, INK);
        if done {
            draw_rectangle(r.x + 12.0, y - 9.0, 8.0, 8.0, GREEN);
        }
        text(&format!("{what}  [{}]", app.keys.label(a)), r.x + 30.0, y, 16.0, if done { DIM } else { INK });
    }
}

/// Room for the table rows beyond the first eight.
fn end_extra(g: &Game) -> f32 {
    kind_totals(g, true).len().min(END_ROWS).saturating_sub(8) as f32 * 20.0
}

fn end_rect(g: &Game) -> Rect {
    let h = 600.0 + end_extra(g);
    Rect::new(screen_width() * 0.5 - 260.0, (screen_height() * 0.5 - h * 0.5).max(0.0), 520.0, h)
}

const END_ROWS: usize = 12;

fn placed(n: usize) -> String {
    if n == 0 { "-".into() } else { n.to_string() }
}

/// The badge reached, the next step, and what each kind of gun did for its price.
/// What decided it, and how long the city lasted against the longest try before.
fn why(g: &Game, best: Option<f32>) -> String {
    let clock = |t: f32| format!("{}:{:02}", t as u32 / 60, t as u32 % 60);
    let lost = g.phase == Phase::Lost;
    let mut line = match g.fell {
        Some((t, side, gate)) => format!("{side} {} fell at {}", if gate { "gate" } else { "wall" }, clock(t)),
        None if g.zones.is_empty() => "No safe zone was drawn".into(),
        None if lost => "Walls held: too few people inside".into(),
        None => "No wall fell".into(),
    };
    if let Some(best) = best.filter(|_| lost) {
        line += &if g.time > best { "  -  your longest try yet".into() } else { format!("  -  longest try {}", clock(best)) };
    }
    line
}

fn end_screen(g: &Game, news: &[&str], best: Option<f32>) {
    let r = end_rect(g);
    let x = r.x + r.w * 0.5;
    panel(r);
    let (title, col) = if g.phase == Phase::Won { ("CITY SAVED", GREEN) } else { ("CITY LOST", RED) };
    centered(title, x, r.y + 60.0, 60.0, col);
    let score = g.saved_percent();
    centered(&format!("{score:.1}% saved   Badge: {}", stage_badge(score, g.stage as usize)), x, r.y + 102.0, 28.0, INK);
    let steps = badge_steps(g.stage as usize);
    let full = (steps[6] * 1.25).min(100.0);
    let (bx, by, bw) = (r.x + 30.0, r.y + 120.0, r.w - 60.0);
    draw_rectangle(bx, by, bw, 12.0, Color::new(0.2, 0.2, 0.26, 1.0));
    draw_rectangle(bx, by, bw * (score / full).min(1.0), 12.0, col);
    for &t in &steps {
        draw_rectangle(bx + bw * t / full - 1.0, by - 3.0, 2.0, 18.0, INK);
    }
    let next = steps.iter().position(|&t| score < t);
    if let Some(n) = next {
        draw_rectangle(bx + bw * steps[n] / full - 2.0, by - 6.0, 4.0, 24.0, GOLD);
    }
    let step = next.map_or("Highest badge reached".into(), |n| format!("Next: {} at {:.0}%", BADGES[n + 1], steps[n]));
    centered(&step, x, r.y + 156.0, 18.0, GOLD);
    let saved = g.civs.len() + (g.airlifted + g.riding()) as usize;
    centered(&format!("{saved} of {} people saved   {} zombies killed   {}:{:02}", g.initial_civs, g.kills, g.time as u32 / 60, g.time as u32 % 60), x, r.y + 182.0, 18.0, DIM);
    centered(&why(g, best), x, r.y + 204.0, 18.0, INK);
    let rows = kind_totals(g, true);
    let other = g.kills.saturating_sub(rows.iter().map(|row| row.2).sum());
    let columns = [r.x + 40.0, r.x + 260.0, r.x + 340.0, r.x + 430.0];
    for (cx, head) in columns.into_iter().zip(["Unit", "Placed", "Kills", "Spent"]) {
        text(head, cx, r.y + 234.0, 17.0, DIM);
    }
    // shortcut: twelve rows fit a 720 px window; more than that are left out of the table.
    for (i, (name, n, kills, paid)) in rows.iter().take(END_ROWS).enumerate() {
        let y = r.y + 256.0 + i as f32 * 20.0;
        for (cx, s) in columns.into_iter().zip([name.to_string(), placed(*n), kills.to_string(), if *n == 0 { "-".into() } else { format!("${paid}") }]) {
            text(&s, cx, y, 18.0, INK);
        }
    }
    let y = r.y + 256.0 + rows.len().min(END_ROWS) as f32 * 20.0 + 6.0;
    text("Cards, die-off, other", columns[0], y, 17.0, DIM);
    text(&other.to_string(), columns[2], y, 17.0, DIM);
    // Under the panel, three names a line.
    if !news.is_empty() {
        let lines: Vec<String> = news.chunks(3).map(|c| c.join(", ")).collect();
        let box_ = Rect::new(r.x, (r.y + r.h + 6.0).min(screen_height() - 32.0 - lines.len() as f32 * 20.0), r.w, 30.0 + lines.len() as f32 * 20.0);
        panel(box_);
        centered("NEW UNLOCKED", x, box_.y + 20.0, 20.0, GOLD);
        for (i, line) in lines.iter().enumerate() {
            centered(line, x, box_.y + 40.0 + i as f32 * 20.0, 18.0, INK);
        }
    }
}

/// The two lines at the top, and the second one's colour.
fn top_lines(app: &App) -> (String, String, Color) {
    let g = &app.game;
    let cov = format!("MAX COVERAGE: {:.1}% OF {:.0}%", g.coverage() * 100.0 + 0.0, g.max_coverage() * 100.0);
    // The same words in planning and battle: who is left, and who of them is behind walls.
    let drawn = if g.phase == Phase::Planning { drawn_zone(app) } else { None };
    let percent = |n: usize| 100.0 * n as f32 / g.initial_civs.max(1) as f32;
    let now = percent(g.civs.iter().filter(|c| g.sheltered(c.pos)).count());
    let (walls, color) = match drawn {
        Some(poly) => (format!("{now:.0}% -> {:.0}%", percent(g.civs.iter().filter(|c| g.sheltered(c.pos) || point_in(&poly, c.pos)).count())), Color::new(0.45, 1.0, 0.55, 1.0)),
        None => (format!("{now:.0}%"), if g.phase == Phase::Planning && app.versus.is_none() && g.zone_count() > 0 && g.under_goal() { Color::new(1.0, 0.4, 0.35, 1.0) } else { INK }),
    };
    // Rounded down, so a loss never reads as meeting the need.
    let safe = format!("CIVILIANS LEFT {:.0}% (BEHIND WALLS {walls}) - NEED {:.0}% - ZONES {}/{}", g.saved_percent().floor(), if app.versus.is_some() { crate::sim::horde::save_goal(g) } else { 4.0 }, g.zone_count(), g.max_zones());
    (cov, safe, color)
}

/// As wide as the longer line.
fn top_center(w: f32, lines: &(String, String, Color)) -> Rect {
    let wide = (width(&lines.0, 20.0).max(width(&lines.1, 20.0)) + 20.0).max(500.0);
    Rect::new(w * 0.5 - wide * 0.5, 0.0, wide, TOP)
}

fn stats_box(w: f32) -> Rect {
    Rect::new(w - 200.0, 0.0, 200.0, 154.0)
}

/// Whether the screen point belongs to the HUD rather than the map.
pub fn covers(app: &App, s: Vec2) -> bool {
    let (w, h) = (screen_width(), screen_height());
    app.panel.is_some()
        || top_center(w, &top_lines(app)).contains(s)
        || stats_box(w).contains(s)
        || app.game.phase == Phase::Planning && s.y > h - BOTTOM
        || matches!(app.selected, Some(Sel::Special(i)) if info_rect(app, i).contains(s))
        || matches!(app.selected, Some(Sel::Unit(i)) if unit_rect(app, i).contains(s))
        || matches!(app.selected, Some(Sel::Gate(_)) if gate_rect(app).contains(s))
        || ticks_shown(app) && ticks_rect().contains(s)
        || list_shown(app) && totals_rect(&app.game).contains(s)
        || buttons(app).iter().chain(&crate::versus::buttons(app)).any(|b| b.rect.contains(s))
}

pub(crate) fn text(s: &str, x: f32, y: f32, size: f32, color: Color) {
    draw_text(s, x, y, size, color);
}

pub fn width(s: &str, size: f32) -> f32 {
    measure_text(s, None, size as u16, 1.0).width
}

fn centered(s: &str, x: f32, y: f32, size: f32, color: Color) {
    text(s, x - width(s, size) * 0.5, y, size, color);
}

pub(crate) fn panel(r: Rect) {
    draw_rectangle(r.x, r.y, r.w, r.h, PANEL);
}

/// Boxed lines next to the cursor, kept on screen.
fn tooltip(at: Vec2, lines: &[(String, Color)]) {
    let w = lines.iter().map(|l| width(&l.0, 18.0)).fold(0.0, f32::max) + 16.0;
    let h = lines.len() as f32 * 19.0 + 10.0;
    let x = if at.x + 18.0 + w > screen_width() { at.x - w - 12.0 } else { at.x + 18.0 };
    let y = if at.y + 18.0 + h > screen_height() { at.y - h - 12.0 } else { at.y + 18.0 };
    panel(Rect::new(x, y, w, h));
    draw_rectangle_lines(x, y, w, h, 1.0, DIM);
    for (i, (s, c)) in lines.iter().enumerate() {
        text(s, x + 8.0, y + 18.0 + i as f32 * 19.0, 18.0, *c);
    }
}

fn price(r: Result<i32, &'static str>) -> (String, Color) {
    match r {
        Ok(cost) => (format!("${cost}"), Color::new(0.45, 1.0, 0.55, 1.0)),
        Err(e) => (e.to_string(), Color::new(1.0, 0.45, 0.4, 1.0)),
    }
}

/// Facing a new cone weapon would get: away from the middle of the map (as in the rules).
fn aim_at(g: &Game, from: P) -> f32 {
    (from.y - g.map.h * 0.5).atan2(from.x - g.map.w * 0.5)
}

/// The safe zone being drawn, with the cursor as its next corner.
fn drawn_zone(app: &App) -> Option<Vec<P>> {
    if app.tool != Tool::Zone || app.points.len() < 2 {
        return None;
    }
    let mut poly = app.points.clone();
    poly.push(app.game.into_stage(app.cam.to_world(app.mouse)));
    Some(poly)
}

/// Ghost of the active tool under the cursor, plus its tooltip.
fn ghost(app: &App) {
    let (g, cam): (&Game, _) = (&app.game, &app.cam);
    let at = cam.to_world(app.mouse);
    let mut tips: Vec<(String, Color)> = Vec::new();
    match app.tool {
        // While dragging a new sniper's direction, its cone replaces the ghost.
        Tool::Place(k) if k.cone().is_some() && app.aiming.is_some() => {
            if let Some(u) = app.aiming.and_then(|(i, _)| g.units.get(i)) {
                cone(app, u);
                tips.push(("drag to set direction".into(), DIM));
            }
        }
        // Nothing to place out in the grey.
        Tool::Place(kind) if app.quote(kind, at) == Err("") => {}
        Tool::Ship if g.quote_ship(at) == Err("") => {}
        Tool::Place(kind) => {
            if kind == Kind::C4 {
                strike_warning(&mut tips, (g.strike_risk(at, g.tune.weapons[Kind::C4 as usize].radius).0, false));
            }
            let q = app.quote(kind, at);
            let (pos, building) = g.quote_unit(kind, at).map_or((at, None), |q| (q.2, q.3));
            let ghost = Unit { kind, pos, building, level: 0, base: 0, paid: 0, aim: aim_at(g, pos), ammo: 0, reloads: 0, cooldown: 0.0, fuse: None, dead: false, kills: 0 };
            if building.is_some() || !kind.on_roof() {
                range_of(app, &ghost);
            }
            if let Some(b) = building {
                view::held_block(cam, g, b, if q.is_ok() { 0.8 } else { 0.4 });
            }
            view::unit_ghost(cam, g, &app.fleet, &ghost, q.is_ok());
            tips.push((kind.name().to_string(), INK));
            tips.push(price(q));
            if kind == Kind::Garrison && building.is_some() {
                tips.push((format!("range {:.0} m", g.reach(&ghost).map_or(0.0, |r| r.1)), DIM));
            }
        }
        Tool::Zone | Tool::Wall => {
            let at = g.into_stage(at);
            let closed = app.tool == Tool::Zone;
            if let Some(zone) = drawn_zone(app) {
                for (i, b) in g.map.buildings.iter().enumerate() {
                    if point_in(&zone, b.center) {
                        view::fill_building(cam, g, i, Color::new(0.2, 0.95, 1.0, 0.45));
                    }
                }
            }
            let mut poly = app.points.clone();
            poly.push(at);
            for w in poly.windows(2) {
                view::line(cam, w[0], w[1], 2.0, SKYBLUE);
            }
            if closed && poly.len() > 2 {
                view::line(cam, at, poly[0], 1.0, Color::new(0.4, 0.75, 1.0, 0.6));
            }
            for (i, &q) in app.points.iter().enumerate() {
                let s = cam.to_screen(q);
                draw_circle(s.x, s.y, if i == 0 { 7.0 } else { 4.0 }, SKYBLUE);
            }
            tips.push((if closed { "Safe zone" } else { "Wall" }.into(), INK));
            if poly.len() >= if closed { 3 } else { 2 } {
                let (cost, land, length) = g.quote_wall(&poly, closed);
                tips.push(price(if cost > g.cash { Err("Not enough cash") } else { Ok(cost) }));
                if cost > g.cash {
                    tips.push((format!("needs ${cost}"), DIM));
                }
                if closed {
                    let cov = (g.coverage() + land / g.walkable_land.max(1.0)) * 100.0;
                    let col = if cov > g.max_coverage() * 100.0 { RED } else { INK };
                    tips.push((format!("coverage {cov:.1}% of {:.0}%", g.max_coverage() * 100.0), col));
                } else {
                    tips.push((format!("length {length:.0} m"), INK));
                }
            }
            let help = if closed { format!("{} close, {} undo", app.keys.label(Act::Confirm), app.keys.label(Act::Undo)) } else { "click start, then end".into() };
            tips.push((help, DIM));
        }
        Tool::Gate => {
            for q in g.gate_spots() {
                let s = cam.to_screen(q);
                draw_circle(s.x, s.y, 3.0, Color::new(0.2, 1.0, 0.35, 1.0));
            }
            view::circle(cam, g.gate_snap(at), 5.0, 2.0, WHITE);
            tips.push(("Gate".into(), INK));
            tips.push(price(app.gate_quote(at)));
        }
        Tool::Corridor => match app.drag {
            Some(from) => {
                let width = app.corridor_width;
                view::goal(cam, Order::Corridor, from, at, width * 0.5);
                tips.push((format!("Evac corridor ${}", Game::corridor_cost(from.dist(at), width)), INK));
                tips.push((format!("{width:.0} m wide, wheel to change"), DIM));
                if !app.game.open_terrain(app.game.cell(app.game.into_stage(at))) {
                    tips.push(("The end point must be on a street".into(), RED));
                }
            }
            None => tips.push(("Drag from a crowd to a gate".into(), INK)),
        },
        Tool::Hold => match app.drag {
            Some(from) => {
                let r = from.dist(at).clamp(10.0, 200.0);
                view::goal(cam, Order::Hold, from, at, r);
                tips.push((format!("Hold zone ${:.0}", (r * 3.2).round()), INK));
            }
            None => tips.push(("Drag out a hold radius".into(), INK)),
        },
        Tool::Upgrade => {
            tips.push(("Upgrade unit or wall".into(), INK));
            if let Some(i) = g.unit_near(at) {
                let u = &g.units[i];
                range_of(app, u);
                tips.push((format!("{} level {}", u.kind.name(), u.level + 1), DIM));
                tips.push(match Game::upgrade_cost(u) {
                    Some(c) => price(if c > g.cash { Err("Not enough cash") } else { Ok(c) }),
                    None => price(Err("Cannot upgrade further")),
                });
            }
        }
        Tool::Refund => tips.push(("Click to refund".into(), INK)),
        Tool::Ship => {
            let q = g.quote_ship(at).map(|q| q.0);
            let at = g.ship_spot(at);
            // The hull as it would lie: green floats, red does not.
            let (sin, cos) = g.ship_berth(at).0.sin_cos();
            let [a, b, c, d] = [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0)].map(|(i, j)| {
                let (l, w) = (i * HULL.0 * 0.5, j * HULL.1 * 0.5);
                cam.to_screen(p(at.x + cos * l - sin * w, at.y + sin * l + cos * w))
            });
            view::ship_range(cam, g, at);
            let colour = if q.is_ok() { GREEN } else { RED };
            let fill = Color::new(colour.r, colour.g, colour.b, 0.35);
            draw_triangle(a, b, c, fill);
            draw_triangle(a, c, d, fill);
            for (from, to) in [(a, b), (b, c), (c, d), (d, a)] {
                draw_line(from.x, from.y, to.x, to.y, 2.0, colour);
            }
            tips.push(("Battleship".into(), INK));
            tips.push(price(q.and_then(|c| if c > g.cash { Err("Not enough cash") } else { Ok(c) })));
        }
        Tool::Card(card) => {
            tips.push((card.name().to_string(), INK));
            let radius = card.row().map_or(0.0, |r| g.tune.weapons[r].radius);
            match card {
                Card::Paratroopers => {
                    let from = app.drag.unwrap_or(at);
                    view::line(cam, from, at, 2.0, SKYBLUE);
                    view::circle(cam, from, 8.0, 2.0, SKYBLUE);
                    view::circle(cam, at, 8.0, 2.0, SKYBLUE);
                    drag_hint(&mut tips, PARA_ARRIVAL);
                }
                Card::Cruise => {
                    view::danger(cam, at, radius);
                    strike_warning(&mut tips, g.strike_risk(at, radius));
                }
                Card::Cluster | Card::FireBomb => view::danger(cam, at, CLUSTER_RADIUS),
                Card::Gas => view::circle(cam, at, radius, 2.0, GREEN),
                Card::Nuke => view::danger(cam, at, radius),
                Card::Cure => view::circle(cam, at, radius, 2.0, WHITE),
                Card::Rally => view::circle(cam, at, 200.0, 2.0, GOLD),
                Card::CallToArms => view::circle(cam, at, CALL_RADIUS, 2.0, SKYBLUE),
                Card::SeekDestroy => view::circle(cam, at, 15.0, 2.0, GOLD),
                Card::Vehicle(_) => view::circle(cam, at, 10.0, 2.0, GOLD),
                Card::Demolition => {
                    let from = app.drag.unwrap_or(at);
                    view::line(cam, from, at, 2.0, GOLD);
                    view::circle(cam, from, 10.0, 2.0, GOLD);
                    tips.push(("drag from a tower to where it should fall".into(), DIM));
                }
                Card::Airstrike => {
                    let from = app.drag.unwrap_or(at);
                    let len = from.dist(at);
                    let (ux, uy) = if len > 5.0 { ((at.x - from.x) / len, (at.y - from.y) / len) } else { (1.0, 0.0) };
                    let mut risk = (false, false);
                    for i in 0..6 {
                        let d = i as f32 * 35.0;
                        let bomb = p(from.x + ux * d, from.y + uy * d);
                        view::danger(cam, bomb, radius);
                        let (walls, guns) = g.strike_risk(bomb, radius);
                        risk = (risk.0 || walls, risk.1 || guns);
                    }
                    strike_warning(&mut tips, risk);
                    drag_hint(&mut tips, g.tune.weapons[crate::tuning::AIRSTRIKE].reload);
                }
            }
        }
        Tool::None => hover_info(app, at, &mut tips),
    }
    if !tips.is_empty() && !covers(app, app.mouse) {
        tooltip(app.mouse, &tips);
    }
}

fn strike_warning(tips: &mut Vec<(String, Color)>, (walls, guns): (bool, bool)) {
    let red = Color::new(1.0, 0.45, 0.4, 1.0);
    if walls {
        tips.push(("WARNING: breaks our own walls".into(), red));
    }
    if guns {
        tips.push(("WARNING: flattens roofs with our guns".into(), red));
    }
}

fn drag_hint(tips: &mut Vec<(String, Color)>, seconds: f32) {
    tips.push(("Use: Click and Drag".into(), INK));
    tips.push((format!("Arrives in: {seconds:.0} s"), SKYBLUE));
    tips.push(("RMB: cancel".into(), INK));
}

fn hover_info(app: &App, at: P, tips: &mut Vec<(String, Color)>) {
    let g = &app.game;
    let on_building = || g.building_under(at).and_then(|b| g.units.iter().position(|u| !u.dead && u.building == Some(b)));
    if let Some(u) = g.unit_near(at).or_else(on_building).map(|i| &g.units[i]) {
        range_of(app, u);
        tips.push((format!("{} level {}", u.kind.name(), u.level + 1), INK));
        if u.kind.on_roof() {
            tips.push((format!("ammo {}/{}  kills {}", u.ammo, magazine(&g.tune, u.kind, u.level), u.kills), DIM));
        }
        if u.kind.on_roof() {
            let reloads = match u.kind {
                Kind::Turret => "none, one magazine".into(),
                _ if view::supplied(g, u) => "unlimited (safe zone)".into(),
                _ => format!("{} left", u.reloads),
            };
            tips.push((format!("reloads: {reloads}"), DIM));
        }
        if u.kind.cone().is_some() {
            tips.push(("Click, then drag to aim".into(), DIM));
        }
        return;
    }
    let wall = app.walls.iter().filter(|w| g.center(w.0).dist(at) < 2.0 * crate::map::CELL).min_by(|a, b| g.center(a.0).dist(at).total_cmp(&g.center(b.0).dist(at)));
    if let Some(&(c, full, gate)) = wall {
        let name = if gate { "Gate" } else { "Wall" };
        tips.push((format!("{name} {:.0}/{full:.0} HP", g.wall_hp[c].max(0.0)), INK));
        return;
    }
    let under = g.building_under(at);
    if let Some((i, s)) = g.specials.iter().enumerate().find(|(_, s)| Some(s.building) == under) {
        let (r, gr, b) = s.ability.color();
        tips.push((format!("{} ({})", s.ability.name(), s.ability.class()), Color::from_rgba(r, gr, b, 255)));
        tips.push(match g.special_off(i) {
            None => ("Active".into(), Color::new(0.45, 1.0, 0.55, 1.0)),
            Some(why) => (why, Color::new(1.0, 0.6, 0.4, 1.0)),
        });
        if s.radius > 0.0 {
            view::circle(&app.cam, s.pos, s.radius, 1.5, Color::from_rgba(r, gr, b, 200));
            tips.push((format!("radius {:.0} m", s.radius), DIM));
        }
        return;
    }
    for (b, &line) in g.bridges.iter().zip(&app.bridge_lines) {
        let l = &g.map.bridges[line];
        if l.pts.windows(2).any(|s| crate::sim::segment_dist(at, s[0], s[1]) <= (l.width * 0.5).max(6.0)) {
            let s = if b.down { "Bridge destroyed".into() } else { format!("Bridge {:.0}/{:.0} HP", b.hp, b.max_hp) };
            tips.push((s, INK));
            return;
        }
    }
}

pub fn draw(app: &App) {
    let g = &app.game;
    let (w, h) = (screen_width(), screen_height());
    if matches!(g.phase, Phase::Planning | Phase::Battle) {
        ghost(app);
        selection(app);
    }

    let heights = &g.map.elev.credit;
    let credit = format!("Map data (c) OpenStreetMap contributors{}{heights}", if heights.is_empty() { "" } else { " | Heights: " });
    // In battle it goes under the buttons of the bottom row, so it is smaller there.
    let under = g.phase != Phase::Planning && app.versus.is_none();
    let font = if under { 12.0 } else { 14.0 };
    let size = measure_text(&credit, None, font as u16, 1.0);
    // Bottom right, clear of the field: above the planning and two-player bars.
    let (x, y) = (w - size.width - 8.0, h - if under { 3.0 } else { BOTTOM + 6.0 });
    draw_rectangle(x - 4.0, y - font + 3.0, size.width + 8.0, font, Color::new(0.0, 0.0, 0.0, 0.6));
    text(&credit, x, y, font, DIM);

    let lines = top_lines(app);
    panel(top_center(w, &lines));
    centered(&lines.0, w * 0.5, 20.0, 20.0, INK);
    centered(&lines.1, w * 0.5, 40.0, 20.0, lines.2);

    let stats = stats_box(w);
    panel(stats);
    let rows = [
        ("LEVEL", format!("{}/{}", g.stage, g.stage_count()), INK),
        ("Cash", format!("${}", g.cash), GOLD),
        ("SP", g.sp.to_string(), Color::new(0.75, 0.55, 1.0, 1.0)),
        ("Civilians Left", format!("{:.1}%", g.saved_percent()), INK),
        ("Zombies", g.zombies.len().to_string(), Color::from_rgba(112, 255, 168, 255)),
        ("Zombie Health", format!("{:.0}", g.zombie_hp()), INK),
        ("Kills", g.kills.to_string(), INK),
        ("Time", format!("{}:{:02}", g.time as u32 / 60, g.time as u32 % 60), INK),
        ("FPS", get_fps().to_string(), DIM),
    ];
    for (i, (label, value, color)) in rows.iter().enumerate() {
        let y = 15.0 + i as f32 * 16.0;
        text(label, stats.x + 10.0, y, 18.0, DIM);
        text(value, w - 10.0 - width(value, 18.0), y, 18.0, *color);
    }

    let status = match g.phase {
        Phase::Planning => format!("{}  PLANNING", g.map.name),
        Phase::Battle if app.paused => format!("{}  PAUSED - cards can be aimed", g.map.name),
        Phase::Battle => format!("{}  BATTLE {}x", g.map.name, app.speed),
        _ => g.map.name.clone(),
    };
    let pan = [Act::Up, Act::Left, Act::Down, Act::Right].map(|a| app.keys.label(a)).join("");
    let help = format!("wheel zoom, {pan} pan, {}", app.keys.label(Act::Cancel));
    let mut rules = g.rules.label();
    if g.phase == Phase::Planning && g.specials.is_empty() {
        let none = "No special building on this stage (so no Broadcast)";
        rules = if rules.is_empty() { none.into() } else { format!("{rules} - {none}") };
    }
    if !rules.is_empty() {
        panel(Rect::new(0.0, 46.0, width(&rules, 16.0) + 20.0, 22.0));
        text(&rules, 10.0, 62.0, 16.0, GOLD);
    }
    panel(Rect::new(0.0, 0.0, width(&status, 18.0).max(width(&help, 16.0)) + 20.0, 44.0));
    text(&status, 10.0, 18.0, 18.0, INK);
    text(&help, 10.0, 36.0, 16.0, DIM);

    if g.phase == Phase::Planning {
        panel(Rect::new(0.0, h - BOTTOM, w, BOTTOM));
        for (name, x) in COLUMNS {
            text(name, x, h - BOTTOM + 18.0, 18.0, DIM);
        }
        text("VIEW", w - 372.0, h - BOTTOM + 18.0, 18.0, DIM);
        text("READY UP", w - 232.0, h - BOTTOM + 18.0, 18.0, DIM);
        let cash_color = if g.cash < 0 { RED } else { Color::new(1.0, 0.95, 0.6, 1.0) };
        if w > 1500.0 {
            centered(&format!("${}", g.cash), (950.0 + w - 372.0) * 0.5, h - 40.0, 44.0, cash_color);
        }
    }

    if let Some(left) = g.dying_in() {
        let line = if left == 0 { "The last zombies are dying out".into() } else { format!("Last zombies die out in {left} s") };
        centered(&line, w * 0.5, 74.0, 24.0, GREEN);
    }

    if matches!(g.phase, Phase::Won | Phase::Lost) {
        end_screen(g, &app.news, app.best_time);
    }
    if ticks_shown(app) {
        ticks(app);
    }
    if list_shown(app) {
        let r = totals_rect(g);
        panel(r);
        text("Kills by type", r.x + 8.0, r.y + 17.0, 17.0, DIM);
        for (i, (name, n, kills, _)) in kind_totals(g, false).iter().filter(|row| row.2 > 0).enumerate() {
            let y = r.y + 36.0 + i as f32 * 19.0;
            let kills = kills.to_string();
            let name = if *n == 0 { name.to_string() } else { format!("{name} x{n}") };
            text(&name, r.x + 8.0, y, 17.0, INK);
            text(&kills, w - 10.0 - width(&kills, 17.0), y, 17.0, INK);
        }
    }

    if app.loadout {
        crate::loadout_ui::screen(app);
    } else if g.phase == Phase::Planning {
        crate::loadout_ui::draw_hint(app);
    }
    if app.panel.is_none() {
        for b in buttons(app) {
            draw_button(app, &b);
        }
    }
    if app.panel.is_some() {
        match &app.keys_page {
            Some(page) => key_menu(app, &page.warning),
            None => control_panel(app),
        }
        for b in buttons(app) {
            draw_button(app, &b);
        }
    }

    // What the two civilian orders do, while the mouse is over their buttons.
    if let Some(b) = buttons(app).into_iter().find(|b| b.rect.contains(app.mouse)) {
        let hint = match b.action {
            Action::Pick(Tool::Corridor) => Some(["Drag from a crowd to a safe zone gate:", "people on the strip walk there."]),
            Action::Pick(Tool::Hold) => Some(["Drag out a circle: calm people around", "it walk in and wait there."]),
            _ => None,
        };
        if let Some(lines) = hint {
            tooltip(app.mouse, &lines.map(|l| (l.to_string(), INK)));
        }
    }

    message(app);
}

/// The red notice above the bottom panel.
pub(crate) fn message(app: &App) {
    let (w, h) = (screen_width(), screen_height());
    if let Some((m, when)) = &app.message {
        if get_time() - when < 2.5 {
            let y = h - BOTTOM - 46.0;
            let tw = width(m, 26.0);
            draw_rectangle((w - tw) * 0.5 - 14.0, y, tw + 28.0, 38.0, Color::new(0.42, 0.05, 0.08, 0.94));
            centered(m, w * 0.5, y + 26.0, 26.0, WHITE);
        }
    }
}

pub(crate) fn draw_button(app: &App, b: &Button) {
    let g = &app.game;
    let r = b.rect;
    let ready = b.action == Action::Ready;
    let blocked = ready && (!app.points.is_empty() || g.cash < 0) || b.action == Action::Detonate && !b.note.is_empty();
    let fill = if blocked {
        Color::new(0.11, 0.11, 0.15, 0.96)
    } else if ready {
        Color::new(0.10, 0.36, 0.20, 1.0)
    } else if b.active {
        Color::new(0.16, 0.36, 0.42, 1.0)
    } else if r.contains(app.mouse) {
        Color::new(0.22, 0.22, 0.30, 1.0)
    } else {
        Color::new(0.11, 0.11, 0.15, 0.96)
    };
    draw_rectangle(r.x, r.y, r.w, r.h, fill);
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, if b.active { INK } else { DIM });
    let y = r.y + r.h * 0.5 + 5.0;
    // A long name shrinks to stop short of its price or counter.
    let room = r.w - 24.0 - width(&b.note, 18.0);
    let size = (18.0 * room / width(&b.label, 18.0).max(room)).floor();
    text(&b.label, r.x + 8.0, y, size, if blocked { DIM } else { INK });
    text(&b.note, r.x + r.w - 8.0 - width(&b.note, 18.0), y, 18.0, GOLD);
}
