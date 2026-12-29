//! World drawing. The city is rasterised once on the CPU; everything that moves is cheap quads and lines.

use crate::map::{fill_line, fill_poly, p, Ability, Map, Terrain, CELL, P};
use crate::sim::{By, Hazard, Effect as Cloud, Fx, Game, Kind, Mutant, Order, Phase, Unit, VKind, PIT_RADIUS, PIT_TIME, CLUSTER_RADIUS};
use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation};
use crate::models::{Fleet, Model, Pose};
use macroquad::models::Vertex;
use macroquad::prelude::*;
use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::mem::ManuallyDrop;
use std::rc::Rc;

/// Height of the top info panel and of the bottom build bar.
pub const TOP: f32 = 48.0;
pub const BOTTOM: f32 = 120.0;

#[derive(Clone, Copy)]
pub struct Cam {
    pub center: P,
    /// Screen pixels per metre.
    pub zoom: f32,
    pub screen: (f32, f32),
    /// Graphics quality: 0 low, 1 medium, 2 high.
    pub quality: u8,
}

impl Cam {
    fn mid(&self) -> (f32, f32) {
        (self.screen.0 * 0.5, (TOP + self.screen.1 - BOTTOM) * 0.5)
    }
    /// No margins: the map covers the window. `min_zoom` zooms further in (to the current stage's width).
    pub fn cover(map_w: f32, map_h: f32, screen: (f32, f32), center: P, min_zoom: f32) -> Cam {
        let zoom = min_zoom.max(screen.0 / map_w).max(screen.1 / map_h).min(14.0);
        let mut cam = Cam { center, zoom, screen, quality: 2 };
        let (x, y) = cam.mid();
        let keep = |v: f32, before: f32, after: f32, len: f32| v.min(len - after / zoom).max(before / zoom);
        cam.center = p(keep(center.x, x, screen.0 - x, map_w), keep(center.y, y, screen.1 - y, map_h));
        cam
    }
    /// The furthest zoom shows the whole map between the bars, with some air around it.
    /// Map edges stay out of the part between the bars until the map is smaller than that; then it is centred.
    pub fn clamp(&mut self, map_w: f32, map_h: f32) {
        let (w, h) = (self.screen.0, (self.screen.1 - TOP - BOTTOM).max(1.0));
        self.zoom = self.zoom.min(14.0).max((w / map_w).min(h / map_h) * 0.8);
        let keep = |v: f32, half: f32, len: f32| if half * 2.0 >= len { len * 0.5 } else { v.clamp(half, len - half) };
        self.center = p(keep(self.center.x, w * 0.5 / self.zoom, map_w), keep(self.center.y, h * 0.5 / self.zoom, map_h));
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
    /// Low quality keeps buildings flat at every zoom.
    pub fn close(&self) -> f32 {
        if self.quality == 0 { f32::MAX } else { CLOSE }
    }
    pub fn sees(&self, s: Vec2, margin: f32) -> bool {
        s.x > -margin && s.y > -margin && s.x < self.screen.0 + margin && s.y < self.screen.1 + margin
    }
}

/// Behind the map.
pub const BACKGROUND: Color = Color::new(0.047, 0.047, 0.07, 1.0);
const WATER: [u8; 4] = [24, 62, 118, 255];
const GROUND: [u8; 4] = [47, 53, 76, 255];
const ROAD: [u8; 4] = [66, 74, 101, 255];
const PARK: [u8; 4] = [38, 76, 64, 255];
const ROOF: [u8; 3] = [122, 110, 91];
const DECK: [u8; 4] = [92, 96, 114, 255];
/// From this zoom (pixels per metre) buildings are drawn as raised polygons instead of texture.
const CLOSE: f32 = 2.2;
/// Cell size in metres of the horde glow and of the blood stain.
const HEAT: f32 = 6.0;
/// Most squares the glow and stain grids have; a big city gets bigger squares.
const HEAT_MOST: f32 = 400_000.0;

fn heat_side(map: &Map) -> f32 {
    HEAT.max((map.w * map.h / HEAT_MOST).sqrt())
}

/// Metres per pixel of the fallen: 1, or more where the map would not fit a texture.
fn body_scale(w: f32, h: f32) -> f32 {
    (w.max(h) / 4096.0).max(1.0)
}

/// Texture pixels per metre.
fn city_scale(map: &Map) -> f32 {
    (4096.0 / map.w.max(map.h)).min(1.5)
}

/// What the renderer keeps besides the city texture `raster` returns.
struct Gfx {
    /// The city without buildings, for close zoom.
    bare: Texture2D,
    /// Per building: roof triangles, bounding box, weight of "inside the stage".
    roofs: Vec<(Vec<[P; 3]>, P, P, f32, Vec<usize>)>,
    dot: Texture2D,
    soft: Texture2D,
    add: Material,
    /// Copies without blending: the cheapest full-screen draw there is.
    opaque: Material,
    live: Live,
    cache: Option<Cache>,
}

/// The slow-changing layer (everything under the dots), drawn once while the view holds still.
struct Cache {
    rt: RenderTarget,
    key: u64,
    /// Battle history time the picture shows, and when it was drawn. `None`: not drawn yet.
    drawn: Option<(f32, f64)>,
}

/// Battle history, kept when the city is redrawn mid-battle.
struct Live {
    glow: Texture2D,
    stain: Texture2D,
    /// Union of gun reach, and the guns it was painted from.
    range: Texture2D,
    range_key: Vec<[f32; 4]>,
    /// `body_scale` metres per pixel, painted once per death.
    bodies: Texture2D,
    /// Per HEAT cell: how recently zombies pressed a wall there (.0) or somebody died (.1).
    heat: Vec<(f32, f32)>,
    civs: Vec<P>,
    zombies: Vec<P>,
    at: f32,
    size: (usize, usize),
}

impl Live {
    fn cells(map: &Map) -> (usize, usize) {
        ((map.w / heat_side(map)).ceil() as usize, (map.h / heat_side(map)).ceil() as usize)
    }
    fn new(map: &Map) -> Live {
        let size = Live::cells(map);
        let blank = |w: usize, h: usize| {
            let t = Texture2D::from_rgba8(w as u16, h as u16, &vec![0; w * h * 4]);
            t.set_filter(FilterMode::Linear);
            t
        };
        Live {
            glow: blank(size.0, size.1),
            stain: blank(size.0, size.1),
            range: blank((map.w / RANGE_CELL).ceil() as usize, (map.h / RANGE_CELL).ceil() as usize),
            range_key: Vec::new(),
            bodies: {
                let m = body_scale(map.w, map.h);
                let t = blank((map.w / m).ceil() as usize, (map.h / m).ceil() as usize);
                t.set_filter(FilterMode::Nearest);
                t
            },
            heat: vec![(0.0, 0.0); size.0 * size.1],
            civs: Vec::new(),
            zombies: Vec::new(),
            at: f32::MIN,
            size,
        }
    }
}

thread_local! {
    // ManuallyDrop: textures must not be freed by a thread-local destructor after the window is gone.
    static GFX: RefCell<ManuallyDrop<Option<Gfx>>> = const { RefCell::new(ManuallyDrop::new(None)) };
}

fn sprite(alpha: impl Fn(f32) -> f32) -> Texture2D {
    const N: usize = 32;
    let mut bytes = vec![255u8; N * N * 4];
    for (i, px) in bytes.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i % N) as f32 + 0.5 - 16.0, (i / N) as f32 + 0.5 - 16.0);
        px[3] = (alpha((x * x + y * y).sqrt() / 16.0).clamp(0.0, 1.0) * 255.0) as u8;
    }
    let t = Texture2D::from_rgba8(N as u16, N as u16, &bytes);
    t.set_filter(FilterMode::Linear);
    t
}

const VERTEX: &str = "#version 100
attribute vec3 position; attribute vec2 texcoord; attribute vec4 color0;
varying lowp vec2 uv; varying lowp vec4 color;
uniform mat4 Model; uniform mat4 Projection;
void main() { gl_Position = Projection * Model * vec4(position, 1); color = color0 / 255.0; uv = texcoord; }";
const FRAGMENT: &str = "#version 100
varying lowp vec2 uv; varying lowp vec4 color; uniform sampler2D Texture;
void main() { gl_FragColor = color * texture2D(Texture, uv); }";
fn material(color_blend: Option<BlendState>) -> Material {
    load_material(
        ShaderSource::Glsl { vertex: VERTEX, fragment: FRAGMENT },
        MaterialParams { pipeline_params: PipelineParams { color_blend, ..Default::default() }, ..Default::default() },
    )
    .expect("sprite shader")
}

/// Ear clipping. Footprints and zones are simple polygons of a few dozen corners.
fn triangulate(poly: &[P]) -> Vec<[P; 3]> {
    let cross = |a: P, b: P, c: P| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let turn = (0..poly.len()).map(|i| cross(poly[0], poly[i], poly[(i + 1) % poly.len()])).sum::<f32>().signum();
    let mut v = poly.to_vec();
    let mut out = Vec::new();
    while v.len() >= 3 {
        let n = v.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (v[(i + n - 1) % n], v[i], v[(i + 1) % n]);
            let inside = |q: P| [a, b, c].iter().all(|&k| k.dist(q) > 1e-3) && cross(a, b, q) * turn >= 0.0 && cross(b, c, q) * turn >= 0.0 && cross(c, a, q) * turn >= 0.0;
            cross(a, b, c) * turn > 0.0 && !v.iter().any(|&q| inside(q))
        });
        // No ear (repeated or collinear points): drop a corner and go on.
        let i = ear.unwrap_or(0);
        if ear.is_some() {
            out.push([v[(i + n - 1) % n], v[i], v[(i + 1) % n]]);
        }
        v.remove(i);
    }
    // Courtyard slits closed up by rounding can lead the ears astray: check, and cut in slabs if so.
    let real = crate::map::area(poly);
    if (out.iter().map(|t| crate::map::area(t)).sum::<f32>() - real).abs() > (0.01 * real).max(2.0) {
        return slabs(poly);
    }
    out
}

/// Triangles filling what `fill_poly` fills: one band per pair of corner heights.
/// shortcut: wrong where two edges cross inside a band, which building outlines do not do in practice.
fn slabs(poly: &[P]) -> Vec<[P; 3]> {
    let mut ys: Vec<f32> = poly.iter().map(|q| q.y).collect();
    ys.sort_by(f32::total_cmp);
    ys.dedup();
    let mut out = Vec::new();
    for band in ys.windows(2) {
        let (top, bottom) = (band[0], band[1]);
        let mid = (top + bottom) * 0.5;
        // Where each edge through the band meets its top, middle and bottom.
        let mut cuts: Vec<[f32; 3]> = (0..poly.len())
            .map(|i| (poly[i], poly[(i + 1) % poly.len()]))
            .filter(|(a, b)| (a.y <= mid) != (b.y <= mid))
            .map(|(a, b)| [top, mid, bottom].map(|y| a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x)))
            .collect();
        cuts.sort_by(|a, b| a[1].total_cmp(&b[1]));
        for pair in cuts.chunks_exact(2) {
            let (l, r) = (pair[0], pair[1]);
            out.push([p(l[0], top), p(r[0], top), p(r[2], bottom)]);
            out.push([p(l[0], top), p(r[2], bottom), p(l[2], bottom)]);
        }
    }
    out
}

/// Box blur of a `w`-wide grid, `r` cells each way.
fn blur(v: &mut [f32], w: usize, r: usize) {
    let h = v.len() / w;
    let mut line = Vec::new();
    for (lines, len, step, stride) in [(h, w, 1, w), (w, h, w, 1)] {
        for l in 0..lines {
            line.clear();
            line.extend((0..len).map(|i| v[l * stride + i * step]));
            let mut sum: f32 = line[..r.min(len)].iter().sum();
            for i in 0..len {
                if i + r < len {
                    sum += line[i + r];
                }
                if i > r {
                    sum -= line[i - r - 1];
                }
                v[l * stride + i * step] = sum / (2 * r + 1) as f32;
            }
        }
    }
}

/// `t` = 1 keeps the colour, 0 turns it into the flat grey of the city outside the stage.
fn greyed(c: [u8; 3], t: f32) -> [u8; 3] {
    let v = (c[0] as f32 * 0.3 + c[1] as f32 * 0.55 + c[2] as f32 * 0.15) * 0.45 + 16.0;
    c.map(|x| (v + (x as f32 - v) * t) as u8)
}

/// Steepen the blurred stage mask so the edge is soft but not a wide fog.
fn edge(t: f32) -> f32 {
    ((t - 0.5) * 2.5 + 0.5).clamp(0.0, 1.0)
}

/// A city drawn but not shown yet, so the next stage can be prepared behind the old one.
pub struct Raster {
    city: Texture2D,
    gfx: Gfx,
    battle: bool,
}

/// The static city. `g.terrain` decides where water is, so fallen bridges disappear.
pub fn raster(g: &Game) -> Texture2D {
    install(prepare(g))
}

/// Show a prepared city; returns its texture.
pub fn install(new: Raster) -> Texture2D {
    let Raster { city, mut gfx, battle } = new;
    GFX.with(|c| {
        let mut slot = c.borrow_mut();
        if let Some(old) = ManuallyDrop::into_inner(std::mem::replace(&mut *slot, ManuallyDrop::new(None))) {
            if battle && old.live.size == gfx.live.size {
                gfx.live = old.live;
            }
        }
        *slot = ManuallyDrop::new(Some(gfx));
    });
    city
}

pub fn prepare(g: &Game) -> Raster {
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
    for b in &map.bridges {
        fill_line(&b.pts, b.width.max(2.0 * CELL), s, w, h, |x, y| match terrain(x, y) {
            Terrain::Bridge => set(x, y, DECK),
            // Cells a fallen bridge turned into water.
            Terrain::Water => set(x, y, WATER),
            _ => {}
        });
    }

    let mut wet: Vec<f32> = g.terrain.iter().map(|&t| matches!(t, Terrain::Water | Terrain::Bridge) as u8 as f32).collect();
    blur(&mut wet, g.gw, 4);
    for (i, c) in img.bytes.chunks_exact_mut(4).enumerate() {
        if c == WATER {
            let k = ((1.0 - wet[g.cell(p(((i % w) as f32 + 0.5) / s, ((i / w) as f32 + 0.5) / s))]) * 2.2).clamp(0.0, 1.0);
            for (x, up) in c.iter_mut().zip([26.0, 44.0, 40.0]) {
                *x += (k * up) as u8;
            }
        }
    }

    // Long shadows towards the north-east: walk each diagonal keeping the height of the sun ray.
    let mut tall = vec![0.0f32; w * h];
    for b in &map.buildings {
        fill_poly(&b.poly, s, w, h, |x, y| tall[y * w + x] = b.height.max(4.0));
    }
    let drop = std::f32::consts::SQRT_2 / s / 1.7;
    let mut ray = tall.clone();
    let mut shade = vec![0.0f32; w * h];
    for y in (0..h - 1).rev() {
        for x in 1..w {
            let i = y * w + x;
            let from = ray[i + w - 1] - drop;
            if from > tall[i] + 0.5 {
                ray[i] = from;
                shade[i] = 1.0;
            }
        }
    }
    blur(&mut shade, w, 1);
    for (c, k) in img.bytes.chunks_exact_mut(4).zip(&shade) {
        for (x, dark) in c.iter_mut().zip([0.46, 0.43, 0.32]) {
            *x = (*x as f32 * (1.0 - k * dark)) as u8;
        }
    }

    // Stage mask at cell resolution, blurred into a soft, rounded edge.
    let mut mask: Vec<f32> = (0..g.gw * g.gh).map(|c| g.playable(c) as u8 as f32).collect();
    blur(&mut mask, g.gw, 7);
    blur(&mut mask, g.gw, 3);
    let grey_out = |img: &mut Image| {
        if g.stage_poly().is_none() {
            return;
        }
        for (i, c) in img.bytes.chunks_exact_mut(4).enumerate() {
            // Bilinear between cell centres.
            let fx = (((i % w) as f32 + 0.5) / s / CELL - 0.5).max(0.0);
            let fy = (((i / w) as f32 + 0.5) / s / CELL - 0.5).max(0.0);
            let (x, y) = ((fx as usize).min(g.gw - 2), (fy as usize).min(g.gh - 2));
            let (tx, ty) = ((fx - x as f32).min(1.0), (fy - y as f32).min(1.0));
            let m = |dx: usize, dy: usize| mask[(y + dy) * g.gw + x + dx];
            let t = edge((m(0, 0) * (1.0 - tx) + m(1, 0) * tx) * (1.0 - ty) + (m(0, 1) * (1.0 - tx) + m(1, 1) * tx) * ty);
            if t < 0.999 {
                let grey = greyed([c[0], c[1], c[2]], t);
                c[..3].copy_from_slice(&grey);
            }
        }
    };

    let mut full = Image { bytes: img.bytes.clone(), width: img.width, height: img.height };
    grey_out(&mut img);
    let bare = Texture2D::from_image(&img);
    // Crisp stepped edges when zoomed far into it.
    bare.set_filter(FilterMode::Nearest);

    let px: &mut [u8] = &mut full.bytes;
    let mut set = |x: usize, y: usize, c: [u8; 4]| px[(y * w + x) * 4..][..4].copy_from_slice(&c);
    // Extrusion: side walls first so they never paint over a neighbour's roof.
    for b in &map.buildings {
        let d = (b.height * 0.3).clamp(2.0, 12.0);
        for k in [1.0, 0.75, 0.5, 0.25] {
            let moved: Vec<P> = b.poly.iter().map(|q| p(q.x, q.y + d * k)).collect();
            fill_poly(&moved, s, w, h, |x, y| set(x, y, [68, 60, 54, 255]));
        }
    }
    for b in &map.buildings {
        let roof = roof_color(b.height);
        fill_poly(&b.poly, s, w, h, |x, y| set(x, y, [roof[0], roof[1], roof[2], 255]));
    }
    // Passages the simulation carves through footprints.
    for r in &map.roads {
        fill_line(&r.pts, r.width.min(6.0), s, w, h, |x, y| {
            if terrain(x, y) == Terrain::Ground {
                set(x, y, ROAD)
            }
        });
    }
    grey_out(&mut full);

    let roofs = map
        .buildings
        .iter()
        .map(|b| {
            let lo = b.poly.iter().fold(b.center, |a, q| p(a.x.min(q.x), a.y.min(q.y)));
            let hi = b.poly.iter().fold(b.center, |a, q| p(a.x.max(q.x), a.y.max(q.y)));
            // Ways cut through the footprint: people walk there, so colours must not cover them.
            let mut open = Vec::new();
            fill_poly(&b.poly, 1.0 / CELL, g.gw, g.gh, |x, y| {
                if g.terrain[y * g.gw + x] == Terrain::Ground {
                    open.push(y * g.gw + x);
                }
            });
            (triangulate(&b.poly), lo, hi, edge(mask[g.cell(b.center)]), open)
        })
        .collect();
    let gfx = Gfx { bare, roofs, dot: sprite(|r| (1.0 - r) * 8.0), soft: sprite(|r| (1.0 - r * r).max(0.0).powi(2)), add: material(Some(BlendState::new(Equation::Add, BlendFactor::Value(BlendValue::SourceAlpha), BlendFactor::One))), opaque: material(None), live: Live::new(map), cache: None };
    let city = Texture2D::from_image(&full);
    city.set_filter(FilterMode::Linear);
    Raster { city, gfx, battle: g.phase == Phase::Battle }
}

/// Roof colour of a building a unit holds.
const HELD: [u8; 3] = [24, 104, 108];
/// The one colour of every gun's range.
const RANGE: (u8, u8, u8) = (130, 195, 255);
/// Cell size in metres of the range mask.
const RANGE_CELL: f32 = 4.0;

/// The aim that changes what a gun covers. Other guns turn with every target, which must not redo cached layers.
fn cone_aim(u: &Unit) -> f32 {
    u.kind.cone().map_or(0.0, |_| u.aim)
}

/// Paint the union of every gun's reach into one mask, so overlaps never stack. Redone only when a gun changes.
fn ranges(g: &Game, live: &mut Live) {
    let guns: Vec<(f32, f32, &Unit)> = g.units.iter().filter(|u| !u.dead).filter_map(|u| g.reach(u).map(|(lo, hi)| (lo, hi, u))).collect();
    let key: Vec<[f32; 4]> = guns.iter().map(|&(_, hi, u)| [u.pos.x, u.pos.y, hi, cone_aim(u)]).collect();
    if key == live.range_key {
        return;
    }
    live.range_key = key;
    let (w, h) = (live.range.width() as usize, live.range.height() as usize);
    let mut bytes = vec![0u8; w * h * 4];
    let mut over = vec![0u8; w * h];
    for (lo, hi, u) in guns {
        // A touch stronger per overlapping gun, up to a low cap.
        let mut paint = |x: usize, y: usize| {
            over[y * w + x] = (over[y * w + x] + 1).min(4);
            bytes[(y * w + x) * 4..][..4].copy_from_slice(&[RANGE.0, RANGE.1, RANGE.2, 26 + 9 * over[y * w + x]]);
        };
        if matches!(u.kind, Kind::Garrison | Kind::Turret | Kind::Sniper | Kind::Railgun) {
            let s = seen(g, u, lo, hi);
            // Mask cells whose centre lies in [from, from + len).
            let span = |from: f32, len: f32, max: usize| ((from / RANGE_CELL - 0.5).ceil().max(0.0) as usize)..(((from + len) / RANGE_CELL - 0.5).ceil().max(0.0) as usize).min(max);
            for &(rx, ry, rw) in &s.1 {
                for y in span(ry, s.0, h) {
                    for x in span(rx, rw, w) {
                        paint(x, y);
                    }
                }
            }
            continue;
        }
        let cells = |v: f32, len: usize| ((v.max(0.0) / RANGE_CELL) as usize).min(len);
        for y in cells(u.pos.y - hi, h)..cells(u.pos.y + hi + RANGE_CELL, h) {
            for x in cells(u.pos.x - hi, w)..cells(u.pos.x + hi + RANGE_CELL, w) {
                let (dx, dy) = ((x as f32 + 0.5) * RANGE_CELL - u.pos.x, (y as f32 + 0.5) * RANGE_CELL - u.pos.y);
                let d = (dx * dx + dy * dy).sqrt();
                let turned = (dy.atan2(dx) - u.aim + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                if d >= lo && d <= hi && u.kind.cone().map_or(true, |c| turned.abs() <= c) {
                    paint(x, y);
                }
            }
        }
    }
    live.range.update(&Image { bytes, width: w as u16, height: h as u16 });
}

fn health_color(left: f32) -> Color {
    Color::new(1.0, (left * 1.1 - 0.1).clamp(0.1, 0.9), 0.15, 1.0)
}

fn roof_color(height: f32) -> [u8; 3] {
    let v = (height * 0.6).min(22.0) as u8;
    [ROOF[0] + v, ROOF[1] + v, ROOF[2] + v]
}

/// Where the top of something `h` metres tall, standing at screen point `s`, appears.
pub fn lift(cam: &Cam, s: Vec2, h: f32) -> Vec2 {
    if cam.zoom < cam.close() {
        return s;
    }
    let m = cam.mid();
    s + (s - vec2(m.0, m.1)) * (h / 450.0).min(0.12) - vec2(0.0, h.min(60.0) * 0.16 * cam.zoom)
}

/// Untextured or sprite triangles, sent in chunks that fit one macroquad draw call.
struct Batch(Mesh);

impl Batch {
    fn new(texture: Option<&Texture2D>) -> Batch {
        Batch(Mesh { vertices: Vec::new(), indices: Vec::new(), texture: texture.cloned() })
    }
    fn push<const N: usize>(&mut self, v: [(Vec2, Vec2); N], idx: &[u16], color: Color) {
        if self.0.indices.len() + idx.len() > 4800 {
            self.flush();
        }
        let base = self.0.vertices.len() as u16;
        self.0.vertices.extend(v.map(|(at, uv)| Vertex::new2(at.extend(0.0), uv, color)));
        self.0.indices.extend(idx.iter().map(|i| base + i));
    }
    fn tri(&mut self, a: Vec2, b: Vec2, c: Vec2, color: Color) {
        self.push([(a, Vec2::ZERO), (b, Vec2::ZERO), (c, Vec2::ZERO)], &[0, 1, 2], color);
    }
    fn quad(&mut self, v: [(Vec2, Vec2); 4], color: Color) {
        self.push(v, &[0, 1, 2, 0, 2, 3], color);
    }
    /// The sprite centred on `s`, `d` pixels across.
    fn dot(&mut self, s: Vec2, d: f32, color: Color) {
        let h = d * 0.5;
        self.quad([(s + vec2(-h, -h), vec2(0.0, 0.0)), (s + vec2(h, -h), vec2(1.0, 0.0)), (s + vec2(h, h), vec2(1.0, 1.0)), (s + vec2(-h, h), vec2(0.0, 1.0))], color);
    }
    /// A line whose brightness falls off across its width like the sprite does.
    fn line(&mut self, a: Vec2, b: Vec2, width: f32, color: Color) {
        let d = (b - a).normalize_or_zero();
        let n = vec2(-d.y, d.x) * width * 0.5;
        let (top, bottom) = (vec2(0.5, 0.0), vec2(0.5, 1.0));
        self.quad([(a + n, top), (b + n, top), (b - n, bottom), (a - n, bottom)], color);
    }
    fn flush(&mut self) {
        if !self.0.indices.is_empty() {
            draw_mesh(&self.0);
            self.0.vertices.clear();
            self.0.indices.clear();
        }
    }
}

/// How soft the growing edge is, as a share of the way it goes.
const SOFT_EDGE: f32 = 0.06;

/// City limits growing from one stage's shape to the next.
pub struct Reveal {
    /// 0 = the old stage, 1 = the new.
    pub grown: f32,
    /// Light along the edge; 0 on low quality.
    pub glow: f32,
    /// Per cell, when the edge gets there: 0 in the old stage, SOFT_EDGE to 1 on the way out.
    arrival: Vec<f32>,
    grid: (usize, usize),
    texture: Texture2D,
    material: Material,
}

const REVEAL: &str = "#version 100
precision mediump float;
varying vec2 uv; varying vec4 color;
uniform sampler2D Texture; uniform sampler2D Arrival;
uniform vec2 Span; uniform float Grown; uniform float Glow;
void main() {
  vec3 c = texture2D(Texture, uv).rgb;
  vec4 a = texture2D(Arrival, uv * Span);
  float m = clamp((Grown * 1.06 - a.r) / 0.06 + 1.0, 0.0, 1.0);
  m = m * m * (3.0 - 2.0 * m);
  // The picture is already grey outside the new stage: undo that first, or it would be greyed twice.
  float light = (dot(c, vec3(0.3, 0.55, 0.15)) - (1.0 - a.g) * 0.063) / mix(0.45, 1.0, a.g);
  float v = light * 0.45 + 0.063;
  float edge = 4.0 * m * (1.0 - m) * a.g * Glow;
  c = mix(vec3(v), c, m) + vec3(0.25, 0.62, 1.0) * (edge * 0.35 + edge * edge * edge * 0.4);
  gl_FragColor = vec4(c, 1.0);
}";
const REVEAL_VERTEX: &str = "#version 100
precision highp float;
attribute vec3 position; attribute vec2 texcoord; attribute vec4 color0;
varying vec2 uv; varying vec4 color;
uniform mat4 Model; uniform mat4 Projection;
void main() { gl_Position = Projection * Model * vec4(position, 1); color = color0 / 255.0; uv = texcoord; }";

/// Rough distance in cells from every cell to the nearest `true` one, or to the map edge if `rim`.
fn distance(at: &[bool], w: usize, rim: bool) -> Vec<f32> {
    let h = at.len() / w;
    let far = (w + h) as f32;
    let mut d: Vec<f32> = at.iter().map(|&b| if b { 0.0 } else { far }).collect();
    let mut pass = |order: &mut dyn Iterator<Item = usize>, sign: isize| {
        for i in order {
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            for (dx, dy, len) in [(-1, 0, 1.0), (0, -1, 1.0), (-1, -1, 1.414), (1, -1, 1.414)] {
                let (nx, ny) = (x + dx * sign, y + dy * sign);
                let near = if nx >= 0 && ny >= 0 && nx < w as isize && ny < h as isize { d[ny as usize * w + nx as usize] } else if rim { 0.0 } else { far };
                d[i] = d[i].min(near + len);
            }
        }
    };
    pass(&mut (0..w * h), 1);
    pass(&mut (0..w * h).rev(), -1);
    d
}

/// When the edge passes each cell of `to`: spread between the old limits and the new, whatever their shapes.
fn arrival(from: Option<&Game>, to: &Game) -> Vec<f32> {
    let outside: Vec<bool> = (0..to.gw * to.gh).map(|c| !to.playable(c)).collect();
    let left = distance(&outside, to.gw, true);
    let done: Vec<f32> = match from {
        Some(old) => {
            // A city's windows differ: look the old limits up by place.
            let (dx, dy) = (to.map.origin.x - old.map.origin.x, to.map.origin.y - old.map.origin.y);
            let inside: Vec<bool> = (0..outside.len())
                .map(|c| {
                    let q = to.center(c);
                    let q = p(q.x + dx, q.y + dy);
                    q.x >= 0.0 && q.y >= 0.0 && q.x < old.map.w && q.y < old.map.h && old.playable(old.cell(q))
                })
                .collect();
            distance(&inside, to.gw, false).iter().zip(&left).map(|(d, l)| d / (d + l).max(1e-3)).collect()
        }
        // No old stage: out from the middle.
        None => {
            let most = left.iter().fold(1.0f32, |m, &l| m.max(l));
            left.iter().map(|l| 1.0 - l / most).collect()
        }
    };
    let mut at: Vec<f32> = done.iter().map(|&t| if t <= 0.0 && from.is_some() { 0.0 } else { SOFT_EDGE + (1.0 - SOFT_EDGE) * t }).collect();
    // Or the first line would show the cells as steps.
    blur(&mut at, to.gw, 2);
    at
}

impl Reveal {
    pub fn new(from: Option<&Game>, to: &Game) -> Reveal {
        let (w, h) = (to.gw, to.gh);
        let arrival = arrival(from, to);
        let mut inside: Vec<f32> = (0..w * h).map(|c| to.playable(c) as u8 as f32).collect();
        if to.stage_poly().is_some() {
            blur(&mut inside, w, 7);
            blur(&mut inside, w, 3);
        }
        let mut bytes = vec![255u8; w * h * 4];
        for (i, px) in bytes.chunks_exact_mut(4).enumerate() {
            // Scattered rounding, or slow stretches of the edge would move in steps.
            let grain = ((i % w * 7 + i / w * 13) % 16) as f32 / 16.0;
            px[0] = (arrival[i] * 255.0 + grain).min(255.0) as u8;
            px[1] = (edge(inside[i]) * 255.0) as u8;
        }
        let texture = Texture2D::from_rgba8(w as u16, h as u16, &bytes);
        texture.set_filter(FilterMode::Linear);
        let material = load_material(
            ShaderSource::Glsl { vertex: REVEAL_VERTEX, fragment: REVEAL },
            MaterialParams {
                textures: vec!["Arrival".into()],
                uniforms: vec![UniformDesc::new("Span", UniformType::Float2), UniformDesc::new("Grown", UniformType::Float1), UniformDesc::new("Glow", UniformType::Float1)],
                ..Default::default()
            },
        )
        .expect("reveal shader");
        Reveal { grown: 0.0, glow: 1.0, arrival, grid: (w, h), texture, material }
    }

    /// 0 = still grey at `q`, 1 = fully in the stage.
    fn shown(&self, q: P) -> f32 {
        let cell = |v: f32, len: usize| ((v / CELL).max(0.0) as usize).min(len - 1);
        let at = self.arrival[cell(q.y, self.grid.1) * self.grid.0 + cell(q.x, self.grid.0)];
        ((self.grown * (1.0 + SOFT_EDGE) - at) / SOFT_EDGE + 1.0).clamp(0.0, 1.0)
    }
}

/// A copy of the frame just drawn. Call before `next_frame`.
pub fn snapshot() -> Texture2D {
    // SAFETY: called between draws on the one drawing thread; it only sends the queued draw calls.
    unsafe { get_internal_gl().flush() };
    let (w, h) = (screen_width() as u16, screen_height() as u16);
    let t = Texture2D::from_rgba8(w, h, &vec![0; w as usize * h as usize * 4]);
    t.grab_screen();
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

/// Half the width a gate is drawn, in metres: wider than its opening, and never tiny on screen.
pub fn gate_half(cam: &Cam) -> f32 {
    7.0f32.max(21.0 / cam.zoom)
}

/// Two posts and a pair of doors. Higher levels are iron-bound, then steel, then dark steel and gold.
fn gate(cam: &Cam, g: &Game, i: usize) {
    let at = g.gates[i].at;
    if !cam.sees(cam.to_screen(at), 4.0 * gate_half(cam) * cam.zoom) {
        return;
    }
    let (level, open) = (g.gates[i].level, g.gate_hp(i).0 <= 0.0);
    let (dir, half) = (g.gate_dir(at), gate_half(cam));
    let along = |k: f32| p(at.x + dir.x * k * half, at.y + dir.y * k * half);
    let tall = (8.0 * cam.zoom).max(11.0);
    // A box standing on the line `a` to `b`: its four sides, then its top. Returns the top corners.
    let block = |a: P, b: P, thick: f32, height: f32, color: Color| {
        let d = vec2(-dir.y, dir.x) * (thick * cam.zoom).max(thick * 2.0) * 0.5;
        let (a, b) = (cam.to_screen(a), cam.to_screen(b));
        let ground = [a + d, b + d, b - d, a - d];
        let top = ground.map(|q| lift(cam, q, 6.0 * height) - vec2(0.0, if cam.zoom < cam.close() { tall * height } else { 0.0 }));
        let side = Color::new(color.r * 0.55, color.g * 0.55, color.b * 0.55, 1.0);
        for k in 0..4 {
            let n = (k + 1) % 4;
            draw_triangle(ground[k], ground[n], top[n], side);
            draw_triangle(ground[k], top[n], top[k], side);
        }
        draw_triangle(top[0], top[1], top[2], color);
        draw_triangle(top[0], top[2], top[3], color);
        top
    };
    if !open {
        let (wood, steel) = (Color::new(0.66, 0.42, 0.17, 1.0), Color::new(0.62, 0.68, 0.78, 1.0));
        let (door, metal) = match level {
            0 => (wood, Color::new(0.30, 0.17, 0.07, 1.0)),
            1 => (wood, Color::new(0.75, 0.78, 0.82, 1.0)),
            2 => (steel, Color::new(0.20, 0.22, 0.28, 1.0)),
            _ => (Color::new(0.24, 0.25, 0.32, 1.0), Color::new(1.0, 0.82, 0.25, 1.0)),
        };
        let top = block(along(-0.75), along(0.75), 3.6, 0.7, door);
        let lerp = |a: Vec2, b: Vec2, t: f32| a + (b - a) * t;
        let thick = (0.5 * cam.zoom).max(1.5);
        // Plank seams on wood; bars across and along once it is iron-bound.
        let bars = if level == 0 { 2 } else { 6 };
        for k in 1..bars {
            let t = k as f32 / bars as f32;
            let (a, b) = (lerp(top[0], top[1], t), lerp(top[3], top[2], t));
            draw_line(a.x, a.y, b.x, b.y, thick, metal);
        }
        if level > 0 {
            for t in [0.15, 0.85] {
                let (a, b) = (lerp(top[0], top[3], t), lerp(top[1], top[2], t));
                draw_line(a.x, a.y, b.x, b.y, thick, metal);
            }
        }
        // Where the two doors meet.
        let (a, b) = (lerp(top[0], top[1], 0.5), lerp(top[3], top[2], 0.5));
        draw_line(a.x, a.y, b.x, b.y, thick * 1.8, BLACK);
    }
    let post = match (open, level) {
        (true, _) => Color::new(0.55, 0.20, 0.10, 1.0),
        (_, 3) => Color::new(1.0, 0.82, 0.25, 1.0),
        _ => Color::new(1.0, 0.86, 0.45, 1.0),
    };
    for k in [-1.0, 0.75] {
        let top = block(along(k), along(k + 0.25), 4.8, 1.0, post);
        for n in 0..4 {
            draw_line(top[n].x, top[n].y, top[(n + 1) % 4].x, top[(n + 1) % 4].y, 1.0, BLACK);
        }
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

/// Thin and ragged, so the crowd under a fire stays visible.
fn flames(cam: &Cam, at: P, radius: f32, time: f32, crowded: bool) {
    let s = cam.to_screen(at);
    let rim = |i: usize| {
        let a = i as f32 / 24.0 * std::f32::consts::TAU;
        let r = radius * cam.zoom * (0.85 + 0.15 * ((i % 24) as f32 * 2.7 + time * 6.0 + at.x).sin() + if i % 2 == 0 { 0.08 } else { -0.08 });
        s + vec2(a.cos(), a.sin()) * r
    };
    for i in 0..24 {
        let (a, b) = (rim(i), rim(i + 1));
        draw_triangle(s, a, b, Color::new(1.0, 0.45, 0.05, if crowded { 0.09 } else { 0.14 }));
        if !crowded {
            draw_line(a.x, a.y, b.x, b.y, 1.5, Color::new(1.0, 0.6, 0.1, 0.45));
        }
    }
}

/// Translucent red area: strikes and outbreaks.
pub fn danger(cam: &Cam, at: P, radius: f32) {
    disc(cam, at, radius, Color::new(1.0, 0.1, 0.12, 0.22));
    circle(cam, at, radius, 1.5, Color::new(1.0, 0.25, 0.25, 0.85));
}

pub fn unit_size(cam: &Cam) -> f32 {
    (7.0 * cam.zoom).clamp(9.0, 36.0)
}

/// Model of a roof gun; traps have none.
fn gun_model(kind: Kind) -> Option<Model> {
    Some(match kind {
        Kind::Mortar => Model::Mortar,
        Kind::Sniper => Model::Sniper,
        Kind::Turret => Model::Turret,
        Kind::Railgun => Model::Railgun,
        Kind::Howitzer => Model::Howitzer,
        Kind::Mlrs => Model::Mlrs,
        Kind::FireMortar => Model::FireMortar,
        Kind::GasMortar => Model::GasMortar,
        Kind::Garrison | Kind::Spikes | Kind::Mine | Kind::C4 | Kind::ChemMine | Kind::Napalm | Kind::Oil => return None,
    })
}

/// Where a unit appears on screen: on its roof, as the roof is drawn.
pub fn unit_screen(cam: &Cam, g: &Game, u: &Unit) -> Vec2 {
    lift(cam, cam.to_screen(u.pos), u.building.map_or(0.0, |b| g.map.buildings[b].height))
}

/// A roof gun's model and pose. Placed by where its roof is drawn, so `alt` stays 0.
fn gun(cam: &Cam, g: &Game, u: &Unit) -> Option<(Model, Pose)> {
    Some((gun_model(u.kind)?, Pose { at: cam.to_world(unit_screen(cam, g, u)), heading: u.aim, alt: 0.0, aim: None, spin: 0.0 }))
}

/// Every standing roof gun.
pub fn guns(cam: &Cam, g: &Game) -> Vec<(Model, Pose)> {
    g.units.iter().filter(|u| !u.dead).filter_map(|u| gun(cam, g, u)).collect()
}

/// A unit about to be placed, red when it cannot go there.
pub fn unit_ghost(cam: &Cam, g: &Game, fleet: &Fleet, u: &Unit, ok: bool) {
    match gun(cam, g, u) {
        Some((model, pose)) => fleet.ghost(cam, model, &pose, ok),
        // A garrison is just its coloured roof; the icon only marks a spot with no building.
        None if u.kind == Kind::Garrison && u.building.is_some() => {}
        None => unit_icon(cam, u.kind, u.pos, if ok { 0.8 } else { 0.35 }),
    }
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
        Kind::Railgun => (c(80, 230, 230), "R"),
        Kind::Howitzer => (c(200, 110, 40), "H"),
        Kind::Mlrs => (c(150, 190, 60), "L"),
        Kind::FireMortar => (c(255, 80, 20), "F"),
        Kind::GasMortar => (c(150, 230, 90), "g"),
        Kind::ChemMine => (c(120, 200, 60), "!"),
        Kind::Napalm => (c(255, 120, 0), "N"),
        Kind::Oil => (c(90, 70, 50), "o"),
    };
    draw_rectangle(s.x - d * 0.5 - 1.5, s.y - d * 0.5 - 1.5, d + 3.0, d + 3.0, Color::new(0.0, 0.0, 0.0, alpha));
    draw_rectangle(s.x - d * 0.5, s.y - d * 0.5, d, d, fill);
    if d >= 11.0 {
        let size = (d * 1.3) as u16;
        let m = measure_text(letter, None, size, 1.0);
        draw_text(letter, s.x - m.width * 0.5, s.y + m.offset_y * 0.5, size as f32, Color::new(0.0, 0.0, 0.0, alpha));
    }
}

/// Colour a building's roof.
pub fn fill_building(cam: &Cam, g: &Game, building: usize, color: Color) {
    let height = g.map.buildings[building].height;
    GFX.with(|c| {
        let slot = c.borrow();
        let Some(gfx) = slot.as_ref() else { return };
        let (tris, lo, hi, _, open) = &gfx.roofs[building];
        let (a, b) = (cam.to_screen(*lo), cam.to_screen(*hi));
        if b.x < -100.0 || b.y < -100.0 || a.x > cam.screen.0 + 100.0 || a.y > cam.screen.1 + 100.0 {
            return;
        }
        let mut batch = Batch::new(None);
        for t in tris {
            let [a, b, c] = t.map(|q| lift(cam, cam.to_screen(q), height));
            batch.tri(a, b, c, color);
        }
        passages(&mut batch, cam, g, open, 1.0);
        batch.flush();
    });
}

/// Road-coloured ground level squares over a roof.
fn passages(batch: &mut Batch, cam: &Cam, g: &Game, cells: &[usize], stage: f32) {
    let c = greyed([ROAD[0], ROAD[1], ROAD[2]], stage);
    for &i in cells {
        let q = g.center(i);
        let (a, b) = (cam.to_screen(p(q.x - CELL * 0.5, q.y - CELL * 0.5)), cam.to_screen(p(q.x + CELL * 0.5, q.y + CELL * 0.5)));
        batch.quad([a, vec2(b.x, a.y), b, vec2(a.x, b.y)].map(|v| (v, Vec2::ZERO)), Color::from_rgba(c[0], c[1], c[2], 255));
    }
}

const RUBBLE: Color = Color::new(0.36, 0.31, 0.27, 1.0);

/// Toppled towers, and from far out the fallen buildings painted over the city picture.
fn ruins(cam: &Cam, g: &Game) {
    let mut batch = Batch::new(None);
    if cam.zoom < cam.close() {
        GFX.with(|c| {
            let c = c.borrow();
            let Some(gfx) = c.as_ref() else { return };
            for &i in &g.ruins {
                // Twice: the roof, and the strip of wall painted below it.
                let d = (g.map.buildings[i].height * 0.3).clamp(2.0, 12.0);
                for dy in [0.0, d] {
                    for t in &gfx.roofs[i].0 {
                        let [a, b, c] = t.map(|q| cam.to_screen(p(q.x, q.y + dy)));
                        batch.tri(a, b, c, RUBBLE);
                    }
                }
            }
        });
    }
    for s in &g.strips {
        let v = s.map(|q| (cam.to_screen(q), Vec2::ZERO));
        batch.quad(v, RUBBLE);
    }
    batch.flush();
}

/// Visible buildings as raised blocks, far from the view centre first.
fn raised(cam: &Cam, g: &Game, gfx: &Gfx, tinted: &HashMap<usize, [u8; 3]>) {
    let (from, to) = (cam.to_world(vec2(0.0, 0.0)), cam.to_world(vec2(cam.screen.0, cam.screen.1)));
    let mid = p((from.x + to.x) * 0.5, (from.y + to.y) * 0.5);
    let mut seen: Vec<(f32, usize)> = gfx
        .roofs
        .iter()
        .enumerate()
        .filter(|(_, (_, lo, hi, ..))| hi.x > from.x - 30.0 && hi.y > from.y - 30.0 && lo.x < to.x + 30.0 && lo.y < to.y + 40.0)
        .map(|(i, (_, lo, hi, ..))| (mid.dist(p((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5)), i))
        .collect();
    seen.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut batch = Batch::new(None);
    for (_, i) in seen {
        let (tris, _, _, stage, open) = &gfx.roofs[i];
        let b = &g.map.buildings[i];
        if g.fallen(i) {
            for t in tris {
                let [a, c, d] = t.map(|q| cam.to_screen(q));
                batch.tri(a, c, d, RUBBLE);
            }
            continue;
        }
        let roof = tinted.get(&i).copied().unwrap_or_else(|| roof_color(b.height));
        let col = |k: f32| {
            let c = greyed(roof.map(|x| (x as f32 * k) as u8), *stage);
            Color::from_rgba(c[0], c[1], c[2], 255)
        };
        for k in 0..b.poly.len() {
            let (u, v) = (b.poly[k], b.poly[(k + 1) % b.poly.len()]);
            let (a, c) = (cam.to_screen(u), cam.to_screen(v));
            let (at, ct) = (lift(cam, a, b.height), lift(cam, c, b.height));
            // Walls facing east-west are lighter than those facing north-south.
            let side = 0.46 + 0.24 * ((v.y - u.y).abs() / u.dist(v).max(0.01));
            batch.quad([(a, Vec2::ZERO), (c, Vec2::ZERO), (ct, Vec2::ZERO), (at, Vec2::ZERO)], col(side));
        }
        for t in tris {
            let [a, c, d] = t.map(|q| lift(cam, cam.to_screen(q), b.height));
            batch.tri(a, c, d, col(1.0));
        }
        if tinted.contains_key(&i) {
            passages(&mut batch, cam, g, open, *stage);
        }
    }
    batch.flush();
}

/// Who is in `was` but no longer in `now`. The sim removes people and zombies keeping the order.
fn gone(was: &[P], now: &[P]) -> Vec<P> {
    let mut j = 0;
    let near = |a: P, j: usize| now.get(j).is_some_and(|&b| a.dist(b) < 4.0);
    let mut out = Vec::new();
    for &a in was {
        if near(a, j) {
            j += 1;
        } else if near(a, j + 1) {
            j += 2;
        } else {
            out.push(a);
        }
    }
    // shortcut: a reordered list would look like mass death; drop such a sample.
    if out.len() > was.len() / 8 + 40 {
        out.clear();
    }
    out
}

/// Ten times a game second: paint new bodies and refresh the horde glow and blood stain.
fn history(g: &Game, live: &mut Live, walls: &[(usize, f32, bool)], quality: u8) {
    if (g.time - live.at).abs() < 0.1 {
        return;
    }
    if g.time < live.at {
        *live = Live::new(&g.map);
    }
    live.at = g.time;
    let (w, h) = live.size;
    let side = heat_side(&g.map);
    let at = |q: P| ((q.y / side) as usize).min(h - 1) * w + ((q.x / side) as usize).min(w - 1);

    let civs: Vec<P> = g.civs.iter().map(|c| c.pos).collect();
    let zombies: Vec<P> = g.zombies.iter().map(|z| z.pos).collect();
    let (dead_civs, dead_zombies) = (gone(&live.civs, &civs), gone(&live.zombies, &zombies));
    for &q in &dead_civs {
        live.heat[at(q)].1 = (live.heat[at(q)].1 + 0.25).min(1.0);
    }
    for q in dead_civs.into_iter().chain(dead_zombies) {
        // Scatter a little so bodies in one spot read as a pile, not a pixel.
        let k = (q.x * 37.0 + q.y * 91.0) as i32;
        let m = body_scale(g.map.w, g.map.h);
        let (x, y) = (((q.x + (k.rem_euclid(5) - 2) as f32) / m) as i32, ((q.y + ((k / 5).rem_euclid(5) - 2) as f32) / m) as i32);
        if x >= 0 && y >= 0 && x < live.bodies.width() as i32 && y < live.bodies.height() as i32 {
            let grey = Image { bytes: vec![138, 138, 150, 185], width: 1, height: 1 };
            live.bodies.update_part(&grey, x, y, 1, 1);
        }
    }
    live.civs = civs;
    live.zombies = zombies;
    // Low draws neither the stain nor the glow, and only High the glow.
    if quality == 0 {
        return;
    }

    let mut pressed = vec![false; w * h];
    for &(c, ..) in walls {
        pressed[at(g.center(c))] = true;
    }
    let mut count = vec![0.0f32; w * h];
    // Per 6 m square, whatever the square really is, so a horde glows the same on any map.
    let each = (HEAT / side).powi(2);
    for &q in &live.zombies {
        count[at(q)] += each;
    }
    for (i, v) in live.heat.iter_mut().enumerate() {
        v.0 *= 0.93;
        v.1 *= 0.992;
        if pressed[i] && g.phase == Phase::Battle {
            v.0 = (v.0 + 0.05 * count[i]).min(1.0);
        }
    }
    let upload = |t: &Texture2D, bytes: Vec<u8>| t.update(&Image { bytes, width: w as u16, height: h as u16 });

    if quality == 2 {
        let mut glow: Vec<f32> = count.iter().map(|&n| (n / 4.0).min(2.0)).collect();
        blur(&mut glow, w, 1);
        blur(&mut glow, w, 1);
        // Green, turning yellow where the horde is thickest.
        upload(&live.glow, glow.iter().flat_map(|&v| [(40.0 + 200.0 * (v - 0.35).clamp(0.0, 1.0)) as u8, 255, 70, (v.min(1.0) * 150.0) as u8]).collect());
    }

    let mut red: Vec<f32> = live.heat.iter().map(|v| v.0).collect();
    let mut purple: Vec<f32> = live.heat.iter().map(|v| v.1).collect();
    for v in [&mut red, &mut purple] {
        blur(v, w, 2);
        blur(v, w, 1);
    }
    let stain = red.iter().zip(&purple).flat_map(|(&r, &u)| {
        let (r, u) = ((r * 2.5).min(1.0), (u * 2.2).min(1.0));
        let k = r / (r + u).max(0.001);
        [(125.0 + 110.0 * k) as u8, (28.0 + 14.0 * k) as u8, (150.0 - 95.0 * k) as u8, (r.max(u) * 110.0) as u8]
    });
    upload(&live.stain, stain.collect());
}

/// A building taken (or about to be, `alpha` below 1) by a unit: walls and roof filled, bright outline.
pub fn held_block(cam: &Cam, g: &Game, building: usize, alpha: f32) {
    let b = &g.map.buildings[building];
    let [r, gr, bl] = HELD;
    let teal = |k: f32| Color::new(r as f32 / 255.0 * k, gr as f32 / 255.0 * k, bl as f32 / 255.0 * k, alpha);
    // Far out the walls are the strip under the roof, close up they run from the footprint to the lifted roof.
    let base = if cam.zoom < cam.close() { (b.height * 0.3).clamp(2.0, 12.0) * cam.zoom } else { 0.0 };
    let ends = |q: P| {
        let s = cam.to_screen(q);
        (s + vec2(0.0, base), lift(cam, s, b.height))
    };
    let mut walls = Batch::new(None);
    for (u, v) in Game::edges(&b.poly, true) {
        let ((a, at), (c, ct)) = (ends(u), ends(v));
        walls.quad([(a, Vec2::ZERO), (c, Vec2::ZERO), (ct, Vec2::ZERO), (at, Vec2::ZERO)], teal(0.6));
    }
    walls.flush();
    fill_building(cam, g, building, teal(1.0));
    for (u, v) in Game::edges(&b.poly, true) {
        let (a, c) = (ends(u).1, ends(v).1);
        draw_line(a.x, a.y, c.x, c.y, 1.5, Color::new(0.35, 0.95, 0.9, alpha));
    }
}

/// How far the zones (and the one being drawn) get each building that needs one: enclosed buildings light up,
/// partly enclosed ones keep their colour and show what sticks out in red. Returns those, with a place for a label.
pub fn enclosure(cam: &Cam, g: &Game, zones: &[&[P]]) -> Vec<(usize, P, usize)> {
    let held: Vec<usize> = g.units.iter().filter(|u| !u.dead).filter_map(|u| u.building).collect();
    let mut partly = Vec::new();
    for (i, s) in g.specials.iter().enumerate() {
        if s.destroyed || s.ability.roof() || s.ability == Ability::Explosive || g.fallen(s.building) {
            continue;
        }
        let building = &g.map.buildings[s.building];
        let pts = Game::outline(&building.poly);
        let inside = Game::covered(&pts, zones.iter().copied());
        let count = inside.iter().filter(|&&x| x).count();
        if count == 0 {
            continue;
        }
        let at = |k: usize| lift(cam, cam.to_screen(pts[k % pts.len()]), building.height);
        let all = Game::enclosed(count, pts.len());
        if all {
            // A roof with a gun on it keeps the gun's colour and only gets the edge.
            if !held.contains(&s.building) {
                let (r, gr, b) = s.ability.color();
                fill_building(cam, g, s.building, Color::from_rgba(r, gr, b, 255));
            }
        } else {
            partly.push((i, s.pos, Game::percent_out(count, pts.len())));
        }
        for k in 0..pts.len() {
            let out = !inside[k] || !inside[(k + 1) % pts.len()];
            if all || out {
                let (a, b) = (at(k), at(k + 1));
                draw_line(a.x, a.y, b.x, b.y, if all { 2.5 } else { 4.0 }, if all { WHITE } else { Color::new(1.0, 0.2, 0.15, 1.0) });
            }
        }
    }
    partly
}

/// The classes view: special buildings in their class colour, brighter once enclosed.
pub fn classes(cam: &Cam, g: &Game) {
    for s in &g.specials {
        let (r, gr, b) = if s.destroyed { (90, 90, 90) } else { s.ability.color() };
        let alpha = if s.active { 255 } else { 190 };
        if !g.fallen(s.building) {
            fill_building(cam, g, s.building, Color::from_rgba(r, gr, b, alpha));
        }
    }
}

/// Grey through light blue to dark blue: 0, 10, 30 and 100 m.
fn height_color(h: f32) -> Color {
    const STOPS: [(f32, [u8; 3]); 4] = [(0.0, [150, 150, 155]), (10.0, [160, 205, 245]), (30.0, [70, 125, 220]), (100.0, [15, 30, 110])];
    let i = STOPS.iter().position(|s| s.0 >= h).unwrap_or(3).max(1);
    let ((h0, a), (h1, b)) = (STOPS[i - 1], STOPS[i]);
    let t = ((h - h0) / (h1 - h0)).clamp(0.0, 1.0);
    let c: [u8; 3] = std::array::from_fn(|k| (a[k] as f32 + (b[k] as f32 - a[k] as f32) * t) as u8);
    Color::from_rgba(c[0], c[1], c[2], 255)
}

const UNKNOWN: Color = Color::new(0.72, 0.58, 0.4, 1.0);

/// Ground from low (dark green) over yellow to high (white), `t` in 0..1.
fn ground_color(t: f32) -> Color {
    const STOPS: [[f32; 3]; 4] = [[0.08, 0.28, 0.22], [0.35, 0.55, 0.25], [0.8, 0.65, 0.3], [0.97, 0.95, 0.9]];
    let x = t.clamp(0.0, 1.0) * 3.0;
    let i = (x as usize).min(2);
    let c: [f32; 3] = std::array::from_fn(|k| STOPS[i][k] + (STOPS[i + 1][k] - STOPS[i][k]) * (x - i as f32));
    Color::new(c[0], c[1], c[2], 1.0)
}

thread_local! {
    /// The elevation grid as a picture, for the map it was made from.
    static HILLS: RefCell<Option<(usize, Texture2D)>> = const { RefCell::new(None) };
}

/// Shade the whole map by ground elevation.
fn ground_shade(cam: &Cam, g: &Game, alpha: f32) {
    let e = &g.map.elev;
    if e.h.is_empty() {
        return;
    }
    HILLS.with(|c| {
        let mut slot = c.borrow_mut();
        let key = std::sync::Arc::as_ptr(&g.map) as usize;
        if slot.as_ref().map_or(true, |s| s.0 != key) {
            let (lo, hi) = bounds(&e.h);
            let bytes = e.h.iter().flat_map(|&h| -> [u8; 4] { ground_color((h - lo) / (hi - lo).max(1.0)).into() }).collect();
            let t = Texture2D::from_image(&Image { bytes, width: e.cols as u16, height: e.rows as u16 });
            t.set_filter(FilterMode::Linear);
            *slot = Some((key, t));
        }
        let (_, t) = slot.as_ref().unwrap();
        let o = cam.to_screen(p(0.0, 0.0));
        let size = vec2(g.map.w, g.map.h) * cam.zoom;
        draw_texture_ex(t, o.x, o.y, Color::new(1.0, 1.0, 1.0, alpha), DrawTextureParams { dest_size: Some(size), ..Default::default() });
    })
}

fn bounds(h: &[f32]) -> (f32, f32) {
    h.iter().fold((f32::MAX, f32::MIN), |m, &h| (m.0.min(h), m.1.max(h)))
}

/// View 1: buildings by height over faintly shaded hills. View 2: the ground itself.
fn elevation(cam: &Cam, g: &Game, view: u8) {
    ground_shade(cam, g, if view == 1 { 0.25 } else { 0.8 });
    if view == 1 {
        let (from, to) = (cam.to_world(vec2(0.0, 0.0)), cam.to_world(vec2(cam.screen.0, cam.screen.1)));
        for (i, b) in g.map.buildings.iter().enumerate() {
            let c = b.center;
            if c.x > from.x - 60.0 && c.x < to.x + 60.0 && c.y > from.y - 60.0 && c.y < to.y + 60.0 {
                fill_building(cam, g, i, if b.unknown { UNKNOWN } else { height_color(b.height) });
            }
        }
    }
}

pub fn legend(cam: &Cam, g: &Game, view: u8) {
    let items: Vec<(String, Color)> = if view == 1 {
        let stops = [0.0, 10.0, 30.0, 100.0].map(|h| (format!("{h:.0} m"), height_color(h)));
        stops.into_iter().chain([("unknown".to_string(), UNKNOWN)]).collect()
    } else {
        match Some(&g.map.elev.h).filter(|h| !h.is_empty()).map(|h| bounds(h)) {
            Some((lo, hi)) => (0..4).map(|i| (format!("{:.0} m", lo + (hi - lo) * i as f32 / 3.0), ground_color(i as f32 / 3.0))).collect(),
            None => vec![("no elevation data".to_string(), UNKNOWN)],
        }
    };
    let (x, y) = (cam.screen.0 * 0.5 - 200.0, TOP + 8.0);
    draw_rectangle(x, y, 400.0, 28.0, Color::new(0.04, 0.04, 0.07, 0.9));
    for (i, (label, color)) in items.into_iter().enumerate() {
        let x = x + 10.0 + i as f32 * 78.0;
        draw_rectangle(x, y + 8.0, 12.0, 12.0, color);
        draw_text(&label, x + 16.0, y + 19.0, 16.0, WHITE);
    }
}

/// What a gun sees: cell size in metres and runs (x, y, width).
pub type Seen = Rc<(f32, Vec<(f32, f32, f32)>)>;

thread_local! {
    static SEEN: RefCell<HashMap<[u32; 8], Seen>> = RefCell::new(HashMap::new());
}

/// What a direct-fire gun sees between `lo` and `hi` metres. Worked out once per placement.
pub fn seen(g: &Game, u: &Unit, lo: f32, hi: f32) -> Seen {
    // Aim in 2 degree steps, so dragging a cone does not redo it every frame.
    let aim = u.kind.cone().map_or(0.0, |_| (u.aim.to_degrees() / 2.0).round() * 2.0).to_radians();
    let key = [std::sync::Arc::as_ptr(&g.map) as usize as u32, g.stage as u32 | (g.ruins.len() as u32) << 8, u.pos.x.to_bits(), u.pos.y.to_bits(), lo.to_bits(), hi.to_bits(), aim.to_bits(), u.building.map_or(0, |b| b as u32 + 1)];
    if let Some(s) = SEEN.with(|c| c.borrow().get(&key).cloned()) {
        return s;
    }
    // shortcut: coarser cells for very long reaches, so the first look stays quick.
    let size = (hi / 150.0).max(RANGE_CELL);
    let first = |v: f32| ((v - hi).max(0.0) / size) as usize;
    let last = |v: f32, edge: f32| ((v + hi).min(edge) / size).ceil() as usize;
    let sight = g.sight(u.pos, u.building, hi);
    let mut runs: Vec<(f32, f32, f32)> = Vec::new();
    for y in first(u.pos.y)..last(u.pos.y, g.map.h) {
        for x in first(u.pos.x)..last(u.pos.x, g.map.w) {
            let q = p((x as f32 + 0.5) * size, (y as f32 + 0.5) * size);
            let d = q.dist(u.pos);
            let turned = ((q.y - u.pos.y).atan2(q.x - u.pos.x) - aim + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            if d < lo || d > hi || u.kind.cone().is_some_and(|c| turned.abs() > c) || !sight.sees(q) || u.kind == Kind::Railgun && !g.bolt_clear(u.pos, q, u.building) {
                continue;
            }
            let (x0, y0) = (x as f32 * size, y as f32 * size);
            match runs.last_mut() {
                Some(r) if r.1 == y0 && (r.0 + r.2 - x0).abs() < 0.1 => r.2 += size,
                _ => runs.push((x0, y0, size)),
            }
        }
    }
    let s = Rc::new((size, runs));
    SEEN.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 256 {
            c.clear();
        }
        c.insert(key, s.clone());
    });
    s
}

/// Paint what a direct-fire gun sees.
pub fn draw_seen(cam: &Cam, g: &Game, u: &Unit, lo: f32, hi: f32, color: Color) {
    let s = seen(g, u, lo, hi);
    for &(x, y, w) in &s.1 {
        let at = cam.to_screen(p(x, y));
        draw_rectangle(at.x, at.y, w * cam.zoom, s.0 * cam.zoom, color);
    }
}

/// Inside a populated, unbreached zone a unit reloads for free.
pub fn supplied(g: &Game, u: &Unit) -> bool {
    let zone = g.inside[g.cell(u.pos)] as usize;
    zone > 0 && !g.zones[zone - 1].breached && g.zones[zone - 1].people > 0
}

/// A battleship's blind spot (orange) and reach, Radio Towers included.
pub fn ship_range(cam: &Cam, g: &Game, at: P) {
    let s = g.tune.vehicles[VKind::Battleship as usize];
    circle(cam, at, s.min_range, 1.0, Color::new(1.0, 0.5, 0.3, 0.7));
    circle(cam, at, s.range * g.bonus(Ability::RadioTower, at, 0.5, 0.25), 1.5, Color::new(0.8, 0.9, 1.0, 0.85));
}

/// Range indicator of a unit (or of the ghost about to be placed).
pub fn range(cam: &Cam, g: &Game, u: &Unit) {
    let col = Color::new(0.8, 0.9, 1.0, 0.85);
    let (min, max) = g.reach(u).unwrap_or((0.0, 0.0));
    match u.kind {
        Kind::Garrison | Kind::Turret => {
            draw_seen(cam, g, u, min, max, Color::from_rgba(RANGE.0, RANGE.1, RANGE.2, 55));
            circle(cam, u.pos, max, 1.0, Color::from_rgba(RANGE.0, RANGE.1, RANGE.2, 120));
        }
        Kind::Sniper | Kind::Railgun => {
            let half = u.kind.cone().unwrap_or(0.0);
            let at = |a: f32, d: f32| p(u.pos.x + a.cos() * d, u.pos.y + a.sin() * d);
            draw_seen(cam, g, u, min, max, Color::new(0.75, 0.45, 1.0, 0.22));
            for side in [-half, half] {
                line(cam, at(u.aim + side, min), at(u.aim + side, max), 1.5, col);
            }
            for d in [min, max] {
                for i in 0..10 {
                    let a = |i: i32| u.aim - half + 2.0 * half * i as f32 / 10.0;
                    line(cam, at(a(i), d), at(a(i + 1), d), 1.5, col);
                }
            }
        }
        Kind::Mortar | Kind::Howitzer | Kind::Mlrs | Kind::FireMortar | Kind::GasMortar => {
            circle(cam, u.pos, min, 1.0, Color::new(1.0, 0.5, 0.3, 0.7));
            circle(cam, u.pos, max, 1.5, col);
        }
        Kind::Mine | Kind::ChemMine => circle(cam, u.pos, max.max(3.0), 1.0, col),
        Kind::C4 | Kind::Napalm => circle(cam, u.pos, g.tune.weapons[u.kind as usize].radius, 1.5, Color::new(1.0, 0.4, 0.6, 0.8)),
        Kind::Spikes | Kind::Oil => {}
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

/// Beyond the map: the city mirrored at its edge, darker and fading into the background.
fn surroundings(cam: &Cam, city: &Texture2D, o: Vec2, size: Vec2, strength: f32) {
    let end = o + size;
    if o.x >= 0.0 || o.y >= 0.0 || end.x <= cam.screen.0 || end.y <= cam.screen.1 {
        let wide = size.y * 0.16;
        // Per axis: the strip before the map, the map itself, the strip after it, as (from, to) in pixels.
        let strips = |o: f32, len: f32| [(o, o - wide), (o, o + len), (o + len, o + len + wide)];
        // Mirrored at both ends.
        let uv = |v: f32, o: f32, len: f32| { let t = ((v - o) / len).abs(); if t > 1.0 { 2.0 - t } else { t } };
        let mut mesh = Mesh { vertices: Vec::new(), indices: Vec::new(), texture: Some(city.clone()) };
        for (i, (x0, x1)) in strips(o.x, size.x).into_iter().enumerate() {
            for (j, (y0, y1)) in strips(o.y, size.y).into_iter().enumerate() {
                if (i, j) == (1, 1) {
                    continue;
                }
                let base = mesh.vertices.len() as u16;
                for (x, y, faded) in [(x0, y0, false), (x1, y0, i != 1), (x1, y1, true), (x0, y1, j != 1)] {
                    let color = Color::new(0.45, 0.45, 0.5, if faded { 0.0 } else { strength });
                    mesh.vertices.push(Vertex::new(x, y, 0.0, uv(x, o.x, size.x), uv(y, o.y, size.y), color));
                }
                // Split from the map's corner outwards, so the fade is even round the corners.
                mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|k| base + k));
            }
        }
        draw_mesh(&mesh);
    }
}

/// Everything that changes rarely: city, bodies, buildings, stain, zones, gun reach, glows, terrain view.
fn layer(cam: &Cam, g: &Game, city: &Texture2D, view: u8, show_ranges: bool, h: &Handles, held: &[usize], tinted: &HashMap<usize, [u8; 3]>, reveal: Option<&Reveal>) {
    let o = cam.to_screen(p(0.0, 0.0));
    let stretched = |t: &Texture2D, size: Vec2| draw_texture_ex(t, o.x, o.y, WHITE, DrawTextureParams { dest_size: Some(size), ..Default::default() });
    let size = vec2(city.width(), city.height()) / city_scale(&g.map) * cam.zoom;
    match reveal {
        Some(r) => {
            r.material.set_texture("Arrival", r.texture.clone());
            r.material.set_uniform("Span", vec2(g.map.w / (g.gw as f32 * CELL), g.map.h / (g.gh as f32 * CELL)));
            r.material.set_uniform("Grown", r.grown);
            r.material.set_uniform("Glow", r.glow);
            gl_use_material(&r.material);
        }
        None => gl_use_material(&h.opaque),
    }
    stretched(if cam.zoom < cam.close() { city } else { &h.bare }, size);
    gl_use_default_material();
    surroundings(cam, city, o, size, reveal.map_or(1.0, |r| r.grown));
    if cam.quality == 2 {
        stretched(&h.bodies, vec2(h.bodies.width(), h.bodies.height()) * body_scale(g.map.w, g.map.h) * cam.zoom);
    }
    if cam.zoom >= cam.close() {
        GFX.with(|c| {
            if let Some(gfx) = c.borrow().as_ref() {
                raised(cam, g, gfx, tinted);
            }
        });
    }
    if cam.zoom < cam.close() {
        for (&b, &[r, gr, bl]) in tinted {
            let shown = reveal.map_or(1.0, |r| r.shown(g.map.buildings[b].center));
            if !held.contains(&b) && shown > 0.0 && g.playable(g.cell(g.map.buildings[b].center)) {
                fill_building(cam, g, b, Color::from_rgba(r, gr, bl, (240.0 * shown) as u8));
            }
        }
    }
    for &b in held {
        held_block(cam, g, b, 1.0);
    }
    ruins(cam, g);

    // The grid is a whole number of cells, a little larger than the map.
    let heat_size = vec2(h.stain.width(), h.stain.height()) * heat_side(&g.map) * cam.zoom;
    if cam.quality > 0 {
        stretched(&h.stain, heat_size);
    }

    // Safe zones: pale cyan while they hold, dark red-purple once breached.
    let mut fill = Batch::new(None);
    for z in g.zones.iter().filter(|z| z.closed) {
        let color = if z.breached { Color::new(0.42, 0.04, 0.2, 0.45) } else { Color::new(0.3, 0.65, 1.0, 0.27) };
        for t in triangulate(&z.poly) {
            let [a, b, c] = t.map(|q| cam.to_screen(q));
            fill.tri(a, b, c, color);
        }
    }
    fill.flush();
    if show_ranges {
        if cam.quality > 0 {
            stretched(&h.range, vec2(h.range.width(), h.range.height()) * RANGE_CELL * cam.zoom);
        }
        let thin = Color::from_rgba(RANGE.0, RANGE.1, RANGE.2, 90);
        for u in g.units.iter().filter(|u| !u.dead) {
            let Some((lo, hi)) = g.reach(u) else { continue };
            if let Some(half) = u.kind.cone() {
                for side in [-half, half] {
                    let at = |d: f32| p(u.pos.x + (u.aim + side).cos() * d, u.pos.y + (u.aim + side).sin() * d);
                    line(cam, at(lo), at(hi), 1.0, thin);
                }
                continue;
            }
            // With many guns the circles are a tangle; the shading already shows the reach.
            if cam.quality > 0 && g.units.len() > 15 {
                continue;
            }
            circle(cam, u.pos, hi, 1.0, thin);
            if lo > 0.0 {
                circle(cam, u.pos, lo, 1.0, thin);
            }
        }
    }
    if view > 0 {
        elevation(cam, g, view);
    }
    // Additive light (high only): the horde, then the walls.
    if cam.quality < 2 {
        return;
    }
    gl_use_material(&h.add);
    // Fainter close up, where the dots speak for themselves.
    draw_texture_ex(&h.glow, o.x, o.y, Color::new(1.0, 1.0, 1.0, (2.5 / cam.zoom).clamp(0.4, 1.0)), DrawTextureParams { dest_size: Some(heat_size), ..Default::default() });
    let mut light = Batch::new(Some(&h.soft));
    let wide = (17.0 * cam.zoom).clamp(28.0, 60.0);
    for z in &g.zones {
        let outer = if z.breached { Color::new(0.8, 0.1, 0.25, 0.4) } else { Color::new(0.05, 0.35, 1.0, 0.95) };
        for (a, b) in Game::edges(&z.poly, z.closed) {
            let (a, b) = (cam.to_screen(a), cam.to_screen(b));
            light.line(a, b, wide, outer);
            light.line(a, b, wide * 0.4, outer);
            for end in [a, b] {
                light.dot(end, wide, Color::new(outer.r, outer.g, outer.b, 0.25));
            }
        }
    }
    light.flush();
    gl_use_default_material();
}

/// Texture handles, so the `GFX` borrow ends before drawing (`fill_building` borrows it too).
struct Handles {
    bare: Texture2D,
    dot: Texture2D,
    soft: Texture2D,
    add: Material,
    opaque: Material,
    glow: Texture2D,
    stain: Texture2D,
    range: Texture2D,
    bodies: Texture2D,
}

/// Changes whenever the cached layer must be drawn again (battle history aside).
fn layer_key(cam: &Cam, g: &Game, view: u8, show_ranges: bool, range_key: &[[f32; 4]]) -> u64 {
    let mut h = DefaultHasher::new();
    let floats = [cam.center.x, cam.center.y, cam.zoom, cam.screen.0, cam.screen.1];
    (floats.map(f32::to_bits), cam.quality, view, show_ranges, g.stage, g.ruins.len()).hash(&mut h);
    for u in &g.units {
        (u.building, u.dead, cone_aim(u).to_bits(), u.pos.x.to_bits(), u.level).hash(&mut h);
    }
    for s in &g.specials {
        (s.ability.color(), s.destroyed).hash(&mut h);
    }
    for z in &g.zones {
        (z.closed, z.breached, z.poly.len()).hash(&mut h);
        z.poly.iter().for_each(|q| (q.x.to_bits(), q.y.to_bits()).hash(&mut h));
    }
    range_key.iter().for_each(|r| r.map(f32::to_bits).hash(&mut h));
    h.finish()
}

pub fn world(cam: &Cam, g: &Game, fleet: &Fleet, city: &Texture2D, view: u8, show_ranges: bool, walls: &[(usize, f32, bool)], trail: &Trail, effects: &[Effect], time: f32, reveal: Option<&Reveal>) {
    // Special buildings keep their class colour; buildings a unit sits in are dark teal.
    let held: Vec<usize> = g.units.iter().filter(|u| !u.dead).filter_map(|u| u.building).collect();
    let mut tinted: HashMap<usize, [u8; 3]> = g.units.iter().filter(|u| !u.dead).filter_map(|u| Some((u.building?, HELD))).collect();
    for s in &g.specials {
        if g.fallen(s.building) {
            continue;
        }
        let (r, gr, b) = if s.destroyed { (90, 90, 90) } else { s.ability.color() };
        // Muted, so a whole station does not outshine the battle.
        tinted.entry(s.building).or_insert([r, gr, b].map(|x| (x as f32 * 0.66) as u8));
    }

    let Some((h, key)) = GFX.with(|c| {
        let mut slot = c.borrow_mut();
        let gfx = slot.as_mut()?;
        history(g, &mut gfx.live, walls, cam.quality);
        ranges(g, &mut gfx.live);
        let h = Handles {
            bare: gfx.bare.clone(),
            dot: gfx.dot.clone(),
            soft: gfx.soft.clone(),
            add: gfx.add.clone(),
            opaque: gfx.opaque.clone(),
            glow: gfx.live.glow.clone(),
            stain: gfx.live.stain.clone(),
            range: gfx.live.range.clone(),
            bodies: gfx.live.bodies.clone(),
        };
        Some((h, layer_key(cam, g, view, show_ranges, &gfx.live.range_key)))
    }) else {
        return;
    };
    let Handles { dot: dot_tex, soft, add, .. } = &h;

    // A moving view is drawn straight to the screen; once it holds still, into the cache and blitted after.
    let at = GFX.with(|c| c.borrow().as_ref().map_or(0.0, |gfx| gfx.live.at));
    let now = get_time();
    // Seconds between redraws for bodies, stain and horde glow.
    let every = [1.0, 0.5, 0.25][cam.quality as usize];
    let (rt, stale) = GFX.with(|c| {
        if reveal.is_some() {
            return (None, true);
        }
        let mut slot = c.borrow_mut();
        let Some(gfx) = slot.as_mut() else { return (None, true) };
        let size = (cam.screen.0.max(1.0) as u32, cam.screen.1.max(1.0) as u32);
        match &mut gfx.cache {
            Some(k) if k.key == key => {
                let stale = k.drawn.map_or(true, |(t, when)| t != at && now - when >= every);
                if stale {
                    k.drawn = Some((at, now));
                }
                (Some(k.rt.clone()), stale)
            }
            old => {
                let rt = match old.take() {
                    Some(k) if (k.rt.texture.width() as u32, k.rt.texture.height() as u32) == size => k.rt,
                    _ => render_target(size.0, size.1),
                };
                *old = Some(Cache { rt, key, drawn: None });
                (None, true)
            }
        }
    });
    let ground = || layer(cam, g, city, view, show_ranges, &h, &held, &tinted, reveal);
    match rt {
        None => ground(),
        Some(rt) => {
            if stale {
                let mut into = Camera2D::from_display_rect(Rect::new(0.0, 0.0, cam.screen.0, cam.screen.1));
                into.render_target = Some(rt.clone());
                set_camera(&into);
                clear_background(BACKGROUND);
                ground();
                set_default_camera();
            }
            gl_use_material(&h.opaque);
            draw_texture_ex(&rt.texture, 0.0, 0.0, WHITE, DrawTextureParams { dest_size: Some(vec2(cam.screen.0, cam.screen.1)), flip_y: true, ..Default::default() });
            gl_use_default_material();
        }
    }

    for o in &g.goals {
        goal(cam, o.order, o.from, o.to, o.radius);
    }

    // Where the wall fell it burns red-orange.
    gl_use_material(add);
    let mut light = Batch::new(Some(soft));
    for &(c, ..) in walls {
        if g.wall_hp[c] <= 0.0 {
            light.dot(cam.to_screen(g.center(c)), (11.0 * cam.zoom).max(16.0), Color::new(1.0, 0.35, 0.08, 0.3));
        }
    }
    light.flush();
    gl_use_default_material();

    for z in &g.zones {
        let core = if z.breached { Color::new(1.0, 0.42, 0.45, 0.75) } else { Color::new(0.85, 1.0, 1.0, 1.0) };
        for (a, b) in Game::edges(&z.poly, z.closed) {
            let wide = (1.6 * cam.zoom).max(5.0);
            line(cam, a, b, wide, core);
            // A dark seam down the middle makes it a double line.
            line(cam, a, b, (wide * 0.3).max(1.5), if z.breached { Color::new(0.45, 0.05, 0.15, 0.9) } else { Color::new(0.1, 0.4, 0.85, 0.95) });
        }
    }
    // Damaged cells shade from yellow to red; one health bar per damaged stretch, showing its weakest cell.
    let mut bars: Vec<(P, f32)> = Vec::new();
    for &(c, full, _) in walls {
        let left = (g.wall_hp[c] / full).clamp(0.0, 1.0);
        if left >= 0.995 {
            continue;
        }
        let q = g.center(c);
        if left <= 0.0 {
            dot(cam, q, CELL, 2.5, Color::new(1.0, 0.45, 0.15, 0.9));
            continue;
        }
        dot(cam, q, CELL * 1.2, 3.5, health_color(left));
        match bars.iter_mut().find(|b| b.0.dist(q) < 25.0) {
            Some(b) => b.1 = b.1.min(left),
            None => bars.push((q, left)),
        }
    }
    for i in 0..g.gates.len() {
        gate(cam, g, i);
    }

    let mut dots = Batch::new(Some(dot_tex));
    // Far out, tens of thousands of dots land on top of each other: one of a colour per spot is enough.
    let step = (1.3 * cam.zoom).max(3.0) * 0.4;
    let wide = (cam.screen.0 / step) as usize + 1;
    let mut taken = vec![0u32; wide * ((cam.screen.1 / step) as usize + 1)];
    let mut put = |q: P, metres: f32, min_px: f32, color: Color| {
        let s = cam.to_screen(q);
        let d = (metres * cam.zoom).max(min_px);
        if cam.sees(s, d) {
            let key = u32::from_le_bytes(color.into());
            if let Some(spot) = taken.get_mut((s.y.max(0.0) / step) as usize * wide + ((s.x.max(0.0) / step) as usize).min(wide - 1)) {
                if std::mem::replace(spot, key) == key {
                    return;
                }
            }
            dots.dot(s, d, color);
        }
    };
    // Before the battle people stroll on screen only, so plans, prices and places do not change.
    let planning = g.phase == crate::sim::Phase::Planning;
    let clock = macroquad::time::get_time() as f32;
    // Far out people shrink, or a crowd is one white blot; zombies do not.
    let crowd = (cam.zoom / 0.55).clamp(0.65, 1.0);
    for (i, c) in g.civs.iter().enumerate() {
        let mut q = trail.at(&trail.civs, i, c.pos);
        if planning {
            let turn = i as f32 * 2.4 + clock * (0.3 + 0.25 * (i % 5) as f32 / 4.0);
            q.x += 3.0 * turn.cos();
            q.y += 3.0 * (turn * 0.7).sin();
        }
        // New streets fill with people a moment after the edge has passed.
        let size = reveal.map_or(1.0, |r| r.shown(c.pos));
        if size > 0.0 {
            put(q, 1.3 * size, 3.0 * size * crowd, WHITE);
        }
    }
    for (i, z) in g.zombies.iter().enumerate() {
        let (color, size) = match z.kind {
            Mutant::Plain => (Color::from_rgba(108, 255, 150, 255), 1.0),
            Mutant::Explosive => (Color::from_rgba(190, 100, 255, 255), 1.3),
            Mutant::Shielded => (Color::from_rgba(255, 220, 40, 255), 1.3),
            Mutant::Swimmer => (Color::from_rgba(255, 70, 170, 255), 1.3),
            Mutant::Giant => (Color::from_rgba(255, 60, 40, 255), 3.0),
            Mutant::Runner => (Color::from_rgba(255, 150, 40, 255), 1.1),
            Mutant::Screamer => (Color::from_rgba(255, 255, 255, 255), 2.0),
        };
        put(trail.at(&trail.zombies, i, z.pos), 1.7 * size, 3.4 * size, color);
    }
    for &(due, q) in &g.rising {
        if due - g.time <= g.tune.turn_delay {
            dot(cam, q, 2.2, 3.0, Color::new(0.75, 0.35, 0.8, 1.0));
        }
    }
    for (i, of) in g.officers.iter().enumerate() {
        put(trail.at(&trail.officers, i, of.pos), 2.2, 4.0, Color::new(0.35, 0.6, 1.0, 1.0));
    }
    dots.flush();

    fleet.draw(cam, &guns(cam, g));
    for u in g.units.iter().filter(|u| !u.dead) {
        let top = unit_screen(cam, g, u);
        if gun_model(u.kind).is_none() && !(u.kind == Kind::Garrison && u.building.is_some()) {
            unit_icon(cam, u.kind, u.pos, 1.0);
        }
        if cam.zoom >= cam.close() && u.kind.on_roof() && u.kind != Kind::Turret {
            // A green pip while the zone supplies it, else the reloads left.
            let at = top + vec2(unit_size(cam) * 0.5, -unit_size(cam) * 0.5);
            if supplied(g, u) {
                draw_circle(at.x, at.y, 4.0, BLACK);
                draw_circle(at.x, at.y, 3.0, GREEN);
            } else {
                let n = u.reloads.to_string();
                draw_rectangle(at.x - 2.0, at.y - 9.0, 8.0 * n.len() as f32 + 4.0, 14.0, Color::new(0.0, 0.0, 0.0, 0.85));
                draw_text(&n, at.x, at.y + 2.0, 16.0, if u.reloads > 2 { WHITE } else { ORANGE });
            }
        }
        if u.fuse.is_some() {
            circle(cam, u.pos, 6.0, 2.0, RED);
        }
    }
    for (q, left) in bars {
        let s = cam.to_screen(q) - vec2(14.0, 12.0);
        draw_rectangle(s.x - 1.0, s.y - 1.0, 30.0, 6.0, Color::new(0.0, 0.0, 0.0, 0.8));
        draw_rectangle(s.x, s.y, 28.0 * left, 4.0, health_color(left));
    }
    // Breaches, and walls or gates about to give.
    for q in g.alerts(walls.iter().map(|w| w.0)) {
        circle(cam, q, 11.0f32.max(12.0 / cam.zoom), 2.0, Color::new(1.0, 0.2, 0.2, 0.95));
    }

    // Shots leave from where the gun is drawn, not from the ground under its roof.
    let muzzle = |q: P| {
        let gun = g.units.iter().find(|u| u.building.is_some() && u.pos.x == q.x && u.pos.y == q.y);
        gun.map_or_else(|| cam.to_screen(q), |u| unit_screen(cam, g, u))
    };
    // Short bright tracers, impact flashes and blasts.
    gl_use_material(add);
    let mut light = Batch::new(Some(soft));
    for e in effects {
        match e.fx {
            Fx::Shot(a, b) => {
                let (a, b) = (muzzle(a), cam.to_screen(b));
                let len = a.distance(b).max(1.0);
                let dir = (b - a) / len;
                // A short slug flying from the muzzle to the target over the effect's life.
                let t = (1.0 - e.ttl / 0.08).clamp(0.0, 1.0);
                let head = len * (0.2 + 0.8 * t);
                let tail = (head - (5.0 * cam.zoom).clamp(9.0, 34.0)).max(0.0);
                light.line(a + dir * tail, a + dir * head, 7.0, Color::new(1.0, 0.7, 0.25, 0.9));
                light.line(a + dir * (tail + head) * 0.5, a + dir * head, 4.0, WHITE);
                if t < 0.4 {
                    light.dot(a, (4.0 * cam.zoom).clamp(12.0, 40.0), Color::new(1.0, 0.85, 0.45, 1.0));
                } else {
                    let spark = (3.0 * cam.zoom).clamp(8.0, 28.0);
                    light.dot(b, spark, Color::new(1.0, 0.95, 0.8, 1.0));
                    for side in [-1.0, 1.0] {
                        let fly = (vec2(-dir.y, dir.x) * side - dir).normalize_or_zero();
                        light.line(b, b + fly * spark, 3.0, Color::new(1.0, 0.8, 0.3, 0.9));
                    }
                }
            }
            Fx::Launch(_) => {}
            Fx::Boom(at, r) => {
                let k = (e.ttl / 0.4).clamp(0.0, 1.0);
                light.dot(cam.to_screen(at), r * (4.0 - 1.5 * k) * cam.zoom, Color::new(1.0, 0.5, 0.15, k));
                light.dot(cam.to_screen(at), r * 1.6 * cam.zoom, Color::new(1.0, 0.9, 0.6, k * k));
            }
        }
    }
    light.flush();
    gl_use_default_material();
    for e in effects {
        if let Fx::Boom(at, r) = e.fx {
            circle(cam, at, r * (1.4 - e.ttl), 1.5, Color::new(1.0, 0.9, 0.5, (e.ttl / 0.4).clamp(0.0, 1.0)));
        }
    }
    // Mosh pits: a glowing ring that fills as the mutation nears.
    for pit in g.pits.iter().filter(|_| g.phase == Phase::Battle) {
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
    // Lingering fire, gas and cure clouds.
    let fire = |h: &&Hazard| matches!(h.effect, Cloud::Fire(..));
    for h in &g.hazards {
        let col = match h.effect {
            Cloud::Fire(..) => {
                // A bomb's many fires pile up: each of those is drawn far thinner, and without an edge.
                let crowded = g.hazards.iter().filter(fire).any(|o| o.at != h.at && o.at.dist(h.at) < h.radius + o.radius);
                flames(cam, h.at, h.radius, time as f32, crowded);
                continue;
            }
            Cloud::Gas(_) => Color::new(0.55, 0.9, 0.3, 0.2),
            Cloud::Cure(_) => Color::new(0.85, 0.85, 0.8, 0.35),
            Cloud::Damage => continue,
        };
        disc(cam, h.at, h.radius, col);
    }
    // A bomb card's many landing marks make one solid red blot: one circle for the whole strike instead.
    let mut strikes: Vec<(P, Vec<P>)> = Vec::new();
    for b in &g.blasts {
        if b.delay > 0.0 && matches!(b.by, By::Tally(7 | 8)) {
            match strikes.iter_mut().find(|s| s.0.dist(b.at) <= 2.0 * CLUSTER_RADIUS) {
                Some(s) => s.1.push(b.at),
                None => strikes.push((b.at, vec![b.at])),
            }
            continue;
        }
        let flight = b.from.or_else(|| g.shell_origin(b).map(|o| (o, o.dist(b.at) / g.tune.mortar_shell_speed.max(1.0))));
        let Some((from, total)) = flight.filter(|_| b.delay > 0.0) else {
            danger(cam, b.at, b.radius);
            continue;
        };
        // A shell in flight: a faint landing mark, and the round on a low arc.
        circle(cam, b.at, b.radius, 1.0, Color::new(1.0, 0.35, 0.3, 0.45));
        disc(cam, b.at, b.radius, Color::new(1.0, 0.2, 0.15, 0.07));
        let dist = from.dist(b.at);
        let raise = muzzle(from) - cam.to_screen(from);
        let at = |t: f32| raise * (1.0 - t) + cam.to_screen(p(from.x + (b.at.x - from.x) * t, from.y + (b.at.y - from.y) * t)) - vec2(0.0, 4.0 * t * (1.0 - t) * (dist * 0.15).min(45.0) * cam.zoom);
        let t = (1.0 - b.delay / total.max(0.01)).clamp(0.0, 1.0);
        let (head, tail) = (at(t), at((t - 0.05).max(0.0)));
        draw_line(tail.x, tail.y, head.x, head.y, 2.0, Color::new(1.0, 0.8, 0.5, 0.7));
        draw_circle(head.x, head.y, (1.2 * cam.zoom).clamp(2.5, 7.0), WHITE);
    }
    for (_, at) in &strikes {
        let n = at.len() as f32;
        let (x, y) = at.iter().fold((0.0, 0.0), |a, q| (a.0 + q.x / n, a.1 + q.y / n));
        danger(cam, p(x, y), CLUSTER_RADIUS);
    }
    // Outbreak places are secret until the battle starts, unless the control panel says otherwise.
    if (g.phase == Phase::Planning && g.tune.show_outbreaks == 1) || (g.phase == Phase::Battle && g.time < 6.0) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slanted_zone_is_filled_exactly() {
        // A zone with angled edges and a dent: the triangles drawn cover its area, no more.
        let poly = vec![p(40.0, 200.0), p(131.0, 37.0), p(260.0, 111.0), p(150.0, 190.0), p(233.0, 287.0), p(97.0, 341.0)];
        let filled: f32 = triangulate(&poly).iter().map(|t| crate::map::area(t)).sum();
        assert!((filled - crate::map::area(&poly)).abs() < 1.0);
    }

    #[test]
    fn city_limits_start_at_the_old_stage_and_reach_the_new_one_last() {
        let mut map = Map::parse("zmap 1\nname T\nsize 600 600\nB 20 100 100 130 100 130 130 100 130\n").unwrap();
        let square = |a: f32, b: f32| vec![p(a, a), p(b, a), p(b, b), p(a, b)];
        map.stages = vec![square(90.0, 210.0), square(30.0, 450.0)];
        let mut old = Game::new(map, 0, 1);
        old.phase = Phase::Won;
        let new = old.next_stage().unwrap();
        let grown = arrival(Some(&old), &new);
        let at = |x: f32| grown[new.cell(p(x, 150.0))];
        assert!(at(150.0) < 1e-3, "the old stage is there from the start");
        assert!(at(222.0) > 0.0 && at(222.0) < at(330.0) && at(330.0) < at(440.0), "outward: {} {} {}", at(222.0), at(330.0), at(440.0));
        // The near side and the far side get there together.
        assert!(at(39.0) > 0.7 && at(440.0) > 0.7);
        let first = arrival(None, &old);
        assert!(first[old.cell(p(150.0, 150.0))] < 0.2 && first[old.cell(p(198.0, 150.0))] > 0.7);
    }

    #[test]
    fn guns_turning_to_shoot_keep_the_cached_layer() {
        let map = Map::parse("zmap 1\nname T\nsize 600 600\nB 20 100 100 130 100 130 130 100 130\n").unwrap();
        let cam = Cam { center: p(115.0, 115.0), zoom: 2.0, screen: (1600.0, 900.0), quality: 2 };
        for (kind, same) in [(Kind::Turret, true), (Kind::Sniper, false)] {
            let mut g = Game::new(map.clone(), 0, 1);
            g.cash = 10_000;
            g.place(kind, p(115.0, 115.0)).unwrap();
            let before = layer_key(&cam, &g, 0, false, &[]);
            g.units[0].aim += 1.0;
            assert_eq!(layer_key(&cam, &g, 0, false, &[]) == before, same, "{kind:?}");
        }
    }

    #[test]
    fn concave_roof_triangles_cover_the_footprint() {
        // An L shape, both windings.
        let mut poly = vec![p(0.0, 0.0), p(4.0, 0.0), p(4.0, 1.0), p(1.0, 1.0), p(1.0, 3.0), p(0.0, 3.0)];
        for _ in 0..2 {
            let area: f32 = triangulate(&poly).iter().map(|t| crate::map::area(t)).sum();
            assert!((area - 6.0).abs() < 1e-3, "{area}");
            poly.reverse();
        }
    }

    #[test]
    fn the_removed_are_found() {
        let at = |x: f32| p(x * 10.0, 0.0);
        let was = [at(1.0), at(2.0), at(3.0), at(4.0)];
        // The second died, the others stepped a little, one newcomer.
        let now = [p(10.5, 0.0), p(30.5, 0.0), p(40.5, 0.0), at(9.0)];
        let dead = gone(&was, &now);
        assert!(dead.len() == 1 && dead[0].dist(at(2.0)) < 0.1);
    }
}

#[cfg(test)]
mod roof_tests {
    use super::*;

    #[test]
    fn a_courtyard_with_a_closed_slit_stays_open() {
        let yard = [(0.0, 0.0), (30.0, 0.0), (30.0, 30.0), (0.0, 30.0), (0.0, 0.0), (10.0, 10.0), (10.0, 20.0), (20.0, 20.0), (20.0, 10.0), (10.0, 10.0)];
        let poly: Vec<P> = yard.iter().map(|&(x, y)| p(x, y)).collect();
        for t in [triangulate(&poly), slabs(&poly)] {
            let got: f32 = t.iter().map(|t| crate::map::area(t)).sum();
            assert!((got - 800.0).abs() < 1.0, "{got}");
        }
    }
}
