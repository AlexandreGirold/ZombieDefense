//! Between stages: the view pulls back while the city limits grow from the old stage to the new one.

use crate::map::p;
use crate::ui::{text, width, DIM, INK};
use crate::view::{Cam, Reveal};
use crate::App;
use macroquad::prelude::*;

pub struct Growth {
    pub reveal: Reveal,
    from: Cam,
    pub to: Cam,
    clock: f32,
    /// Finished or skipped.
    pub over: bool,
    /// A city's first look: shorter, growing from the middle.
    opening: bool,
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Growth {
    pub fn new(reveal: Reveal, from: Cam, to: Cam) -> Growth {
        Growth { reveal, from, to, clock: 0.0, over: false, opening: false }
    }

    pub fn opening(reveal: Reveal, to: Cam) -> Growth {
        Growth { reveal, from: Cam { zoom: to.zoom * 1.25, ..to }, to, clock: 0.0, over: false, opening: true }
    }

    /// Seconds: camera at rest, limits start and stop, title, end.
    fn times(&self) -> [f32; 5] {
        if self.opening { [1.4, 0.1, 1.4, 0.7, 2.4] } else { [2.6, 0.4, 2.8, 2.2, 3.9] }
    }

    /// The view after `dt` more seconds; None once it is over.
    pub fn step(&mut self, dt: f32) -> Option<Cam> {
        self.clock += dt;
        let [rest, start, stop, _, end] = self.times();
        self.reveal.grown = ease((self.clock - start) / (stop - start));
        (self.clock < end).then(|| between(&self.from, &self.to, ease(self.clock / rest)))
    }

    pub fn title(&self, app: &App) {
        let [.., start, end] = self.times();
        let a = ease((self.clock - start) / 0.4) * if self.opening { ease((end - self.clock) / 0.3) } else { 1.0 };
        if a <= 0.0 {
            return;
        }
        let g = &app.game;
        let (x, y) = (screen_width() * 0.5, screen_height() * 0.42);
        let fade = |c: Color| Color::new(c.r, c.g, c.b, c.a * a);
        draw_rectangle(0.0, y - 84.0, screen_width(), 168.0, Color::new(0.04, 0.04, 0.07, 0.72 * a));
        for edge in [y - 84.0, y + 82.0] {
            draw_rectangle(0.0, edge, screen_width(), 2.0, fade(Color::new(0.45, 0.85, 1.0, 0.8)));
        }
        let line = |s: &str, dy: f32, size: f32, c: Color| text(s, x - width(s, size) * 0.5, y + dy, size, fade(c));
        line(&g.map.name, -48.0, 26.0, DIM);
        line(&format!("STAGE {}", g.stage), 14.0, 84.0, INK);
        line(&format!("{} people   ${} cash   {} skill points", g.civs.len(), g.cash, g.sp), 58.0, 28.0, GOLD);
    }
}

/// Zooms evenly, and pans in step with what the zoom brings into view.
fn between(a: &Cam, b: &Cam, t: f32) -> Cam {
    let zoom = a.zoom * (b.zoom / a.zoom).powf(t);
    let (wa, wb) = (1.0 / a.zoom, 1.0 / b.zoom);
    let k = if (wa - wb).abs() > 1e-3 * wa { (1.0 / zoom - wa) / (wb - wa) } else { t };
    Cam { center: p(a.center.x + (b.center.x - a.center.x) * k, a.center.y + (b.center.y - a.center.y) * k), zoom, ..*b }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_goes_from_the_old_stage_to_the_new_one() {
        let a = Cam { center: p(100.0, 50.0), zoom: 2.0, screen: (1600.0, 900.0), quality: 2 };
        for zoom in [0.5, 2.0, 3.0] {
            let b = Cam { center: p(400.0, 300.0), zoom, ..a };
            let (start, mid, end) = (between(&a, &b, 0.0), between(&a, &b, 0.5), between(&a, &b, 1.0));
            assert!(start.center.dist(a.center) < 0.1 && (start.zoom - a.zoom).abs() < 1e-3);
            assert!(end.center.dist(b.center) < 0.1 && (end.zoom - b.zoom).abs() < 1e-3);
            assert!(mid.center.x > 100.0 && mid.center.x < 400.0);
        }
    }
}
