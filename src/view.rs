//! World drawing. The city is rasterised once on the CPU; everything that moves is cheap quads and lines.

use crate::map::{fill_line, fill_poly, p, Map, Terrain, CELL, P};
use crate::sim::{garrison_range, Fx, Game, Kind, Mutant, Order, Phase, Unit, PIT_RADIUS, PIT_TIME};
use macroquad::prelude::*;

/// Height of the top info panel and of the bottom build bar.
pub const TOP: f32 = 48.0;
pub const BOTTOM: f32 = 120.0;

#[derive(Clone, Copy)]
pub struct Cam {
    pub center: P,
    /// Screen pixels per metre.
    pub zoom: f32,
    pub screen: (f32, f32),
}

impl Cam {
    fn mid(&self) -> (f32, f32) {
        (self.screen.0 * 0.5, (TOP + self.screen.1 - BOTTOM) * 0.5)
    }
    /// `min_zoom` zooms further in (to the current stage's width).
    pub fn cover(map_w: f32, map_h: f32, screen: (f32, f32), center: P, min_zoom: f32) -> Cam {
        let mut cam = Cam { center, zoom: min_zoom, screen };
        cam.clamp(map_w, map_h);
        cam
    }
    /// Never show anything beside the map: zoom at least to cover the window, centre kept inside.
    pub fn clamp(&mut self, map_w: f32, map_h: f32) {
        let (w, h) = self.screen;
        let cover = (w / map_w).max(h / map_h);
        self.zoom = self.zoom.min(14.0).max(cover);
        // `before`/`after`: metres visible either side of the centre (the battle view is the whole window).
        let keep = |v: f32, before: f32, after: f32, len: f32| if before + after >= len { (len + before - after) * 0.5 } else { v.clamp(before, len - after) };
        let (mid_x, mid_y) = self.mid();
        self.center = p(keep(self.center.x, mid_x / self.zoom, (w - mid_x) / self.zoom, map_w), keep(self.center.y, mid_y / self.zoom, (h - mid_y) / self.zoom, map_h));
    }
    pub fn to_screen(&self, q: P) -> Vec2 {
        let m = self.mid();
        vec2((q.x - self.center.x) * self.zoom + m.0, (q.y - self.center.y) * self.zoom + m.1)
    }
    pub fn to_world(&self, s: Vec2) -> P {
        let m = self.mid();
        p((s.x - m.0) / self.zoom + self.center.x, (s.y - m.1) / self.zoom + self.center.y)
    }
    /// Zoom keeping the world point under `s` fixed.
    pub fn zoom_at(&mut self, s: Vec2, factor: f32) {
        let before = self.to_world(s);
        self.zoom = (self.zoom * factor).min(14.0);
        let after = self.to_world(s);
        self.center = p(self.center.x + before.x - after.x, self.center.y + before.y - after.y);
    }
    pub fn sees(&self, s: Vec2, margin: f32) -> bool {
        s.x > -margin && s.y > -margin && s.x < self.screen.0 + margin && s.y < self.screen.1 + margin
    }
}

const WATER: [u8; 4] = [27, 74, 122, 255];
const GROUND: [u8; 4] = [27, 27, 36, 255];
const ROAD: [u8; 4] = [38, 38, 50, 255];
const PARK: [u8; 4] = [33, 66, 40, 255];

/// Texture pixels per metre.
fn city_scale(map: &Map) -> f32 {
    (4096.0 / map.w.max(map.h)).min(1.5)
}

/// The static city. `g.terrain` decides where water is, so fallen bridges disappear.
pub fn raster(g: &Game) -> Texture2D {
    let map: &Map = &g.map;
    let s = city_scale(map);
    let (w, h) = ((map.w * s).ceil() as usize, (map.h * s).ceil() as usize);
    let mut img = Image::gen_image_color(w as u16, h as u16, Color::from_rgba(GROUND[0], GROUND[1], GROUND[2], 255));
    let px: &mut [u8] = &mut img.bytes;
    let mut set = |x: usize, y: usize, c: [u8; 4]| px[(y * w + x) * 4..][..4].copy_from_slice(&c);
    let terrain = |x: usize, y: usize| g.terrain[g.cell(p((x as f32 + 0.5) / s, (y as f32 + 0.5) / s))];

    for poly in &map.water {
        fill_poly(poly, s, w, h, |x, y| set(x, y, WATER));
    }
    for poly in &map.land {
        fill_poly(poly, s, w, h, |x, y| set(x, y, GROUND));
    }
    for poly in &map.parks {
        fill_poly(poly, s, w, h, |x, y| {
            if terrain(x, y) != Terrain::Water {
                set(x, y, PARK)
            }
        });
    }
    for r in &map.roads {
        fill_line(&r.pts, r.width, s, w, h, |x, y| {
            if terrain(x, y) != Terrain::Water {
                set(x, y, ROAD)
            }
        });
    }
    // Extrusion: walls and shadow first so they never paint over a neighbour's roof.
    for b in &map.buildings {
        let d = (b.height * 0.22).clamp(1.5, 8.0);
        for (k, c) in [(1.0, [12, 12, 18, 255]), (0.66, [78, 73, 58, 255]), (0.33, [78, 73, 58, 255])] {
            let moved: Vec<P> = b.poly.iter().map(|q| p(q.x + d * k * 0.6, q.y + d * k)).collect();
            fill_poly(&moved, s, w, h, |x, y| set(x, y, c));
        }
    }
    for b in &map.buildings {
        let v = (b.height * 0.7).min(28.0) as u8;
        let roof = [134 + v, 127 + v, 104 + v, 255];
        fill_poly(&b.poly, s, w, h, |x, y| set(x, y, roof));
        let mut ring = b.poly.clone();
        ring.push(b.poly[0]);
        fill_line(&ring, 1.0 / s, s, w, h, |x, y| set(x, y, [roof[0] - 34, roof[1] - 33, roof[2] - 28, 255]));
    }
    // Passages the simulation carves through footprints.
    for r in &map.roads {
        fill_line(&r.pts, r.width.min(6.0), s, w, h, |x, y| {
            if terrain(x, y) == Terrain::Ground {
                set(x, y, ROAD)
            }
        });
    }
    for b in &map.bridges {
        fill_line(&b.pts, b.width.max(2.0 * CELL), s, w, h, |x, y| {
            if terrain(x, y) == Terrain::Bridge {
                set(x, y, [92, 90, 98, 255])
            }
        });
    }
    // Cells a fallen bridge turned into water.
    for y in 0..h {
        for x in 0..w {
            if terrain(x, y) == Terrain::Water {
                img.bytes[(y * w + x) * 4..][..4].copy_from_slice(&WATER);
            }
        }
    }
    // Outside the current stage: dark grey, no colour.
    for y in 0..h {
        for x in 0..w {
            if !g.playable(g.cell(p((x as f32 + 0.5) / s, (y as f32 + 0.5) / s))) {
                let px = &mut img.bytes[(y * w + x) * 4..][..3];
                let v = ((px[0] as u32 + px[1] as u32 + px[2] as u32) / 8) as u8 + 8;
                px.fill(v);
            }
        }
    }
    let t = Texture2D::from_image(&img);
    t.set_filter(FilterMode::Linear);
    t
}

/// Which `map.bridges` entry each `g.bridges` entry came from (only those over water have one).
pub fn bridge_lines(g: &Game) -> Vec<usize> {
    (0..g.map.bridges.len())
        .filter(|&i| {
            let b = &g.map.bridges[i];
            let mut wet = false;
            fill_line(&b.pts, b.width.max(2.0 * CELL), 1.0 / CELL, g.gw, g.gh, |x, y| wet |= g.terrain[y * g.gw + x] == Terrain::Bridge);
            wet
        })
        .collect()
}

/// Wall and gate cells as built, so damage and breaches can be told apart during battle.
pub fn wall_cells(g: &Game) -> Vec<(usize, f32, bool)> {
    (0..g.wall_hp.len()).filter(|&c| g.wall_hp[c] > 0.0).map(|c| (c, g.wall_hp[c], g.gate[c])).collect()
}

/// A square of `metres`, never smaller than `min_px`; off-screen ones are skipped.
fn dot(cam: &Cam, q: P, metres: f32, min_px: f32, color: Color) {
    let s = cam.to_screen(q);
    let d = (metres * cam.zoom).max(min_px);
    if cam.sees(s, d) {
        draw_rectangle(s.x - d * 0.5, s.y - d * 0.5, d, d, color);
    }
}

pub fn line(cam: &Cam, a: P, b: P, thick: f32, color: Color) {
    let (a, b) = (cam.to_screen(a), cam.to_screen(b));
    draw_line(a.x, a.y, b.x, b.y, thick, color);
}

pub fn circle(cam: &Cam, at: P, radius: f32, thick: f32, color: Color) {
    let s = cam.to_screen(at);
    // More sides than draw_circle_lines' default, big ranges look polygonal otherwise.
    draw_poly_lines(s.x, s.y, 48, radius * cam.zoom, 0.0, thick, color);
}

pub fn disc(cam: &Cam, at: P, radius: f32, color: Color) {
    let s = cam.to_screen(at);
    draw_poly(s.x, s.y, 48, radius * cam.zoom, 0.0, color);
}

/// Translucent red area: strikes and outbreaks.
pub fn danger(cam: &Cam, at: P, radius: f32) {
    disc(cam, at, radius, Color::new(1.0, 0.1, 0.12, 0.22));
    circle(cam, at, radius, 1.5, Color::new(1.0, 0.25, 0.25, 0.85));
}

pub fn unit_size(cam: &Cam) -> f32 {
    (7.0 * cam.zoom).clamp(9.0, 36.0)
}

pub fn unit_icon(cam: &Cam, kind: Kind, at: P, alpha: f32) {
    let s = cam.to_screen(at);
    if !cam.sees(s, 40.0) {
        return;
    }
    let d = unit_size(cam);
    let c = |r: u8, g: u8, b: u8| Color::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, alpha);
    let (fill, letter) = match kind {
        Kind::Garrison => (c(50, 110, 255), "G"),
        Kind::Mortar => (c(255, 140, 30), "M"),
        Kind::Sniper => (c(190, 90, 255), "S"),
        Kind::Turret => (c(235, 235, 245), "T"),
        Kind::Spikes => {
            let h = (CELL * cam.zoom).max(5.0) * 0.5;
            draw_line(s.x - h, s.y - h, s.x + h, s.y + h, 2.0, c(200, 200, 210));
            draw_line(s.x - h, s.y + h, s.x + h, s.y - h, 2.0, c(200, 200, 210));
            return;
        }
        Kind::Mine => (c(230, 50, 50), "!"),
        Kind::C4 => (c(255, 90, 170), "C"),
    };
    draw_rectangle(s.x - d * 0.5 - 1.5, s.y - d * 0.5 - 1.5, d + 3.0, d + 3.0, Color::new(0.0, 0.0, 0.0, alpha));
    draw_rectangle(s.x - d * 0.5, s.y - d * 0.5, d, d, fill);
    if d >= 11.0 {
        let size = (d * 1.3) as u16;
        let m = measure_text(letter, None, size, 1.0);
        draw_text(letter, s.x - m.width * 0.5, s.y + m.offset_y * 0.5, size as f32, Color::new(0.0, 0.0, 0.0, alpha));
    }
}

fn teal_range(cam: &Cam, at: P, radius: f32) {
    disc(cam, at, radius, Color::new(0.1, 0.85, 0.8, 0.14));
    circle(cam, at, radius, 1.5, Color::new(0.4, 1.0, 0.95, 0.8));
}

/// Fill a building footprint with 2 m strips (cheap, and fine for concave shapes).
pub fn fill_building(cam: &Cam, g: &Game, building: usize, color: Color) {
    const ROW: f32 = 2.0;
    let b = &g.map.buildings[building];
    if !cam.sees(cam.to_screen(b.center), 200.0 * cam.zoom) {
        return;
    }
    let mut run: Option<(usize, usize, usize)> = None; // row, first, end
    let flush = |r: Option<(usize, usize, usize)>| {
        if let Some((y, x0, x1)) = r {
            let a = cam.to_screen(p(x0 as f32 * ROW, y as f32 * ROW));
            draw_rectangle(a.x, a.y, (x1 - x0) as f32 * ROW * cam.zoom, ROW * cam.zoom, color);
        }
    };
    fill_poly(&b.poly, 1.0 / ROW, (g.map.w / ROW) as usize + 1, (g.map.h / ROW) as usize + 1, |x, y| match &mut run {
        Some((ry, _, end)) if *ry == y && *end == x => *end += 1,
        _ => flush(run.replace((y, x, x + 1))),
    });
    flush(run);
}

/// The classes view: special buildings in their class colour, brighter once enclosed.
pub fn classes(cam: &Cam, g: &Game) {
    for s in &g.specials {
        let (r, gr, b) = if s.destroyed { (90, 90, 90) } else { s.ability.color() };
        let alpha = if s.active { 255 } else { 190 };
        fill_building(cam, g, s.building, Color::from_rgba(r, gr, b, alpha));
    }
}

/// Range indicator of a unit (or of the ghost about to be placed).
pub fn range(cam: &Cam, g: &Game, u: &Unit) {
    let col = Color::new(0.8, 0.9, 1.0, 0.85);
    let area = u.building.map_or(0.0, |b| g.map.buildings[b].area);
    let height = u.building.map_or(0.0, |b| g.map.buildings[b].height);
    match u.kind {
        Kind::Garrison => teal_range(cam, u.pos, garrison_range(area)),
        Kind::Turret => teal_range(cam, u.pos, 75.0),
        Kind::Mortar => {
            circle(cam, u.pos, 160.0, 1.0, Color::new(1.0, 0.5, 0.3, 0.7));
            circle(cam, u.pos, 600.0 + 2.0 * height, 1.5, col);
        }
        Kind::Sniper => {
            let r = (400.0 + 4.7 * height) * [1.0, 1.73, 2.45, 3.46][u.level];
            let half = 15f32.to_radians();
            let at = |a: f32, d: f32| p(u.pos.x + a.cos() * d, u.pos.y + a.sin() * d);
            for side in [-half, half] {
                line(cam, at(u.aim + side, 50.0), at(u.aim + side, r), 1.5, col);
            }
            for d in [50.0, r] {
                for i in 0..10 {
                    let a = |i: i32| u.aim - half + 2.0 * half * i as f32 / 10.0;
                    line(cam, at(a(i), d), at(a(i + 1), d), 1.5, col);
                }
            }
        }
        Kind::Mine => circle(cam, u.pos, 3.0, 1.0, col),
        Kind::C4 => circle(cam, u.pos, 80.0, 1.5, Color::new(1.0, 0.4, 0.6, 0.8)),
        Kind::Spikes => {}
    }
}

pub fn goal(cam: &Cam, order: Order, from: P, to: P, radius: f32) {
    match order {
        Order::Corridor => {
            let col = Color::new(1.0, 0.82, 0.25, 0.9);
            line(cam, from, to, (radius * 2.0 * cam.zoom).max(4.0), Color::new(1.0, 0.82, 0.25, 0.08));
            line(cam, from, to, 2.0, col);
            let (a, b) = (cam.to_screen(from), cam.to_screen(to));
            let d = (b - a).normalize_or_zero();
            let n = vec2(-d.y, d.x);
            draw_triangle(b, b - d * 14.0 + n * 7.0, b - d * 14.0 - n * 7.0, col);
            draw_circle(a.x, a.y, 4.0, col);
        }
        Order::Hold => {
            disc(cam, from, radius, Color::new(0.3, 1.0, 0.8, 0.10));
            circle(cam, from, radius, 1.5, Color::new(0.3, 1.0, 0.8, 0.8));
        }
    }
}

/// Safe-zone interiors as horizontal runs of cells (first cell, length), for a cheap tint.
pub fn tint_runs(g: &Game) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for c in (0..g.inside.len()).filter(|&c| g.inside[c] > 0) {
        match out.last_mut() {
            Some((start, len)) if *start + *len == c && c % g.gw != 0 => *len += 1,
            _ => out.push((c, 1)),
        }
    }
    out
}

/// Positions before the last sim step, to draw moving dots between steps.
#[derive(Default)]
pub struct Trail {
    pub civs: Vec<P>,
    pub zombies: Vec<P>,
    pub officers: Vec<P>,
    /// 0..1 of the way from the previous step to the current one.
    pub alpha: f32,
}

impl Trail {
    /// Dots have no id and the lists shift when one dies, so a jump longer than a step is not blended.
    fn at(&self, prev: &[P], i: usize, now: P) -> P {
        match prev.get(i) {
            Some(q) if q.dist(now) < 4.5 => p(q.x + (now.x - q.x) * self.alpha, q.y + (now.y - q.y) * self.alpha),
            _ => now,
        }
    }
}

pub struct Effect {
    pub fx: Fx,
    pub ttl: f32,
}

pub fn world(cam: &Cam, g: &Game, city: &Texture2D, walls: &[(usize, f32, bool)], tint: &[(usize, usize)], trail: &Trail, effects: &[Effect], time: f32) {
    let o = cam.to_screen(p(0.0, 0.0));
    let size = vec2(city.width(), city.height()) / city_scale(&g.map) * cam.zoom;
    draw_texture_ex(city, o.x, o.y, WHITE, DrawTextureParams { dest_size: Some(size), ..Default::default() });

    // Soft edge around the stage.
    if let Some(poly) = g.stage_poly() {
        for (a, b) in Game::edges(poly, true) {
            line(cam, a, b, (10.0 * cam.zoom).max(14.0), Color::new(0.5, 0.55, 0.65, 0.12));
            line(cam, a, b, 2.0, Color::new(0.6, 0.65, 0.75, 0.55));
        }
    }
    for &(c, len) in tint {
        let q = g.center(c);
        let a = cam.to_screen(p(q.x - CELL * 0.5, q.y - CELL * 0.5));
        draw_rectangle(a.x, a.y, len as f32 * CELL * cam.zoom, CELL * cam.zoom, Color::new(0.1, 0.8, 0.85, 0.13));
    }
    for o in &g.goals {
        goal(cam, o.order, o.from, o.to, o.radius);
    }
    for z in &g.zones {
        // Thick two-layer glow along the whole outline; the solid wall cells go on top.
        let (r, gr, b_) = if z.breached { (1.0, 0.25, 0.25) } else { (0.2, 0.6, 1.0) };
        for (a, b) in Game::edges(&z.poly, z.closed) {
            line(cam, a, b, (7.0 * cam.zoom).max(10.0), Color::new(r, gr, b_, 0.16));
            line(cam, a, b, (1.5 * cam.zoom).max(2.5), Color::new(r, gr, b_, 0.65));
        }
    }
    // Soft halo first, then the wall itself.
    for &(c, full, gate) in walls {
        let hp = g.wall_hp[c];
        let color = if hp <= 0.0 {
            Color::new(0.6, 0.08, 0.08, 0.85)
        } else if hp < full {
            Color::new(1.0, 0.25, 0.2, 1.0)
        } else if gate {
            YELLOW
        } else {
            Color::new(0.25, 1.0, 1.0, 1.0)
        };
        dot(cam, g.center(c), CELL, 2.5, color);
    }
    for &gate in &g.gates {
        if g.gate[g.cell(gate)] {
            dot(cam, gate, CELL * 3.0, 7.0, Color::new(1.0, 0.85, 0.1, 0.95));
        }
    }
    for u in g.units.iter().filter(|u| !u.dead) {
        unit_icon(cam, u.kind, u.pos, 1.0);
        if u.fuse.is_some() {
            circle(cam, u.pos, 6.0, 2.0, RED);
        }
    }
    for (i, c) in g.civs.iter().enumerate() {
        dot(cam, trail.at(&trail.civs, i, c.pos), 1.2, 2.5, WHITE);
    }
    // Glow under the horde; skipped for huge hordes to spare the fill rate.
    if g.zombies.len() < 8000 {
        for (i, z) in g.zombies.iter().enumerate() {
            dot(cam, trail.at(&trail.zombies, i, z.pos), 4.5, 7.0, Color::new(0.3, 1.0, 0.6, 0.10));
        }
    }
    for (i, z) in g.zombies.iter().enumerate() {
        let (color, size) = match z.kind {
            Mutant::Plain => (Color::from_rgba(112, 255, 168, 255), 1.0),
            Mutant::Explosive => (Color::from_rgba(180, 80, 255, 255), 1.3),
            Mutant::Shielded => (Color::from_rgba(255, 220, 40, 255), 1.3),
            Mutant::Swimmer => (Color::from_rgba(255, 50, 160, 255), 1.3),
        };
        dot(cam, trail.at(&trail.zombies, i, z.pos), 2.2 * size, 3.5 * size, color);
    }
    for (i, of) in g.officers.iter().enumerate() {
        dot(cam, trail.at(&trail.officers, i, of.pos), 2.4, 3.5, Color::new(0.3, 0.55, 1.0, 1.0));
    }
    for e in effects {
        match e.fx {
            Fx::Shot(a, b) => line(cam, a, b, 1.0, Color::new(1.0, 0.95, 0.55, 0.55)),
            Fx::Boom(at, r) => {
                let k = (e.ttl / 0.4).clamp(0.0, 1.0);
                disc(cam, at, r * (1.2 - 0.5 * k), Color::new(1.0, 0.55, 0.1, 0.65 * k));
                circle(cam, at, r, 2.0, Color::new(1.0, 0.9, 0.4, k));
            }
        }
    }
    // Mosh pits: a glowing ring that fills as the mutation nears.
    for pit in &g.pits {
        let k = (1.0 - pit.left / PIT_TIME).clamp(0.0, 1.0);
        disc(cam, pit.pos, PIT_RADIUS * k, Color::new(1.0, 0.1, 0.15, 0.20));
        for (width, alpha) in [(12.0, 0.15), (5.0, 0.35), (2.0, 0.95)] {
            circle(cam, pit.pos, PIT_RADIUS, width, Color::new(1.0, 0.2, 0.2, alpha));
        }
        let s = cam.to_screen(pit.pos);
        let label = format!("{:.0}", pit.left.max(0.0).ceil());
        let m = measure_text(&label, None, 32, 1.0);
        draw_text(&label, s.x - m.width * 0.5, s.y + 10.0, 32.0, WHITE);
    }
    for b in &g.blasts {
        danger(cam, b.at, b.radius);
        // Mortar shell in flight. The blast does not say who fired, so it leaves the nearest mortar.
        if b.delay > 0.0 && b.lobbed() && !b.kills_people && !b.heavy {
            let mortar = g.units.iter().filter(|u| u.kind == Kind::Mortar && !u.dead).min_by(|x, y| x.pos.dist(b.at).total_cmp(&y.pos.dist(b.at)));
            if let Some(u) = mortar {
                let t = (1.0 - b.delay / 1.5).clamp(0.0, 1.0);
                dot(cam, p(u.pos.x + (b.at.x - u.pos.x) * t, u.pos.y + (b.at.y - u.pos.y) * t), 2.5, 5.0, WHITE);
            }
        }
    }
    if g.phase == Phase::Planning {
        let pulse = 0.5 + 0.5 * (time * 4.0).sin();
        for &at in &g.outbreaks {
            let r = (28.0f32).max(14.0 / cam.zoom);
            danger(cam, at, r);
            for (grow, a) in [(1.2, 0.6), (1.45, 0.3)] {
                circle(cam, at, r * (grow + 0.1 * pulse), 3.0, Color::new(1.0, 0.1, 0.1, a));
            }
            // Off screen: a marker on the edge of the map area points the way.
            let s = cam.to_screen(at);
            let edge = s.clamp(vec2(16.0, TOP + 16.0), vec2(cam.screen.0 - 16.0, cam.screen.1 - BOTTOM - 16.0));
            if !cam.sees(s, 0.0) || s.y > cam.screen.1 - BOTTOM {
                let dir = (s - edge).normalize_or_zero();
                let side = vec2(-dir.y, dir.x) * 9.0;
                draw_triangle(edge + dir * 14.0, edge + side, edge - side, Color::new(1.0, 0.15, 0.15, 0.6 + 0.4 * pulse));
            }
        }
    }
}
