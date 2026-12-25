//! Map file loading and rasterisation. Format: see tools/import_osm.

pub const CELL: f32 = 3.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Terrain {
    Ground,
    Building,
    Water,
    Bridge,
    /// A fallen building: blocks the way but not a shot.
    Rubble,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct P {
    pub x: f32,
    pub y: f32,
}

pub fn p(x: f32, y: f32) -> P {
    P { x, y }
}

impl P {
    pub fn dist(self, o: P) -> f32 {
        ((self.x - o.x).powi(2) + (self.y - o.y).powi(2)).sqrt()
    }
}

#[derive(Clone)]
pub struct Building {
    pub height: f32,
    /// The map data had no height: `height` is a guess from the building type.
    pub unknown: bool,
    pub poly: Vec<P>,
    pub center: P,
    pub area: f32,
}

#[derive(Clone)]
pub struct Line {
    pub width: f32,
    pub pts: Vec<P>,
}

/// Special building abilities (docs/ABILITIES.csv).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ability {
    Broadcast,
    RadioTower,
    Police,
    Supply,
    CommandPost,
    Budget,
    Repair,
    Medic,
    Airlift,
    Evacuate,
    Explosive,
    Militia,
    Speed,
    Range,
    Discount,
}

impl Ability {
    /// Works for the gun on its own roof, walls or not.
    pub fn roof(self) -> bool {
        matches!(self, Ability::Speed | Ability::Range | Ability::Discount)
    }
    pub const ALL: [Ability; 15] = {
        use Ability::*;
        [Broadcast, RadioTower, Police, Supply, CommandPost, Budget, Repair, Medic, Airlift, Evacuate, Explosive, Militia, Speed, Range, Discount]
    };
    /// Token used on `S` lines of a map file.
    pub fn key(self) -> &'static str {
        ["broadcast", "radio", "police", "supply", "command", "budget", "repair", "medic", "airlift", "evacuate", "explosive", "militia", "speed", "range", "discount"][self as usize]
    }
    pub fn name(self) -> &'static str {
        ["Broadcast", "Radio Tower", "Police", "Supply", "Command Post", "Budget", "Repair", "Medic", "Airlift", "Evacuate", "Explosive", "Militia", "Speed (Roof)", "Range (Roof)", "Reduced Cost (Roof)"][self as usize]
    }
    pub fn class(self) -> &'static str {
        match self {
            Ability::Broadcast | Ability::RadioTower | Ability::Police | Ability::Militia => "Civic",
            Ability::Supply | Ability::CommandPost | Ability::Speed | Ability::Range => "Armory",
            Ability::Budget | Ability::Repair | Ability::Discount => "Trade",
            Ability::Medic => "Medic",
            Ability::Airlift => "Airlift",
            Ability::Evacuate => "Evacuate",
            Ability::Explosive => "Fuel",
        }
    }
    /// Class colour in the Classes View, RGB.
    pub fn color(self) -> (u8, u8, u8) {
        match self.class() {
            "Civic" => (70, 130, 255),
            "Armory" => (255, 105, 180),
            "Trade" => (240, 210, 40),
            "Fuel" => (180, 60, 230),
            _ => (60, 200, 90),
        }
    }
}

pub fn point_in(poly: &[P], q: P) -> bool {
    let mut inside = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a.y <= q.y) != (b.y <= q.y) && q.x < a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

#[derive(Clone, Default)]
pub struct Map {
    pub name: String,
    pub w: f32,
    pub h: f32,
    pub water: Vec<Vec<P>>,
    pub land: Vec<Vec<P>>,
    pub parks: Vec<Vec<P>>,
    pub buildings: Vec<Building>,
    pub roads: Vec<Line>,
    pub bridges: Vec<Line>,
    /// (index into `buildings`, ability) for every classified building, before the per-cell cap.
    pub specials: Vec<(usize, Ability)>,
    /// `A` lines: playable polygon of stage 1, 2, ... each containing the previous.
    pub stages: Vec<Vec<P>>,
    pub elev: Elev,
    /// A `Z` line: a whole city, where the last `A` polygon is the city limit and each stage
    /// loads only its own window of the map (see `window`).
    pub city: bool,
    /// Set on a window: the map it was cut from, its top-left corner there, the stage it is for,
    /// and where each of its buildings is in that map.
    pub full: Option<std::sync::Arc<Map>>,
    pub origin: P,
    pub window_of: usize,
    pub ids: Vec<u32>,
}

/// Metres of city kept round a stage, so the grey edge shows streets.
const MARGIN: f32 = 250.0;

/// Ground heights in metres above sea level on a grid, row 0 north. Empty means flat.
#[derive(Clone, Default)]
pub struct Elev {
    pub cols: usize,
    pub rows: usize,
    pub h: Vec<f32>,
    pub credit: String,
}

pub fn area(poly: &[P]) -> f32 {
    let mut a = 0.0;
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        a += p.x * q.y - q.x * p.y;
    }
    (a * 0.5).abs()
}

impl Map {
    /// Ground height at `q`, bilinear between grid cell centres.
    pub fn ground(&self, q: P) -> f32 {
        let e = &self.elev;
        if e.h.is_empty() {
            return 0.0;
        }
        let fx = (q.x / self.w * e.cols as f32 - 0.5).clamp(0.0, (e.cols - 1) as f32);
        let fy = (q.y / self.h * e.rows as f32 - 0.5).clamp(0.0, (e.rows - 1) as f32);
        let (x, y) = (fx as usize, fy as usize);
        let (x1, y1) = ((x + 1).min(e.cols - 1), (y + 1).min(e.rows - 1));
        let (tx, ty) = (fx - x as f32, fy - y as f32);
        let row = |y: usize| e.h[y * e.cols + x] * (1.0 - tx) + e.h[y * e.cols + x1] * tx;
        row(y) * (1.0 - ty) + row(y1) * ty
    }

    pub fn stage_count(&self) -> usize {
        self.stages.len() + !self.city as usize
    }

    /// The building's index in the whole map, the same in every window.
    pub fn building_id(&self, i: usize) -> u32 {
        self.ids.get(i).copied().unwrap_or(i as u32)
    }

    /// Only what `stage` needs: a window round its polygon (16:9 but for the last), on the cell grid, everything moved
    /// so the window starts at (0, 0). Call on the whole map.
    pub fn window(self: &std::sync::Arc<Map>, stage: usize) -> Map {
        let poly = &self.stages[stage.clamp(1, self.stages.len()) - 1];
        let (lo, hi) = bounds(poly);
        let (mut w, mut h) = (hi.x - lo.x + 2.0 * MARGIN, hi.y - lo.y + 2.0 * MARGIN);
        // Not the last one: widening the whole city to 16:9 would load a third more for empty edges.
        if stage < self.stages.len() {
            (w, h) = (w.max(h * 16.0 / 9.0), h.max(w * 9.0 / 16.0));
        }
        let span = |mid: f32, len: f32, most: f32| {
            let len = ((len / CELL).ceil() * CELL).min(most);
            let from = ((mid - len * 0.5).clamp(0.0, most - len) / CELL).floor() * CELL;
            (from, len)
        };
        let (x, w) = span((lo.x + hi.x) * 0.5, w, self.w);
        let (y, h) = span((lo.y + hi.y) * 0.5, h, self.h);
        let shift = |v: &[P]| v.iter().map(|q| p(q.x - x, q.y - y)).collect::<Vec<P>>();
        let seen = |v: &[P]| {
            let (a, b) = bounds(v);
            b.x >= x && a.x <= x + w && b.y >= y && a.y <= y + h
        };
        let polys = |v: &[Vec<P>]| v.iter().filter(|q| seen(q)).map(|q| shift(q)).collect();
        let lines = |v: &[Line]| v.iter().filter(|l| seen(&l.pts)).map(|l| Line { width: l.width, pts: shift(&l.pts) }).collect();
        let (mut buildings, mut ids) = (Vec::new(), Vec::new());
        for (i, b) in self.buildings.iter().enumerate() {
            let c = b.center;
            if c.x >= x && c.x < x + w && c.y >= y && c.y < y + h {
                ids.push(i as u32);
                buildings.push(Building { poly: shift(&b.poly), center: p(c.x - x, c.y - y), ..b.clone() });
            }
        }
        let specials = self.specials.iter().filter_map(|&(i, a)| Some((ids.binary_search(&(i as u32)).ok()?, a))).collect();
        let mut out = Map {
            name: self.name.clone(),
            w,
            h,
            water: polys(&self.water),
            land: polys(&self.land),
            parks: polys(&self.parks),
            buildings,
            roads: lines(&self.roads),
            bridges: lines(&self.bridges),
            specials,
            stages: self.stages.iter().map(|q| shift(q)).collect(),
            elev: Elev::default(),
            city: true,
            full: Some(self.clone()),
            origin: p(x, y),
            window_of: stage,
            ids,
        };
        if !self.elev.h.is_empty() {
            let (cols, rows) = ((w / 20.0).ceil() as usize, (h / 20.0).ceil() as usize);
            let at = |i: usize| p(x + ((i % cols) as f32 + 0.5) * w / cols as f32, y + ((i / cols) as f32 + 0.5) * h / rows as f32);
            out.elev = Elev { cols, rows, h: (0..cols * rows).map(|i| self.ground(at(i))).collect(), credit: self.elev.credit.clone() };
        }
        out
    }

    /// Read a `zelev 1` file: credit, size, grid, then one line of heights per row.
    pub fn add_elev(&mut self, text: &str) -> Result<(), String> {
        let bad = || "not a valid zelev 1 file".to_string();
        let mut lines = text.lines();
        if lines.next() != Some("zelev 1") {
            return Err(bad());
        }
        let mut field = |tag: &str| lines.next().and_then(|l| l.strip_prefix(tag)).ok_or_else(bad);
        let credit = field("credit ")?.to_string();
        field("size ")?;
        let grid: Vec<usize> = field("grid ")?.split_ascii_whitespace().map(|s| s.parse().map_err(|_| bad())).collect::<Result<_, _>>()?;
        let [cols, rows] = grid[..] else { return Err(bad()) };
        let h: Vec<f32> = lines.flat_map(str::split_ascii_whitespace).map(|s| s.parse().map_err(|_| bad())).collect::<Result<_, _>>()?;
        if cols == 0 || rows == 0 || cols.checked_mul(rows) != Some(h.len()) || h.iter().any(|v| !v.is_finite()) {
            return Err(bad());
        }
        self.elev = Elev { cols, rows, h, credit };
        Ok(())
    }

    pub fn parse(text: &str) -> Result<Map, String> {
        let mut m = Map::default();
        let mut lines = text.lines();
        if lines.next() != Some("zmap 1") {
            return Err("not a zmap 1 file".into());
        }
        for (i, line) in lines.enumerate() {
            let (tag, rest) = line.split_once(' ').unwrap_or((line, ""));
            let bad = || format!("bad line {}", i + 2);
            if tag == "name" {
                m.name = rest.to_string();
                continue;
            }
            if tag.is_empty() {
                continue;
            }
            if tag == "Z" {
                m.city = true;
                continue;
            }
            if tag == "S" {
                // Unknown abilities are skipped so newer maps still load.
                let (key, index) = rest.split_once(' ').ok_or_else(bad)?;
                let index: usize = index.trim().parse().map_err(|_| bad())?;
                if let Some(a) = Ability::ALL.into_iter().find(|a| a.key() == key) {
                    m.specials.push((index, a));
                }
                continue;
            }
            let mut v: Vec<f32> = rest.split_ascii_whitespace().map(|s| s.parse().map_err(|_| bad())).collect::<Result<_, _>>()?;
            if v.iter().any(|x| !x.is_finite()) {
                return Err(bad());
            }
            if tag == "size" {
                if v.len() != 2 || !v.iter().all(|x| (50.0..=25000.0).contains(x)) {
                    return Err(bad());
                }
                (m.w, m.h) = (v[0], v[1]);
                continue;
            }
            let lead = if matches!(tag, "B" | "R" | "G") && !v.is_empty() { Some(v.remove(0)) } else { None };
            let pts: Vec<P> = v.chunks_exact(2).map(|c| p(c[0], c[1])).collect();
            match (tag, lead) {
                ("A", _) if pts.len() >= 3 => m.stages.push(pts),
                ("W", _) => m.water.push(pts),
                ("L", _) => m.land.push(pts),
                ("P", _) => m.parks.push(pts),
                ("B", Some(height)) if pts.len() >= 3 => {
                    let center = roof_point(&pts);
                    let area = area(&pts);
                    // The importer writes a guessed height as negative.
                    m.buildings.push(Building { height: height.abs(), unknown: height < 0.0, poly: pts, center, area });
                }
                ("R", Some(width)) => m.roads.push(Line { width, pts }),
                ("G", Some(width)) => m.bridges.push(Line { width, pts }),
                _ => return Err(bad()),
            }
        }
        if m.w == 0.0 {
            return Err("missing size".into());
        }
        if m.city && m.stages.is_empty() {
            return Err("a city map needs its limit as an A line".into());
        }
        if m.specials.iter().any(|s| s.0 >= m.buildings.len()) {
            return Err("S line points at a missing building".into());
        }
        Ok(m)
    }
}

fn bounds(v: &[P]) -> (P, P) {
    v.iter().fold((p(f32::MAX, f32::MAX), p(f32::MIN, f32::MIN)), |(a, b), q| (p(a.x.min(q.x), a.y.min(q.y)), p(b.x.max(q.x), b.y.max(q.y))))
}

/// The area centroid, or the building cell nearest to it when the centroid's cell is off the roof.
fn roof_point(poly: &[P]) -> P {
    // Coordinates relative to the first corner keep f32 precision.
    let o = poly[0];
    let (mut a, mut x, mut y) = (0.0, 0.0, 0.0);
    for i in 0..poly.len() {
        let (u, v) = (poly[i], poly[(i + 1) % poly.len()]);
        let k = (u.x - o.x) * (v.y - o.y) - (v.x - o.x) * (u.y - o.y);
        a += k;
        x += (u.x + v.x - 2.0 * o.x) * k;
        y += (u.y + v.y - 2.0 * o.y) * k;
    }
    let c = if a.abs() > 1e-3 { p(o.x + x / (3.0 * a), o.y + y / (3.0 * a)) } else { o };
    let mid = |v: f32| ((v / CELL).floor() + 0.5) * CELL;
    if point_in(poly, p(mid(c.x), mid(c.y))) {
        return c;
    }
    let (w, h) = poly.iter().fold((0.0f32, 0.0f32), |m, q| (m.0.max(q.x), m.1.max(q.y)));
    let mut best = c;
    let mut best_d = f32::MAX;
    fill_poly(poly, 1.0 / CELL, (w / CELL) as usize + 1, (h / CELL) as usize + 1, |x, y| {
        let q = p((x as f32 + 0.5) * CELL, (y as f32 + 0.5) * CELL);
        if q.dist(c) < best_d {
            (best, best_d) = (q, q.dist(c));
        }
    });
    best
}

/// Calls `f(x, y)` for every pixel of a `w`×`h` raster whose centre is inside the polygon.
pub fn fill_poly(poly: &[P], scale: f32, w: usize, h: usize, mut f: impl FnMut(usize, usize)) {
    if poly.len() < 3 {
        return;
    }
    let ymin = poly.iter().map(|q| q.y).fold(f32::MAX, f32::min) * scale;
    let ymax = poly.iter().map(|q| q.y).fold(f32::MIN, f32::max) * scale;
    let mut xs = Vec::new();
    for y in (ymin.max(0.0) as usize)..(ymax.max(0.0).ceil() as usize).min(h) {
        let cy = (y as f32 + 0.5) / scale;
        xs.clear();
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if (a.y <= cy) != (b.y <= cy) {
                xs.push((a.x + (cy - a.y) / (b.y - a.y) * (b.x - a.x)) * scale);
            }
        }
        xs.sort_by(f32::total_cmp);
        for s in xs.chunks_exact(2) {
            for x in ((s[0] - 0.5).ceil().max(0.0) as usize)..((s[1] - 0.5).ceil().max(0.0) as usize).min(w) {
                f(x, y);
            }
        }
    }
}

/// Calls `f(x, y)` for every pixel within `width / 2` of the polyline.
pub fn fill_line(pts: &[P], width: f32, scale: f32, w: usize, h: usize, mut f: impl FnMut(usize, usize)) {
    let r = (width * 0.5 * scale).max(0.75);
    for s in pts.windows(2) {
        let (ax, ay, bx, by) = (s[0].x * scale, s[0].y * scale, s[1].x * scale, s[1].y * scale);
        let (dx, dy) = (bx - ax, by - ay);
        let len2 = (dx * dx + dy * dy).max(1e-6);
        let x0 = (ax.min(bx) - r).max(0.0) as usize;
        let x1 = ((ax.max(bx) + r).max(0.0) as usize + 1).min(w);
        let y0 = (ay.min(by) - r).max(0.0) as usize;
        let y1 = ((ay.max(by) + r).max(0.0) as usize + 1).min(h);
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f32 + 0.5 - ax, y as f32 + 0.5 - ay);
                let t = ((px * dx + py * dy) / len2).clamp(0.0, 1.0);
                if (px - t * dx).powi(2) + (py - t * dy).powi(2) <= r * r {
                    f(x, y);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elevation_and_unknown_heights() {
        let mut m = Map::parse("zmap 1\nsize 100 100\nB -12 1 1 9 1 9 9\n").unwrap();
        assert!(m.buildings[0].unknown && m.buildings[0].height == 12.0);
        m.add_elev("zelev 1\ncredit X\nsize 100 100\ngrid 2 2\n0 10\n20 30\n").unwrap();
        assert_eq!((m.ground(p(25.0, 25.0)), m.ground(p(75.0, 25.0)), m.ground(p(50.0, 50.0))), (0.0, 10.0, 15.0));
        assert!(m.add_elev("zelev 1\ncredit X\nsize 1 1\ngrid 2 2\n0\n").is_err());
        for (map, elev) in [(include_str!("../maps/paris.map"), include_str!("../maps/paris.elev")), (include_str!("../maps/helsinki.map"), include_str!("../maps/helsinki.elev")), (include_str!("../maps/kotka.map"), include_str!("../maps/kotka.elev"))] {
            Map::parse(map).unwrap().add_elev(elev).unwrap();
        }
    }

    #[test]
    fn nobody_starts_in_a_sealed_courtyard() {
        // A block around a yard, as the importer writes it: outline, slit in, yard, slit out.
        let m = Map::parse("zmap 1\nsize 300 300\nB 9 30 30 270 30 270 270 30 270 30 30.2 90 90.2 90 210 210 210 210 90 90 90 30 30\n").unwrap();
        let g = crate::sim::Game::new(m, 500, 1);
        assert!(g.terrain[g.cell(p(150.0, 150.0))] == Terrain::Building, "a yard with no way out is closed");
        assert!(!g.civs.is_empty() && g.civs.iter().all(|c| !(c.pos.x > 30.0 && c.pos.x < 270.0 && c.pos.y > 30.0 && c.pos.y < 270.0)));
    }

    #[test]
    fn a_city_stage_loads_only_its_window() {
        let text = "zmap 1\nsize 6000 3000\nB 9 600 600 630 600 630 630\nB 9 5000 2000 5030 2000 5030 2030\nS police 1\nA 400 400 1000 400 1000 900 400 900\nA 0 0 6000 0 6000 3000 0 3000\nZ\n";
        let city = std::sync::Arc::new(Map::parse(text).unwrap());
        assert_eq!(city.stage_count(), 2);
        let w = city.window(1);
        assert!(w.w < 2500.0 && w.buildings.len() == 1 && w.specials.is_empty() && w.origin.x % CELL == 0.0);
        assert_eq!(w.stages[0][0], p(400.0 - w.origin.x, 400.0 - w.origin.y));
        let all = city.window(2);
        assert_eq!((all.w, all.h, all.buildings.len(), all.specials.len(), all.building_id(1)), (6000.0, 3000.0, 2, 1, 1));
        // The last stage is not widened to 16:9.
        let square = std::sync::Arc::new(Map::parse("zmap 1\nsize 6000 3000\nA 0 0 900 0 900 900\nA 1000 0 4000 0 4000 3000 1000 3000\nZ\n").unwrap());
        assert!(square.window(2).w < 3600.0);
    }

    #[test]
    fn roof_point_is_on_the_roof() {
        // L shape whose centroid is in the notch.
        let l = [p(0.0, 0.0), p(60.0, 0.0), p(60.0, 9.0), p(9.0, 9.0), p(9.0, 60.0), p(0.0, 60.0)];
        assert!(point_in(&l, roof_point(&l)));
    }
}
