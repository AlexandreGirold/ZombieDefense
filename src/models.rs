//! Low-poly vehicles and roof weapons, flat colours only. x is forward, y is right, z is up, in metres.
//!
//! No depth buffer: every part is convex and listed bottom to top, so skipping faces that look away is enough.
//! Everything goes into one untextured mesh, so a whole fleet can share the draw call the dots already use.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use crate::map::P;
use crate::view::Cam;
use macroquad::prelude::*;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Model {
    Helicopter,
    Medivac,
    Gunship,
    Tank,
    Apc,
    Bulldozer,
    Bus,
    Battleship,
    Turret,
    Mortar,
    Howitzer,
    Mlrs,
    Garrison,
    Sniper,
    Railgun,
    FireMortar,
    GasMortar,
    /// Brings the paratroopers.
    Transport,
    /// A paratrooper's canopy; lower `alt` to 0 as it comes down.
    Parachute,
}

impl Model {
    pub const ALL: [Model; 19] = [
        Model::Helicopter,
        Model::Medivac,
        Model::Gunship,
        Model::Tank,
        Model::Apc,
        Model::Bulldozer,
        Model::Bus,
        Model::Battleship,
        Model::Turret,
        Model::Mortar,
        Model::Howitzer,
        Model::Mlrs,
        Model::Garrison,
        Model::Sniper,
        Model::Railgun,
        Model::FireMortar,
        Model::GasMortar,
        Model::Transport,
        Model::Parachute,
    ];

    fn on_roof(self) -> bool {
        use Model::*;
        matches!(self, Turret | Mortar | Howitzer | Mlrs | Garrison | Sniper | Railgun | FireMortar | GasMortar)
    }
}

/// One copy to draw. Angles are radians on the map, 0 = east, growing clockwise on screen.
#[derive(Clone, Copy)]
pub struct Pose {
    pub at: P,
    pub heading: f32,
    /// Metres above the ground: flying height, or the roof a gun stands on.
    pub alt: f32,
    /// Where turrets point; `None` leaves them at rest.
    pub aim: Option<f32>,
    /// Rotor angle; feed it the time.
    pub spin: f32,
}

/// What turns a part.
#[derive(Clone, Copy)]
enum Turn {
    Fixed,
    /// Rotor, with its direction.
    Spin(f32),
    /// Turret, with its angle at rest.
    Aim(f32),
}

struct Face {
    first: usize,
    n: usize,
    joint: usize,
    normal: Vec3,
    color: [u8; 4],
}

struct Shape {
    verts: Vec<Vec3>,
    faces: Vec<Face>,
    joints: Vec<(Vec2, Turn)>,
    /// Outlines that darken the ground, with their opacity.
    shadows: Vec<(Vec<Vec3>, f32)>,
    /// Bounding length in metres, and the fewest pixels it may cover when zoomed out.
    len: f32,
    min_px: f32,
}

type C = [u8; 4];
const fn rgb(r: u8, g: u8, b: u8) -> C {
    [r, g, b, 255]
}
const GLASS: C = rgb(120, 220, 245);
const DARK: C = rgb(48, 52, 66);
const STEEL: C = rgb(168, 180, 196);
const NAVY: C = rgb(70, 112, 190);
const NAVY_LIGHT: C = rgb(104, 148, 222);
const WHITE_PAINT: C = rgb(236, 240, 246);
const ORANGE: C = rgb(255, 150, 50);
const YELLOW_PAINT: C = rgb(250, 196, 40);
const BLADE: C = rgb(222, 230, 240);
const BLUR: C = [205, 225, 250, 48];

/// Outline from its right-hand half, front to back.
fn sym(half: &[(f32, f32)]) -> Vec<Vec2> {
    half.iter().map(|&(x, y)| vec2(x, y)).chain(half.iter().rev().map(|&(x, y)| vec2(x, -y))).collect()
}

fn rect(x0: f32, x1: f32, y0: f32, y1: f32) -> Vec<Vec2> {
    vec![vec2(x0, y0), vec2(x1, y0), vec2(x1, y1), vec2(x0, y1)]
}

fn ring(sides: usize, r: f32) -> Vec<Vec2> {
    (0..sides).map(|i| Vec2::from_angle((i as f32 + 0.5) / sides as f32 * TAU) * r).collect()
}

impl Shape {
    fn new(len: f32, min_px: f32) -> Shape {
        Shape { verts: Vec::new(), faces: Vec::new(), joints: vec![(Vec2::ZERO, Turn::Fixed)], shadows: Vec::new(), len, min_px }
    }

    /// Moves the middle `x` to the origin and scales the plan.
    fn fit(&mut self, x: f32, scale: Vec2) {
        for f in &self.faces {
            // Vertices of turning parts are relative to their pivot, which moves instead.
            let shift = if f.joint == 0 { x } else { 0.0 };
            for v in &mut self.verts[f.first..f.first + f.n] {
                (v.x, v.y) = ((v.x - shift) * scale.x, v.y * scale.y);
            }
        }
        for (j, (pivot, _)) in self.joints.iter_mut().enumerate() {
            if j > 0 {
                *pivot = vec2((pivot.x - x) * scale.x, pivot.y * scale.y);
            }
        }
        for (outline, _) in &mut self.shadows {
            outline.iter_mut().for_each(|v| (v.x, v.y) = ((v.x - x) * scale.x, v.y * scale.y));
        }
    }

    /// The parts that follow turn around this point; their coordinates are relative to it.
    fn joint(&mut self, x: f32, y: f32, turn: Turn) {
        self.joints.push((vec2(x, y), turn));
    }

    fn face(&mut self, pts: &[Vec3], color: C) {
        let normal = (pts[1] - pts[0]).cross(pts[2] - pts[0]).normalize();
        self.faces.push(Face { first: self.verts.len(), n: pts.len(), joint: self.joints.len() - 1, normal, color });
        self.verts.extend_from_slice(pts);
    }

    /// Side walls between two rings plus the lid. There is no underside: nobody sees it.
    fn hull(&mut self, low: &[Vec3], high: &[Vec3], side: C, top: Option<C>) {
        // Counted clockwise on screen, whichever way the outline was written.
        let area: f32 = (0..low.len()).map(|i| low[i].truncate().perp_dot(low[(i + 1) % low.len()].truncate())).sum();
        let (mut low, mut high) = (low.to_vec(), high.to_vec());
        if area < 0.0 {
            low.reverse();
            high.reverse();
        }
        for i in 0..low.len() {
            let j = (i + 1) % low.len();
            self.face(&[low[i], low[j], high[j], high[i]], side);
        }
        if let Some(c) = top {
            self.face(&high, c);
        }
    }

    /// Upright block whose top is the outline scaled around `cx` by `taper`.
    fn block(&mut self, outline: &[Vec2], z: (f32, f32), taper: (f32, f32), cx: f32, side: C, top: Option<C>) {
        let low: Vec<Vec3> = outline.iter().map(|q| q.extend(z.0)).collect();
        let high: Vec<Vec3> = outline.iter().map(|q| vec3(cx + (q.x - cx) * taper.0, q.y * taper.1, z.1)).collect();
        self.hull(&low, &high, side, top);
    }

    /// Plain box.
    fn cuboid(&mut self, x: (f32, f32), y: (f32, f32), z: (f32, f32), color: C) {
        let o = rect(x.0, x.1, y.0, y.1);
        let up = |z: f32| o.iter().map(|q| q.extend(z)).collect::<Vec<_>>();
        self.hull(&up(z.0), &up(z.1), color, Some(color));
    }

    /// The same box on both sides.
    fn pair(&mut self, x: (f32, f32), y: (f32, f32), z: (f32, f32), color: C) {
        self.cuboid(x, (-y.1, -y.0), z, color);
        self.cuboid(x, y, z, color);
    }

    /// Square bar from `a` to `b` (forward of `a`, any slope), half as thick as `half` at each end.
    fn bar(&mut self, a: Vec3, b: Vec3, half: (f32, f32), color: C) {
        let d = (b - a).normalize();
        let side = vec3(-d.y, d.x, 0.0).normalize();
        let up = d.cross(side);
        let lid = |s: f32| [a - side * half.0 + up * half.0 * s, b - side * half.1 + up * half.1 * s, b + side * half.1 + up * half.1 * s, a + side * half.0 + up * half.0 * s];
        self.hull(&lid(-1.0), &lid(1.0), color, Some(color));
    }

    /// Paint on a horizontal surface.
    fn paint(&mut self, outline: &[Vec2], z: f32, color: C) {
        let mut pts: Vec<Vec3> = outline.iter().map(|q| q.extend(z)).collect();
        if (pts[1] - pts[0]).cross(pts[2] - pts[0]).z < 0.0 {
            pts.reverse();
        }
        self.face(&pts, color);
    }

    fn shadow(&mut self, outline: &[Vec2], z: f32, alpha: f32) {
        self.shadows.push((outline.iter().map(|q| q.extend(z)).collect(), alpha));
    }

    /// Two crossed blades and the faint disc they sweep.
    fn rotor(&mut self, x: f32, y: f32, z: f32, r: f32, dir: f32) {
        self.joint(x, y, Turn::Spin(dir));
        self.paint(&ring(8, r), z, BLUR);
        let w = r * 0.045;
        self.paint(&rect(-r, r, -w, w), z, BLADE);
        self.paint(&rect(-w, w, -r, r), z, BLADE);
        self.shadow(&ring(8, r).iter().map(|q| *q + vec2(x, y)).collect::<Vec<_>>(), z, 0.10);
    }

    fn build(model: Model) -> Shape {
        match model {
            Model::Helicopter => {
                let mut s = Shape::new(16.0, 44.0);
                s.pair((-2.6, 3.0), (1.9, 2.2), (0.0, 0.3), DARK);
                s.bar(vec3(-9.4, 0.0, 2.3), vec3(-2.0, 0.0, 2.0), (0.38, 0.9), NAVY);
                s.cuboid((-8.6, -7.4), (-2.0, 2.0), (2.3, 2.5), NAVY_LIGHT);
                s.cuboid((-9.9, -8.7), (-0.16, 0.16), (2.3, 4.2), ORANGE);
                s.cuboid((-0.9, 0.7), (-3.4, 3.4), (1.4, 1.7), NAVY);
                s.pair((-1.4, 1.6), (2.8, 3.5), (1.0, 1.6), DARK);
                let body = sym(&[(5.2, 0.8), (3.4, 1.9), (-1.8, 1.9), (-3.4, 0.8)]);
                s.block(&body, (0.7, 3.0), (0.78, 0.74), -0.4, NAVY, Some(NAVY_LIGHT));
                s.block(&sym(&[(4.9, 0.6), (3.3, 1.6), (0.9, 1.6)]), (1.8, 3.1), (0.6, 0.72), 1.0, GLASS, Some(GLASS));
                s.block(&rect(-2.6, 0.7, -0.6, 0.6), (3.0, 3.8), (0.8, 0.7), -0.4, DARK, Some(DARK));
                s.shadow(&body, 1.8, 0.45);
                s.shadow(&rect(-9.6, -3.4, -0.5, 0.5), 2.2, 0.45);
                s.rotor(0.0, 0.0, 4.2, 6.6, 1.0);
                s
            }
            Model::Medivac => {
                let mut s = Shape::new(24.0, 52.0);
                let body = sym(&[(8.6, 1.0), (7.0, 2.0), (-7.6, 2.0), (-8.6, 1.4)]);
                s.pair((-6.5, 3.5), (1.9, 2.7), (0.6, 1.8), ORANGE);
                s.block(&body, (0.6, 3.6), (0.95, 0.8), 0.0, WHITE_PAINT, Some(WHITE_PAINT));
                s.block(&sym(&[(8.4, 0.9), (7.0, 1.8), (5.8, 1.8)]), (2.0, 3.7), (0.7, 0.75), 5.8, GLASS, Some(GLASS));
                // Green, not red: the red cross emblem is protected by law.
                s.paint(&rect(-2.2, 2.2, -0.5, 0.5), 3.6, rgb(20, 165, 95));
                s.paint(&rect(-0.6, 0.6, -1.5, 1.5), 3.6, rgb(20, 165, 95));
                s.block(&rect(4.0, 6.0, -0.7, 0.7), (3.6, 4.6), (0.7, 0.7), 5.0, STEEL, Some(STEEL));
                s.block(&rect(-8.6, -5.0, -0.8, 0.8), (3.6, 5.8), (0.6, 0.6), -7.0, ORANGE, Some(ORANGE));
                s.shadow(&body, 2.0, 0.45);
                s.rotor(5.0, 0.0, 4.9, 6.4, 1.0);
                s.rotor(-6.6, 0.0, 6.2, 6.4, -1.0);
                s
            }
            Model::Gunship => {
                let grey = rgb(116, 128, 152);
                let light = rgb(150, 164, 190);
                let mut s = Shape::new(40.0, 84.0);
                let body = sym(&[(15.0, 0.7), (12.0, 2.2), (-6.0, 2.2), (-15.0, 0.6)]);
                // Guns look out of the left side, the inside of its orbit.
                for x in [-4.6, 5.0, 8.0] {
                    s.cuboid((x, x + 0.7), (-5.4, -1.5), (1.2, 1.8), DARK);
                }
                s.block(&body, (0.4, 4.0), (0.94, 0.62), 0.0, grey, Some(light));
                s.block(&sym(&[(14.4, 0.6), (12.2, 1.7), (10.6, 1.7)]), (2.6, 4.1), (0.7, 0.7), 10.6, GLASS, Some(GLASS));
                let tail = sym(&[(-11.6, 0.6), (-13.0, 6.4), (-14.8, 6.4), (-15.2, 0.6)]);
                s.block(&tail, (3.6, 3.9), (1.0, 1.0), 0.0, grey, Some(light));
                s.block(&rect(-15.6, -11.6, -0.25, 0.25), (3.9, 9.0), (0.6, 1.0), -15.6, ORANGE, Some(ORANGE));
                for y in [-12.4, -6.4, 6.4, 12.4] {
                    s.cuboid((-0.6, 5.2), (y - 0.75, y + 0.75), (3.0, 4.4), grey);
                }
                let wing = sym(&[(3.6, 0.8), (1.8, 19.5), (-0.8, 19.5), (-2.6, 0.8)]);
                s.block(&wing, (4.0, 4.5), (1.0, 1.0), 0.0, grey, Some(light));
                for side in [-1.0, 1.0] {
                    let o = [(1.86, 18.0), (1.7, 19.5), (-0.8, 19.5), (-0.95, 18.0)];
                    s.paint(&o.map(|(x, y)| vec2(x, y * side)), 4.52, ORANGE);
                }
                for y in [-12.4, -6.4, 6.4, 12.4] {
                    s.paint(&rect(5.2, 5.8, y - 2.4, y + 2.4), 4.2, [222, 230, 240, 150]);
                }
                s.shadow(&body, 2.0, 0.40);
                s.shadow(&wing, 4.0, 0.30);
                s.shadow(&tail, 3.6, 0.30);
                s
            }
            Model::Tank => {
                let hull = rgb(134, 144, 108);
                let light = rgb(184, 194, 152);
                let mut s = Shape::new(9.5, 30.0);
                s.pair((-3.7, 3.7), (1.15, 2.1), (0.0, 1.1), DARK);
                s.block(&rect(-3.5, 3.6, -1.5, 1.5), (0.5, 1.7), (0.78, 0.95), -1.6, hull, Some(hull));
                s.shadow(&rect(-3.7, 3.7, -2.1, 2.1), 1.3, 0.45);
                s.joint(-0.4, 0.0, Turn::Aim(0.0));
                s.bar(vec3(1.0, 0.0, 2.2), vec3(5.4, 0.0, 2.3), (0.26, 0.22), light);
                s.cuboid((5.1, 5.9), (-0.38, 0.38), (2.0, 2.7), DARK);
                s.block(&sym(&[(1.9, 0.7), (0.6, 1.45), (-1.6, 1.3), (-2.2, 0.8)]), (1.7, 2.8), (0.76, 0.76), -0.3, light, Some(light));
                s.block(&ring(6, 0.5).iter().map(|q| *q + vec2(-0.6, 0.35)).collect::<Vec<_>>(), (2.8, 3.0), (1.0, 1.0), -0.6, ORANGE, Some(ORANGE));
                s
            }
            Model::Apc => {
                let hull = rgb(82, 128, 158);
                let light = rgb(118, 168, 198);
                let mut s = Shape::new(9.0, 30.0);
                for x in [-2.9, -0.1, 2.5] {
                    s.pair((x - 0.75, x + 0.75), (1.2, 1.85), (0.0, 1.2), DARK);
                }
                let body = sym(&[(4.4, 0.8), (3.2, 1.5), (-3.6, 1.5), (-4.1, 1.2)]);
                s.block(&body, (0.7, 2.4), (0.8, 0.78), -1.8, hull, Some(light));
                s.cuboid((2.0, 2.5), (-0.9, 0.9), (2.3, 2.5), GLASS);
                s.cuboid((-3.4, -2.4), (-0.7, 0.7), (2.4, 2.55), hull);
                s.shadow(&body, 1.5, 0.45);
                s.joint(-0.4, 0.0, Turn::Aim(0.0));
                for y in [-0.75, 0.75] {
                    // Two guns above two: one block a side with a split at the muzzle.
                    s.cuboid((0.0, 3.0), (y - 0.3, y - 0.08), (2.7, 3.0), DARK);
                    s.cuboid((0.0, 3.0), (y + 0.08, y + 0.3), (2.7, 3.0), DARK);
                }
                s.block(&ring(6, 1.15), (2.4, 3.3), (0.75, 0.75), 0.0, ORANGE, Some(ORANGE));
                s
            }
            Model::Bulldozer => {
                let mut s = Shape::new(8.0, 28.0);
                s.pair((-3.2, 2.4), (1.0, 1.9), (0.0, 1.2), DARK);
                s.pair((0.0, 4.0), (2.0, 2.3), (0.5, 0.9), YELLOW_PAINT);
                s.block(&rect(-3.0, 2.6, -1.0, 1.0), (0.6, 2.0), (0.95, 0.9), 0.0, YELLOW_PAINT, Some(YELLOW_PAINT));
                s.cuboid((1.0, 1.4), (0.35, 0.65), (2.0, 3.0), DARK);
                s.block(&rect(-2.7, -0.1, -1.1, 1.1), (2.0, 3.3), (0.85, 0.85), -1.4, GLASS, None);
                s.block(&rect(-2.7, 0.0, -1.1, 1.1), (3.3, 3.5), (0.95, 0.95), -1.4, YELLOW_PAINT, Some(YELLOW_PAINT));
                // Blade: 5 m wide, the width it clears; the wings are swept forward.
                s.bar(vec3(3.3, 0.0, 0.9), vec3(3.9, 0.0, 0.9), (0.9, 0.9), STEEL);
                for side in [-1.0f32, 1.0] {
                    let o = [(3.3, 0.9), (3.9, 0.9), (4.5, 2.6), (3.9, 2.6)].map(|(x, y)| vec2(x, y * side));
                    s.block(&o, (0.0, 1.8), (1.0, 1.0), 0.0, STEEL, Some(STEEL));
                }
                s.shadow(&rect(-3.2, 4.0, -2.0, 2.0), 1.5, 0.45);
                s
            }
            Model::Bus => {
                let mut s = Shape::new(12.4, 34.0);
                let body = rect(-6.0, 6.0, -1.5, 1.5);
                s.cuboid((5.8, 6.5), (-1.3, 1.3), (0.4, 1.3), STEEL);
                s.block(&body, (0.3, 1.7), (1.0, 1.0), 0.0, NAVY, None);
                s.block(&body, (1.7, 2.7), (0.98, 0.93), 0.0, GLASS, None);
                s.block(&rect(-5.88, 5.88, -1.4, 1.4), (2.7, 3.1), (0.97, 0.92), 0.0, WHITE_PAINT, Some(WHITE_PAINT));
                s.paint(&rect(-5.6, 3.6, -0.35, 0.35), 3.1, NAVY);
                s.pair((4.3, 4.9), (0.1, 1.1), (3.1, 3.4), ORANGE);
                s.shadow(&body, 2.0, 0.45);
                s
            }
            Model::Battleship => {
                let hull = rgb(96, 112, 138);
                let deck = rgb(140, 152, 170);
                let upper = rgb(182, 194, 210);
                // Drawn 178 x 26 below, then fitted to the hull that must float. Zoomed out it stays true to size.
                let mut s = Shape::new(crate::sim::HULL.0, 40.0);
                let plan = sym(&[(90.0, 0.8), (58.0, 9.0), (22.0, 13.0), (-62.0, 12.5), (-88.0, 7.0)]);
                s.block(&plan, (0.0, 8.0), (1.0, 1.0), 0.0, hull, Some(deck));
                s.shadow(&plan, 7.0, 0.40);
                s.block(&sym(&[(20.0, 4.5), (14.0, 8.5), (-26.0, 8.5), (-32.0, 5.0)]), (8.0, 14.0), (0.96, 0.92), -6.0, upper, Some(upper));
                s.block(&sym(&[(14.0, 3.0), (10.0, 5.5), (1.0, 5.5)]), (14.0, 24.0), (0.8, 0.8), 6.0, upper, Some(WHITE_PAINT));
                for x in [-7.0, -19.0] {
                    s.block(&rect(x - 3.5, x + 3.5, -3.0, 3.0), (14.0, 22.0), (0.8, 0.8), x, hull, Some(DARK));
                }
                s.cuboid((5.5, 7.5), (-7.5, 7.5), (24.0, 25.0), ORANGE);
                // Front pair (the second one higher), then the stern turret facing aft.
                for (x, z, rest) in [(52.0, 8.0, 0.0), (32.0, 11.0, 0.0), (-52.0, 8.0, PI)] {
                    s.joint(x, 0.0, Turn::Aim(rest));
                    for y in [-2.6, 0.0, 2.6] {
                        s.bar(vec3(5.0, y, z + 2.6), vec3(19.0, y, z + 4.0), (0.7, 0.55), DARK);
                    }
                    s.block(&sym(&[(8.0, 4.0), (2.0, 6.5), (-7.0, 5.0)]), (z, z + 5.0), (0.82, 0.82), 0.0, upper, Some(upper));
                }
                s.fit(1.0, vec2(crate::sim::HULL.0 / 178.0, crate::sim::HULL.1 / 26.0));
                s
            }
            Model::Turret => {
                let mut s = Shape::new(5.0, 36.0);
                s.block(&ring(6, 1.9), (0.0, 0.8), (0.8, 0.8), 0.0, DARK, Some(DARK));
                s.shadow(&ring(6, 1.9), 1.0, 0.45);
                s.joint(0.0, 0.0, Turn::Aim(0.0));
                for y in [-0.42, 0.42] {
                    s.cuboid((0.6, 3.4), (y - 0.2, y + 0.2), (1.3, 1.7), STEEL);
                }
                s.cuboid((-0.9, 0.4), (0.9, 1.6), (0.9, 1.8), ORANGE);
                s.block(&sym(&[(1.3, 0.7), (-1.3, 1.0)]), (0.8, 2.2), (0.8, 0.75), 0.0, WHITE_PAINT, Some(WHITE_PAINT));
                s
            }
            Model::Mortar | Model::FireMortar | Model::GasMortar => {
                let mut s = Shape::new(4.6, 34.0);
                let base = match model {
                    Model::Mortar => ORANGE,
                    Model::FireMortar => rgb(232, 62, 44),
                    _ => rgb(120, 205, 70),
                };
                s.block(&ring(6, 2.0), (0.0, 0.4), (0.85, 0.85), 0.0, base, Some(base));
                s.shadow(&ring(6, 2.0), 0.8, 0.45);
                // One tube, two for fire, a fat short one with bottles for gas.
                let tubes: &[(f32, f32, f32)] = match model {
                    Model::Mortar => &[(0.0, 0.5, 1.7)],
                    Model::FireMortar => &[(-0.62, 0.42, 1.7), (0.62, 0.42, 1.7)],
                    _ => &[(0.0, 0.8, 0.9)],
                };
                if model == Model::GasMortar {
                    s.pair((-0.9, 0.7), (1.1, 1.6), (0.4, 1.1), WHITE_PAINT);
                } else {
                    s.cuboid((0.5, 0.9), (-1.3, 1.3), (0.4, 1.3), DARK);
                }
                for &(y, half, reach) in tubes {
                    let (a, b) = (vec3(-1.4, y, 0.6), vec3(reach, y, 1.5 + reach));
                    s.bar(a, b, (half, half), if model == Model::FireMortar { YELLOW_PAINT } else { STEEL });
                    let hole = half * 0.64;
                    s.muzzle(a, b, &rect(-hole, hole, -hole, hole), DARK);
                }
                s
            }
            Model::Garrison => {
                let sand = rgb(214, 190, 138);
                let mut s = Shape::new(6.0, 40.0);
                s.shadow(&sym(&[(2.6, 1.4), (1.2, 2.8), (-1.8, 2.4)]), 0.6, 0.45);
                // Three soldiers behind a bend of sandbags.
                for (x, y) in [(-1.6, 0.0), (-0.3, -1.6), (-0.3, 1.6)] {
                    s.cuboid((x - 0.4, x + 0.4), (y - 0.75, y + 0.75), (0.0, 1.3), NAVY);
                    s.cuboid((x + 0.2, x + 2.5), (y + 0.2, y + 0.45), (1.2, 1.4), DARK);
                    s.block(&ring(6, 0.48).iter().map(|q| *q + vec2(x, y)).collect::<Vec<_>>(), (1.3, 1.8), (1.0, 1.0), x, GLASS, Some(GLASS));
                }
                for side in [-1.0f32, 1.0] {
                    let o = [(1.7, 1.2), (2.5, 1.2), (1.4, 3.0), (0.6, 3.0)].map(|(x, y)| vec2(x, y * side));
                    s.block(&o, (0.0, 0.9), (1.0, 1.0), 0.0, sand, Some(sand));
                }
                s.cuboid((1.7, 2.5), (-1.2, 1.2), (0.0, 0.9), sand);
                s
            }
            Model::Sniper => {
                let violet = rgb(186, 104, 250);
                let mut s = Shape::new(6.4, 42.0);
                s.block(&ring(6, 1.7), (0.0, 0.4), (0.88, 0.88), 0.0, violet, Some(violet));
                s.shadow(&ring(6, 1.7), 0.8, 0.45);
                // Lying flat behind a very long rifle.
                s.pair((-2.4, -0.9), (0.15, 0.5), (0.4, 0.7), DARK);
                s.cuboid((-1.0, 0.5), (-0.6, 0.6), (0.4, 1.0), NAVY);
                s.cuboid((0.3, 4.2), (-0.13, 0.13), (0.9, 1.2), WHITE_PAINT);
                s.cuboid((3.8, 4.4), (-0.25, 0.25), (0.9, 1.3), DARK);
                s.cuboid((0.9, 1.7), (-0.25, 0.25), (1.2, 1.5), DARK);
                s.block(&ring(6, 0.5).iter().map(|q| *q + vec2(0.4, 0.0)).collect::<Vec<_>>(), (1.0, 1.6), (1.0, 1.0), 0.4, GLASS, Some(GLASS));
                s
            }
            Model::Railgun => {
                let glow = rgb(70, 245, 255);
                let mut s = Shape::new(9.4, 48.0);
                s.block(&ring(6, 1.9), (0.0, 0.7), (0.85, 0.85), 0.0, DARK, Some(DARK));
                s.shadow(&sym(&[(6.0, 0.6), (0.0, 1.8), (-2.2, 1.2)]), 1.2, 0.45);
                s.paint(&rect(0.0, 6.0, -0.35, 0.35), 1.4, glow);
                s.pair((0.0, 6.2), (0.35, 0.7), (1.1, 1.7), STEEL);
                for x in [2.2, 4.4] {
                    s.cuboid((x, x + 0.35), (-0.85, 0.85), (1.7, 1.95), DARK);
                }
                s.block(&sym(&[(0.8, 1.0), (-1.8, 1.3), (-2.6, 0.7)]), (0.7, 2.2), (0.85, 0.8), -0.5, WHITE_PAINT, Some(WHITE_PAINT));
                s.paint(&rect(-1.7, 0.3, -0.25, 0.25), 2.2, glow);
                s
            }
            Model::Howitzer => {
                let olive = rgb(150, 160, 120);
                let mut s = Shape::new(9.0, 48.0);
                s.shadow(&sym(&[(5.0, 0.4), (1.0, 1.7), (-3.6, 1.9)]), 1.2, 0.40);
                s.joint(0.0, 0.0, Turn::Aim(0.0));
                s.bar(vec3(-3.8, -1.8, 0.3), vec3(0.4, -0.4, 0.8), (0.24, 0.3), olive);
                s.bar(vec3(-3.8, 1.8, 0.3), vec3(0.4, 0.4, 0.8), (0.24, 0.3), olive);
                s.pair((-0.7, 0.7), (1.3, 1.8), (0.0, 1.4), DARK);
                s.bar(vec3(-1.6, 0.0, 1.2), vec3(5.0, 0.0, 3.2), (0.42, 0.24), STEEL);
                s.cuboid((4.6, 5.4), (-0.45, 0.45), (2.8, 3.5), DARK);
                s.block(&rect(0.4, 0.8, -1.6, 1.6), (0.6, 2.4), (1.0, 0.8), 0.0, ORANGE, Some(ORANGE));
                s
            }
            Model::Mlrs => {
                let mut s = Shape::new(6.0, 38.0);
                s.block(&ring(6, 2.4), (0.0, 0.7), (0.85, 0.85), 0.0, DARK, Some(DARK));
                s.shadow(&ring(6, 2.4), 1.4, 0.45);
                s.joint(0.0, 0.0, Turn::Aim(0.0));
                for y in [-1.1, 0.0, 1.1] {
                    let (a, b) = (vec3(-2.0, y, 1.0), vec3(2.2, y, 3.2));
                    s.bar(a, b, (0.46, 0.46), NAVY_LIGHT);
                    s.muzzle(a, b, &rect(-0.34, 0.34, -0.34, 0.34), ORANGE);
                }
                s.cuboid((-0.5, 0.1), (-1.7, 1.7), (2.4, 2.7), WHITE_PAINT);
                s
            }
            Model::Transport => {
                // Swept wings, two fat jets and a pale wide body, where the gunship is straight-winged and grey.
                let mut s = Shape::new(38.0, 84.0);
                let body = sym(&[(18.0, 1.2), (14.0, 3.0), (-9.0, 3.0), (-18.0, 1.0)]);
                for side in [-1.0f32, 1.0] {
                    let flip = |o: [(f32, f32); 4]| o.map(|(x, y)| vec2(x, y * side));
                    let wing = flip([(6.5, 2.0), (-6.5, 18.0), (-9.5, 18.0), (-3.0, 2.0)]);
                    s.cuboid((0.5, 6.5), (side * 7.5 - 1.3, side * 7.5 + 1.3), (0.4, 2.4), NAVY);
                    s.block(&wing, (2.4, 2.9), (1.0, 1.0), 0.0, STEEL, Some(STEEL));
                    s.paint(&flip([(-4.06, 15.0), (-6.5, 18.0), (-9.5, 18.0), (-8.28, 15.0)]), 2.92, NAVY_LIGHT);
                    s.shadow(&wing, 2.4, 0.30);
                }
                s.block(&body, (0.4, 5.0), (0.95, 0.62), 0.0, WHITE_PAINT, Some(WHITE_PAINT));
                s.block(&sym(&[(17.2, 1.0), (14.6, 2.3), (12.6, 2.3)]), (3.4, 5.1), (0.7, 0.75), 12.6, GLASS, Some(GLASS));
                s.paint(&rect(-9.0, 10.0, -0.7, 0.7), 5.02, NAVY_LIGHT);
                for side in [-1.0f32, 1.0] {
                    let tail = [(-12.5, 0.4), (-17.0, 7.0), (-19.0, 7.0), (-17.0, 0.4)].map(|(x, y)| vec2(x, y * side));
                    s.block(&tail, (5.0, 5.3), (1.0, 1.0), 0.0, STEEL, Some(STEEL));
                    s.shadow(&tail, 5.0, 0.30);
                }
                s.block(&rect(-18.5, -12.5, -0.3, 0.3), (5.3, 10.5), (0.6, 1.0), -18.5, NAVY, Some(NAVY));
                s.shadow(&body, 2.0, 0.40);
                s
            }
            Model::Parachute => {
                let mut s = Shape::new(7.0, 14.0);
                // No trooper: from above the canopy always hides them.
                let rim = ring(6, 3.5);
                for i in 0..6 {
                    let (a, b) = (rim[i], rim[(i + 1) % 6]);
                    s.face(&[a.extend(4.6), b.extend(4.6), vec3(0.0, 0.0, 6.6)], if i % 2 == 0 { WHITE_PAINT } else { ORANGE });
                }
                s.shadow(&rim, 4.6, 0.35);
                s
            }
        }
    }

    /// Square painted on the far end of a bar; the outline is (up, right) from its axis.
    fn muzzle(&mut self, a: Vec3, b: Vec3, outline: &[Vec2], color: C) {
        let d = (b - a).normalize();
        let up = vec3(-d.z, 0.0, d.x);
        let pts: Vec<Vec3> = outline.iter().map(|q| b + up * q.x + Vec3::Y * q.y).collect();
        let back: Vec<Vec3> = pts.iter().rev().copied().collect();
        let faces_out = (pts[1] - pts[0]).cross(pts[2] - pts[0]).dot(d) > 0.0;
        self.face(if faces_out { &pts } else { &back }, color);
    }
}

/// Direction to the sun (south-west, high), matching the city's shadows to the north-east.
const SUN: Vec3 = vec3(-0.42, 0.42, 0.80);
/// Ground shift of a shadow per unit of height.
const SHADOW: Vec2 = vec2(0.5, -0.5);
/// How far up the screen a unit of height moves, and the camera's height in screen pixels.
/// Same lean as the raised buildings: `lift` in the graphics helper's view.rs.
const TILT: f32 = 0.16;
const CAMERA_PX: f32 = 900.0;

/// The models, built once and shared by every copy.
pub struct Fleet(Vec<Shape>);

impl Fleet {
    pub fn new() -> Fleet {
        Fleet(Model::ALL.map(Shape::build).into())
    }

    /// Triangles in the whole model; roughly half of them face the camera at any time.
    pub fn triangles(&self, model: Model) -> usize {
        self.0[model as usize].faces.iter().map(|f| f.n - 2).sum()
    }

    /// Length in metres.
    pub fn length(&self, model: Model) -> f32 {
        self.0[model as usize].len
    }

    /// Draw everything, all shadows first. Later entries cover earlier ones, so list aircraft last.
    /// Returns the triangles sent.
    pub fn draw(&self, cam: &Cam, list: &[(Model, Pose)]) -> usize {
        let mut mesh = Mesh { vertices: Vec::new(), indices: Vec::new(), texture: None };
        let mut sent = 0;
        for shadows in [true, false] {
            for (model, pose) in list {
                self.emit(&mut mesh, cam, *model, pose, shadows);
                // One draw call holds 40 000 vertices and 60 000 indices (see main).
                if mesh.vertices.len() > 30_000 {
                    draw_mesh(&mesh);
                    sent += mesh.indices.len() / 3;
                    mesh.vertices.clear();
                    mesh.indices.clear();
                }
            }
        }
        draw_mesh(&mesh);
        sent + mesh.indices.len() / 3
    }

    /// One model under the cursor, red when it cannot go there.
    pub fn ghost(&self, cam: &Cam, model: Model, pose: &Pose, ok: bool) {
        let mut mesh = Mesh { vertices: Vec::new(), indices: Vec::new(), texture: None };
        self.emit(&mut mesh, cam, model, pose, true);
        self.emit(&mut mesh, cam, model, pose, false);
        if !ok {
            for v in &mut mesh.vertices {
                v.color = [v.color[0] / 3 + 170, v.color[1] / 3, v.color[2] / 3, v.color[3]];
            }
        }
        draw_mesh(&mesh);
    }

    fn emit(&self, mesh: &mut Mesh, cam: &Cam, model: Model, pose: &Pose, shadows: bool) {
        let shape = &self.0[model as usize];
        let ground = cam.to_screen(pose.at);
        // Roof guns are drawn 1.8 times life size to be readable; far out they shrink so neighbours stay apart.
        let (near, far) = if model.on_roof() { (1.8, (cam.zoom / 1.8).clamp(cam.zoom.clamp(0.4, 0.6), 1.0)) } else { (1.0, 1.0) };
        let scale = (cam.zoom * near).max(shape.min_px * far / shape.len);
        let alt = pose.alt * cam.zoom;
        if !cam.sees(ground, shape.len * scale + alt) {
            return;
        }
        let head = Vec2::from_angle(pose.heading);
        if shadows {
            for (outline, alpha) in &shape.shadows {
                let pts = outline.iter().map(|q| ground + head.rotate(q.truncate()) * scale + SHADOW * (q.z * scale + alt));
                push(mesh, pts, Color::new(0.02, 0.02, 0.06, *alpha));
            }
            return;
        }
        let mid = cam.to_screen(cam.center);
        let joints: Vec<(Vec2, Vec2)> = shape
            .joints
            .iter()
            .map(|&(pivot, turn)| {
                let angle = match turn {
                    Turn::Fixed => pose.heading,
                    Turn::Spin(dir) => pose.heading + pose.spin * dir,
                    Turn::Aim(rest) => pose.aim.unwrap_or(pose.heading + rest),
                };
                (ground + head.rotate(pivot) * scale, Vec2::from_angle(angle))
            })
            .collect();
        for f in &shape.faces {
            let (pivot, turn) = joints[f.joint];
            let at = |q: Vec3| {
                let flat = pivot + turn.rotate(q.truncate()) * scale;
                let z = q.z * scale + alt;
                flat + (flat - mid) * (z / CAMERA_PX) - vec2(0.0, z * TILT)
            };
            let v = &shape.verts[f.first..f.first + f.n];
            let (a, b, c) = (at(v[0]), at(v[1]), at(v[2]));
            if (b - a).perp_dot(c - a) <= 0.0 {
                continue; // looks away
            }
            let normal = turn.rotate(f.normal.truncate()).extend(f.normal.z);
            // A flat top gets exactly its own colour.
            let light = 0.44 + 0.70 * normal.dot(SUN).max(0.0);
            let k = |c: u8| (c as f32 / 255.0 * light).min(1.0);
            let color = Color::new(k(f.color[0]), k(f.color[1]), k(f.color[2]), f.color[3] as f32 / 255.0);
            push(mesh, v.iter().map(|&q| at(q)), color);
        }
    }
}

/// Convex polygon as a fan.
fn push(mesh: &mut Mesh, pts: impl Iterator<Item = Vec2>, color: Color) {
    let first = mesh.vertices.len() as u16;
    mesh.vertices.extend(pts.map(|q| Vertex::new(q.x, q.y, 0.0, 0.0, 0.0, color)));
    for i in first + 1..mesh.vertices.len() as u16 - 1 {
        mesh.indices.extend([first, i, i + 1]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::p;

    #[test]
    fn models_stay_cheap_and_well_formed() {
        let fleet = Fleet::new();
        let cam = Cam { center: p(500.0, 500.0), zoom: 2.0, screen: (1600.0, 900.0), quality: 2 };
        for model in Model::ALL {
            let shape = &fleet.0[model as usize];
            assert!(fleet.triangles(model) <= 240, "{model:?}: {}", fleet.triangles(model));
            for f in &shape.faces {
                let v = &shape.verts[f.first..f.first + f.n];
                assert!(f.normal.is_finite(), "{model:?}: flat face");
                for i in 0..f.n {
                    let (a, b, c) = (v[i], v[(i + 1) % f.n], v[(i + 2) % f.n]);
                    let turn = (b - a).cross(c - b);
                    assert!(turn.dot(f.normal) >= -1e-3, "{model:?}: face is not convex");
                    assert!((c - a).dot(f.normal).abs() < 0.02 * shape.len, "{model:?}: bent face");
                }
            }
            for k in 0..16 {
                let turn = k as f32 * TAU / 16.0;
                let pose = Pose { at: p(500.0, 500.0), heading: turn, alt: 30.0, aim: Some(-turn), spin: turn };
                let mut mesh = Mesh { vertices: Vec::new(), indices: Vec::new(), texture: None };
                fleet.emit(&mut mesh, &cam, model, &pose, false);
                assert!(mesh.indices.len() / 3 >= fleet.triangles(model) / 4 && mesh.indices.len() / 3 <= fleet.triangles(model));
                assert!(mesh.vertices.iter().all(|v| v.position.is_finite()));
            }
        }
    }

    #[test]
    fn off_screen_copies_cost_nothing() {
        let cam = Cam { center: p(500.0, 500.0), zoom: 2.0, screen: (1600.0, 900.0), quality: 2 };
        let mut mesh = Mesh { vertices: Vec::new(), indices: Vec::new(), texture: None };
        let pose = Pose { at: p(5000.0, 500.0), heading: 0.0, alt: 0.0, aim: None, spin: 0.0 };
        Fleet::new().emit(&mut mesh, &cam, Model::Battleship, &pose, false);
        assert!(mesh.vertices.is_empty());
    }
}
