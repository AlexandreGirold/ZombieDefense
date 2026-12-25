//! Grid helpers: cells, who may walk where, neighbours.

use super::*;

impl Game {
    /// A copy for Retry without the battle's per-cell scratch, which is tens of megabytes each on all of
    /// Paris. `thaw` puts it back.
    pub fn planning_copy(&mut self) -> Game {
        let fields = [std::mem::take(&mut self.prey), std::mem::take(&mut self.swim), std::mem::take(&mut self.to_attack)];
        let copy = self.clone();
        [self.prey, self.swim, self.to_attack] = fields;
        copy
    }

    pub fn thaw(&mut self) {
        let n = self.terrain.len();
        for field in [&mut self.prey, &mut self.swim, &mut self.to_attack] {
            field.resize(n, UNREACHED);
        }
    }

    pub fn cell(&self, q: P) -> usize {
        let x = ((q.x / CELL) as isize).clamp(0, self.gw as isize - 1) as usize;
        let y = ((q.y / CELL) as isize).clamp(0, self.gh as isize - 1) as usize;
        y * self.gw + x
    }

    /// One point per damaged stretch: breaches, and walls or gates low on health.
    /// `walls`: the wall and gate cells as built, so a big map need not be searched.
    pub fn alerts(&self, walls: impl Iterator<Item = usize>) -> Vec<P> {
        let low = walls
            .filter(|&c| self.wall_hp[c] > 0.0 && self.wall_hp[c] <= self.tune.wall_warning * self.full_hp(c))
            .map(|c| self.center(c));
        let mut out: Vec<P> = Vec::new();
        for q in self.breaches.iter().copied().chain(low) {
            if out.iter().all(|o| o.dist(q) > 15.0) {
                out.push(q);
            }
        }
        out
    }

    /// Keeps a point on the map.
    pub fn clamp(&self, q: P) -> P {
        p(q.x.clamp(0.0, self.map.w - 0.1), q.y.clamp(0.0, self.map.h - 0.1))
    }

    pub fn center(&self, c: usize) -> P {
        p(((c % self.gw) as f32 + 0.5) * CELL, ((c / self.gw) as f32 + 0.5) * CELL)
    }

    pub fn open_terrain(&self, c: usize) -> bool {
        self.play[c] && matches!(self.terrain[c], Terrain::Ground | Terrain::Bridge)
    }

    pub(super) fn walkable(&self, c: usize) -> bool {
        self.open_terrain(c) && self.wall_hp[c] <= 0.0
    }

    /// Police, paratroopers and hunters also use gates, both ways. Zombies still have to break them.
    pub(super) fn officer_open(&self, c: usize) -> bool {
        self.walkable(c) || self.gate[c] && self.open_terrain(c)
    }

    /// Civilians may also enter gates, but never leave a zone through one.
    pub(super) fn civ_step(&self, from: usize, to: usize) -> bool {
        self.walkable(to) || (self.gate[to] && (self.may_enter(from, to) || self.zones[self.wall_zone[to] as usize].breached)) || self.gate[from] && self.open_terrain(to) && self.wall_hp[to] <= 0.0
    }

    pub(super) fn may_enter(&self, from: usize, gate: usize) -> bool {
        let z = self.wall_zone[gate] as usize;
        let here = self.inside[from] as usize;
        // Standalone walls have no inside; another zone's gate (castle) opens while that zone holds.
        !self.zones[z].closed || here == 0 || here != z + 1 && !self.zones[z].breached
    }

    /// 8 neighbours, without cutting corners past blocked cells.
    pub(super) fn neighbors(&self, c: usize, pass: impl Fn(usize, usize) -> bool, mut f: impl FnMut(usize)) {
        let (w, h) = (self.gw, self.gh);
        let (x, y) = (c % w, c / w);
        let l = x > 0 && pass(c, c - 1);
        let r = x + 1 < w && pass(c, c + 1);
        let u = y > 0 && pass(c, c - w);
        let d = y + 1 < h && pass(c, c + w);
        if l {
            f(c - 1)
        }
        if r {
            f(c + 1)
        }
        if u {
            f(c - w)
        }
        if d {
            f(c + w)
        }
        if l && u && pass(c, c - w - 1) {
            f(c - w - 1)
        }
        if r && u && pass(c, c - w + 1) {
            f(c - w + 1)
        }
        if l && d && pass(c, c + w - 1) {
            f(c + w - 1)
        }
        if r && d && pass(c, c + w + 1) {
            f(c + w + 1)
        }
    }

    // ---------------------------------------------------------------- setup
}
