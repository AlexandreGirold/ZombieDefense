//! OSM extract -> zombiedefense .map (zmap 1).
//!
//!   cargo run --release -- INPUT.osm.pbf "Name" OUTPUT.map [--crop west,south,east,north] [--focus lon,lat]
//!
//! --coarse shrinks a whole-city map (whole metres, fewer corners, no sheds or footpaths).
//! INPUT may also be plain .osm XML (openstreetmap.org "Export"). The result is always a 16:9 landscape window:
//! the largest one inside the data (or the --crop rectangle), centred on --focus if given.
//!
//! Getting a .pbf for another city: download a ready-made city extract from
//! https://download.bbbike.org/osm/bbbike/ (or draw your own rectangle at https://extract.bbbike.org/,
//! format "Protocolbuffer PBF"). Regional files from https://download.geofabrik.de/ can be cut down with
//!   osmium extract -b west,south,east,north region.osm.pbf -o city.osm.pbf
//! Keep it to a few km across; the whole bounding box of the file becomes the map.

use osmpbf::{BlobDecode, BlobReader, Element, ElementReader, RelMemberType};
use std::collections::{BTreeMap, HashMap, HashSet};

type Pt = (f64, f64); // metres, x east, y NORTH (flipped on output)
type Tags = HashMap<String, String>;
type Res<T> = Result<T, Box<dyn std::error::Error>>;

struct Way {
    refs: Vec<i64>,
    tags: Tags,
}

struct Relation {
    id: i64,
    tags: Tags,
    members: Vec<(i64, bool)>, // (way id, is inner)
}

#[derive(Default)]
struct Osm {
    nodes: HashMap<i64, (f64, f64)>, // lat, lon
    ways: BTreeMap<i64, Way>,
    relations: Vec<Relation>,
    /// Tagged points of interest: lat, lon, (rank, ability).
    pois: Vec<(f64, f64, (u8, &'static str))>,
    /// south, west, north, east from the file itself.
    bounds: Option<[f64; 4]>,
}

fn tags<'a>(it: impl Iterator<Item = (&'a str, &'a str)>) -> Tags {
    it.map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

/// Ability of a tagged thing; the lower rank wins when a building has several.
fn special(t: &Tags) -> Option<(u8, &'static str)> {
    let is = |k: &str, v: &[&str]| v.contains(&tag(t, k));
    let table = [
        (is("amenity", &["hospital", "clinic"]) || is("healthcare", &["hospital", "clinic", "urgent_care"]), "medic"),
        (
            is("aeroway", &["terminal", "aerodrome"]) || is("railway", &["station", "halt"]) || is("building", &["train_station"]) || is("public_transport", &["station"]),
            "evacuate",
        ),
        (is("aeroway", &["helipad", "heliport", "hangar"]), "airlift"),
        (is("amenity", &["police"]), "police"),
        (
            is("amenity", &["fuel"]) || is("shop", &["gas"]) || is("power", &["plant"]) || is("industrial", &["gas", "oil", "chemical", "refinery"]) || is("content", &["gas", "fuel", "oil", "propane"]),
            "explosive",
        ),
        (
            is("office", &["government", "telecommunication"]) || is("amenity", &["courthouse", "fire_station", "studio"]) || is("man_made", &["communications_tower"]),
            "radio",
        ),
        (is("amenity", &["townhall", "school", "community_centre", "university", "college"]), "broadcast"),
        (is("shop", &["sports", "outdoor"]) || is("military", &["armory"]), "supply"),
        (is("shop", &["weapons", "hunting"]) || !is("military", &["", "no"]) || is("building", &["military", "barracks"]) || is("landuse", &["military"]), "command"),
        (is("amenity", &["bank"]) || is("shop", &["hardware", "doityourself"]), "repair"),
        (is("shop", &["supermarket", "mall", "department_store", "convenience", "greengrocer"]), "budget"),
    ];
    table.iter().position(|r| r.0).map(|i| (i as u8, table[i].1))
}

fn node(osm: &mut Osm, id: i64, lat: f64, lon: f64, t: &Tags) {
    osm.nodes.insert(id, (lat, lon));
    osm.pois.extend(special(t).map(|a| (lat, lon, a)));
}

fn relation(osm: &mut Osm, id: i64, t: Tags, members: impl Iterator<Item = (i64, bool)>) {
    if t.get("type").is_some_and(|v| v == "multipolygon") {
        osm.relations.push(Relation { id, tags: t, members: members.collect() });
    }
}

fn load(path: &str) -> Res<Osm> {
    if path.ends_with(".osm") || path.ends_with(".xml") {
        return load_xml(&std::fs::read_to_string(path)?);
    }
    let mut osm = Osm::default();
    for blob in BlobReader::from_path(path)? {
        if let BlobDecode::OsmHeader(h) = blob?.decode()? {
            osm.bounds = h.bbox().map(|b| [b.bottom, b.left, b.top, b.right]);
            break;
        }
    }
    ElementReader::from_path(path)?.for_each(|e| match e {
        Element::Node(n) => {
            node(&mut osm, n.id(), n.lat(), n.lon(), &tags(n.tags()));
        }
        Element::DenseNode(n) => {
            node(&mut osm, n.id(), n.lat(), n.lon(), &tags(n.tags()));
        }
        Element::Way(w) => {
            osm.ways.insert(
                w.id(),
                Way {
                    refs: w.refs().collect(),
                    tags: tags(w.tags()),
                },
            );
        }
        Element::Relation(r) => {
            let members = r
                .members()
                .filter(|m| m.member_type == RelMemberType::Way)
                .map(|m| (m.member_id, m.role().is_ok_and(|role| role == "inner")));
            relation(&mut osm, r.id(), tags(r.tags()), members);
        }
    })?;
    Ok(osm)
}

fn load_xml(text: &str) -> Res<Osm> {
    let doc = roxmltree::Document::parse(text)?;
    let mut osm = Osm::default();
    for e in doc.root_element().children().filter(|e| e.is_element()) {
        let attr = |k: &str| e.attribute(k).ok_or_else(|| format!("<{}> without {k}", e.tag_name().name()));
        let kids = |name: &'static str| e.children().filter(move |c| c.has_tag_name(name));
        let t = tags(kids("tag").filter_map(|c| Some((c.attribute("k")?, c.attribute("v")?))));
        match e.tag_name().name() {
            "bounds" => osm.bounds = Some([attr("minlat")?.parse()?, attr("minlon")?.parse()?, attr("maxlat")?.parse()?, attr("maxlon")?.parse()?]),
            "node" => node(&mut osm, attr("id")?.parse()?, attr("lat")?.parse()?, attr("lon")?.parse()?, &t),
            "way" => {
                let refs = kids("nd").filter_map(|c| c.attribute("ref")?.parse().ok()).collect();
                osm.ways.insert(attr("id")?.parse()?, Way { refs, tags: t });
            }
            "relation" => {
                let members = kids("member")
                    .filter(|c| c.attribute("type") == Some("way"))
                    .filter_map(|c| Some((c.attribute("ref")?.parse().ok()?, c.attribute("role") == Some("inner"))));
                relation(&mut osm, attr("id")?.parse()?, t, members);
            }
            _ => {}
        }
    }
    Ok(osm)
}

/// south, west, north, east: from the file, else the dense area of the nodes.
fn data_bbox(osm: &Osm) -> Res<[f64; 4]> {
    if let Some(b) = osm.bounds {
        return Ok(b);
    }
    let mut lat: Vec<f64> = osm.nodes.values().map(|n| n.0).collect();
    let mut lon: Vec<f64> = osm.nodes.values().map(|n| n.1).collect();
    if lat.is_empty() {
        return Err("no nodes in input".into());
    }
    lat.sort_by(f64::total_cmp);
    lon.sort_by(f64::total_cmp);
    let k = lat.len() / 200; // drop stray far-away nodes
    let last = lat.len() - 1 - k;
    Ok([lat[k], lon[k], lat[last], lon[last]])
}

/// Largest 16:9 (in metres) window inside the bbox, centred on `focus` (lon, lat) as far as it fits.
fn window([s, w, n, e]: [f64; 4], focus: Option<(f64, f64)>) -> [f64; 4] {
    let kx = ((s + n) / 2.0).to_radians().cos(); // metres per degree, lon relative to lat
    let (width, height) = ((e - w) * kx, n - s);
    let dw = width.min(height * 16.0 / 9.0) / kx;
    let dh = height.min(width * 9.0 / 16.0);
    let (lon, lat) = focus.unwrap_or(((w + e) / 2.0, (s + n) / 2.0));
    let west = (lon - dw / 2.0).max(w).min(e - dw);
    let south = (lat - dh / 2.0).max(s).min(n - dh);
    [south, west, south + dh, west + dw]
}

/// Joins node-id chains end to end. Coastline is directed, so it must not be reversed.
fn stitch(parts: Vec<Vec<i64>>, reverse: bool) -> Vec<Vec<i64>> {
    let mut ends: HashMap<i64, Vec<usize>> = HashMap::new();
    for (i, p) in parts.iter().enumerate().filter(|(_, p)| p.len() > 1) {
        ends.entry(p[0]).or_default().push(i);
        if reverse {
            ends.entry(p[p.len() - 1]).or_default().push(i);
        }
    }
    let mut used = vec![false; parts.len()];
    // Directed chains must start at a head (nothing leads into it), else they get cut in two.
    let tails: HashSet<i64> = parts.iter().filter_map(|p| p.last().copied()).collect();
    let mut order: Vec<usize> = (0..parts.len()).filter(|&i| parts[i].len() > 1).collect();
    if !reverse {
        order.sort_by_key(|&i| tails.contains(&parts[i][0]));
    }
    let mut out = Vec::new();
    for i in order {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut chain = parts[i].clone();
        while chain[0] != chain[chain.len() - 1] {
            let end = chain[chain.len() - 1];
            let Some(&j) = ends.get(&end).and_then(|v| v.iter().find(|&&j| !used[j])) else {
                if reverse && chain[0] != end {
                    // try growing from the other end once
                    let start = chain[0];
                    if ends
                        .get(&start)
                        .is_some_and(|v| v.iter().any(|&j| !used[j]))
                    {
                        chain.reverse();
                        continue;
                    }
                }
                break;
            };
            used[j] = true;
            if parts[j][0] == end {
                chain.extend_from_slice(&parts[j][1..]);
            } else {
                chain.extend(parts[j].iter().rev().skip(1));
            }
        }
        out.push(chain);
    }
    out
}

/// Twice the signed area; positive = counter-clockwise (y north).
fn area2(p: &[Pt]) -> f64 {
    (0..p.len())
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum()
}

/// Joins each hole to the outline with a zero-width slit, so one polygon leaves the holes out.
fn cut_holes(mut out: Vec<Pt>, mut holes: Vec<Vec<Pt>>) -> Vec<Pt> {
    let side = |a: Pt, b: Pt, c: Pt| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let crosses = |a: Pt, b: Pt, p: &[Pt]| (0..p.len()).any(|i| {
        let (c, d) = (p[i], p[(i + 1) % p.len()]);
        // Also no corner lying on the slit, which the drawing cannot triangulate.
        let on = side(a, b, c).abs() < 0.5 && (c.0 - a.0) * (c.0 - b.0) + (c.1 - a.1) * (c.1 - b.1) < -0.01;
        on || side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
    });
    let turn = area2(&out).signum();
    while let Some(mut hole) = holes.pop() {
        if hole.first() == hole.last() {
            hole.pop();
        }
        if area2(&hole).signum() == turn {
            hole.reverse();
        }
        let d = |(i, j): (usize, usize)| (out[i].0 - hole[j].0).hypot(out[i].1 - hole[j].1);
        let mut pairs: Vec<(usize, usize)> = (0..out.len()).flat_map(|i| (0..hole.len()).map(move |j| (i, j))).collect();
        pairs.sort_by(|&a, &b| d(a).total_cmp(&d(b)));
        let clear = pairs.into_iter().find(|&(i, j)| !crosses(out[i], hole[j], &out) && !crosses(out[i], hole[j], &hole) && !holes.iter().any(|h| crosses(out[i], hole[j], h)));
        // No clear slit (broken data): the courtyard stays filled.
        let Some((i, j)) = clear else { continue };
        hole.rotate_left(j);
        // The way back runs a hair beside the way in: a truly simple polygon, which the drawing needs.
        let (a, b) = (out[i], hole[0]);
        let k = 0.2 * turn / (b.0 - a.0).hypot(b.1 - a.1).max(0.1);
        let beside = |q: Pt| (q.0 + (b.1 - a.1) * k, q.1 - (b.0 - a.0) * k);
        hole.push(beside(b));
        hole.push(beside(a));
        out.splice(i + 1..i + 1, hole);
    }
    out
}

/// Sutherland-Hodgman against the map rectangle.
fn clip_poly(mut p: Vec<Pt>, w: f64, h: f64) -> Vec<Pt> {
    for (x_axis, limit, sign) in [
        (true, 0.0, 1.0),
        (true, w, -1.0),
        (false, 0.0, 1.0),
        (false, h, -1.0),
    ] {
        let dist = |q: Pt| (if x_axis { q.0 } else { q.1 } - limit) * sign;
        let mut out = Vec::new();
        for i in 0..p.len() {
            let (a, b) = (p[(i + p.len() - 1) % p.len()], p[i]);
            let (da, db) = (dist(a), dist(b));
            if (da >= 0.0) != (db >= 0.0) {
                let t = da / (da - db);
                out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
            }
            if db >= 0.0 {
                out.push(b);
            }
        }
        p = out;
    }
    p
}

/// Liang-Barsky; the pieces of a polyline that lie inside the map.
fn clip_line(line: &[Pt], w: f64, h: f64) -> Vec<Vec<Pt>> {
    let mut pieces = Vec::new();
    let mut cur: Vec<Pt> = Vec::new();
    for s in line.windows(2) {
        let (a, b) = (s[0], s[1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
        for (p, q) in [(-dx, a.0), (dx, w - a.0), (-dy, a.1), (dy, h - a.1)] {
            if p == 0.0 {
                if q < 0.0 {
                    t1 = -1.0;
                }
            } else if p < 0.0 {
                t0 = t0.max(q / p);
            } else {
                t1 = t1.min(q / p);
            }
        }
        if t0 <= t1 {
            let start = (a.0 + dx * t0, a.1 + dy * t0);
            if cur
                .last()
                .is_some_and(|&l| (l.0 - start.0).hypot(l.1 - start.1) > 1e-6)
            {
                pieces.push(std::mem::take(&mut cur));
            }
            if cur.is_empty() {
                cur.push(start);
            }
            cur.push((a.0 + dx * t1, a.1 + dy * t1));
        }
        if t1 < 1.0 && !cur.is_empty() {
            pieces.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        pieces.push(cur);
    }
    pieces
}

fn nearest_edge(p: Pt, w: f64, h: f64) -> Pt {
    [
        (p.0, (0.0, p.1)),
        (w - p.0, (w, p.1)),
        (p.1, (p.0, 0.0)),
        (h - p.1, (p.0, h)),
    ]
    .into_iter()
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .unwrap()
    .1
}

/// Position clockwise along the map border, 0..4 from the top-left corner.
fn border_t(p: Pt, w: f64, h: f64) -> f64 {
    [
        ((p.1 - h).abs(), p.0 / w),
        ((p.0 - w).abs(), 1.0 + (h - p.1) / h),
        (p.1.abs(), 2.0 + (w - p.0) / w),
        (p.0.abs(), 3.0 + p.1 / h),
    ]
    .into_iter()
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .unwrap()
    .1
}

fn corners(w: f64, h: f64) -> [(f64, Pt); 4] {
    [
        (0.0, (0.0, h)),
        (1.0, (w, h)),
        (2.0, (w, 0.0)),
        (3.0, (0.0, 0.0)),
    ]
}

/// Extracts cut at their bbox drop the nodes outside it, leaving gaps (None) in ways.
/// Splits a way at the gaps; `closed` ways are rotated first so a run does not get cut at the seam.
fn runs(mut pts: Vec<Option<Pt>>, closed: bool) -> Vec<Vec<Pt>> {
    if closed {
        if let Some(gap) = pts.iter().position(Option::is_none) {
            pts.pop();
            pts.rotate_left(gap);
        }
    }
    pts.split(Option::is_none)
        .filter(|r| !r.is_empty())
        .map(|r| r.iter().flatten().copied().collect())
        .collect()
}

/// Polygon outline with gaps: leave the map at the nearest edge, follow the border, come back.
/// shortcut: takes the shorter way round, wrong if a shape wraps more than half the border.
fn ring(pts: Vec<Option<Pt>>, w: f64, h: f64) -> Vec<Pt> {
    if pts.iter().all(Option::is_some) {
        return pts.into_iter().flatten().collect();
    }
    let parts = runs(pts, true);
    let mut out = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        out.extend_from_slice(part);
        let a = nearest_edge(part[part.len() - 1], w, h);
        let b = nearest_edge(parts[(i + 1) % parts.len()][0], w, h);
        let (from, to) = (border_t(a, w, h), border_t(b, w, h));
        let clockwise = (to - from).rem_euclid(4.0) <= 2.0;
        let ahead = |t: f64| {
            if clockwise {
                (t - from).rem_euclid(4.0)
            } else {
                (from - t).rem_euclid(4.0)
            }
        };
        let mut passed: Vec<_> = corners(w, h)
            .into_iter()
            .filter(|c| ahead(c.0) > 0.0 && ahead(c.0) < ahead(to))
            .collect();
        passed.sort_by(|x, y| ahead(x.0).total_cmp(&ahead(y.0)));
        out.push(a);
        out.extend(passed.iter().map(|c| c.1));
        out.push(b);
    }
    out
}

/// Coastline chains (water on the right of the way direction) -> (water polygons, island polygons).
/// `closed` marks rings, whose last point repeats the first.
fn coast_polys(chains: Vec<(Vec<Pt>, bool)>, w: f64, h: f64) -> (Vec<Vec<Pt>>, Vec<Vec<Pt>>) {
    let inside = |p: Pt| p.0 >= 0.0 && p.0 <= w && p.1 >= 0.0 && p.1 <= h;
    let (mut water, mut land, mut segs) = (Vec::new(), Vec::new(), Vec::new());
    for (mut pts, closed) in chains {
        if closed {
            pts.pop();
            match pts.iter().position(|&p| !inside(p)) {
                None => {
                    if area2(&pts) > 0.0 {
                        land.push(pts)
                    } else {
                        water.push(pts)
                    }
                    continue;
                }
                Some(out) => {
                    pts.rotate_left(out);
                    pts.push(pts[0]);
                }
            }
        } else {
            // broken coastline: run dangling ends out to the nearest edge
            if inside(pts[0]) {
                pts.insert(0, nearest_edge(pts[0], w, h));
            }
            if inside(pts[pts.len() - 1]) {
                pts.push(nearest_edge(pts[pts.len() - 1], w, h));
            }
        }
        segs.extend(clip_line(&pts, w, h).into_iter().filter(|s| s.len() > 1));
    }

    let corners = corners(w, h);
    let mut used = vec![false; segs.len()];
    for first in 0..segs.len() {
        if used[first] {
            continue;
        }
        let mut poly: Vec<Pt> = Vec::new();
        let mut i = first;
        while !used[i] {
            used[i] = true;
            poly.extend_from_slice(&segs[i]);
            let end = border_t(*segs[i].last().unwrap(), w, h);
            let ahead = |t: f64| (t - end).rem_euclid(4.0);
            // walk clockwise (water on the right) to the next place a coastline enters
            i = (0..segs.len())
                .filter(|&j| !used[j] || j == first)
                .min_by(|&a, &b| {
                    ahead(border_t(segs[a][0], w, h)).total_cmp(&ahead(border_t(segs[b][0], w, h)))
                })
                .unwrap();
            let gap = ahead(border_t(segs[i][0], w, h));
            let mut passed: Vec<_> = corners
                .iter()
                .filter(|c| ahead(c.0) > 0.0 && ahead(c.0) < gap)
                .collect();
            passed.sort_by(|a, b| ahead(a.0).total_cmp(&ahead(b.0)));
            poly.extend(passed.iter().map(|c| c.1));
        }
        water.push(poly);
    }
    if !land.is_empty() && water.is_empty() {
        water.push(corners.iter().map(|c| c.1).collect()); // only islands: everything else is sea
    }
    (water, land)
}

fn tag<'a>(t: &'a Tags, k: &str) -> &'a str {
    t.get(k).map_or("", String::as_str)
}

fn road_width(highway: &str) -> f64 {
    match highway.trim_end_matches("_link") {
        "motorway" => 14.0,
        "trunk" => 12.0,
        "primary" => 11.0,
        "secondary" => 9.0,
        "tertiary" => 8.0,
        "residential" | "unclassified" | "living_street" | "pedestrian" => 6.0,
        "service" => 4.0,
        "cycleway" => 2.5,
        "footway" | "steps" => 2.0,
        "path" => 1.5,
        _ => 3.0,
    }
}

/// Metres; negative when the data has none and this is a guess from the building type.
fn building_height(t: &Tags) -> f64 {
    for (key, scale) in [("height", 1.0), ("building:levels", 3.0)] {
        let v = tag(t, key).trim_start();
        let num: String = v
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if let Ok(n) = num.parse::<f64>() {
            if n > 0.0 && n * scale < 500.0 {
                return n * scale;
            }
        }
    }
    -match tag(t, "building") {
        "garage" | "garages" | "shed" | "hut" | "roof" => 3.0,
        "house" | "detached" | "terrace" | "bungalow" => 7.0,
        "industrial" | "warehouse" => 8.0,
        "apartments" | "residential" => 15.0,
        "commercial" | "office" | "hotel" | "public" => 18.0,
        "church" | "cathedral" => 20.0,
        _ => 12.0,
    }
}

/// 'W' water, 'B' building, 'P' green, or nothing.
fn area_kind(t: &Tags) -> Option<char> {
    let underground = tag(t, "location") == "underground" || tag(t, "layer").starts_with('-');
    if tag(t, "natural") == "water"
        || tag(t, "waterway") == "riverbank"
        || matches!(tag(t, "landuse"), "reservoir" | "basin")
    {
        (!underground && matches!(tag(t, "tunnel"), "" | "no")).then_some('W')
    } else if !matches!(tag(t, "building"), "" | "no") {
        (!underground).then_some('B')
    } else if matches!(
        tag(t, "leisure"),
        "park" | "garden" | "pitch" | "playground"
    ) || matches!(
        tag(t, "landuse"),
        "grass" | "forest" | "meadow" | "recreation_ground" | "village_green" | "cemetery"
    ) || matches!(tag(t, "natural"), "wood" | "scrub" | "heath" | "grassland")
    {
        Some('P')
    } else {
        None
    }
}

/// Formats one output line; None if too little is left after rounding.
/// `--coarse` (a whole city): whole metres, fewer corners, no sheds or footpaths.
static COARSE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const SIMPLIFY: f64 = 1.5;
const SHED: f64 = 60.0;

fn coarse() -> bool {
    COARSE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Douglas-Peucker: drops points within SIMPLIFY metres of the line kept.
fn simplify(p: &[Pt]) -> Vec<Pt> {
    if p.len() < 3 {
        return p.to_vec();
    }
    let (a, b) = (p[0], p[p.len() - 1]);
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy);
    let off = |q: Pt| {
        if len < 1e-9 {
            (q.0 - a.0).hypot(q.1 - a.1)
        } else {
            ((q.0 - a.0) * dy - (q.1 - a.1) * dx).abs() / len
        }
    };
    let (k, far) = (1..p.len() - 1).map(|i| (i, off(p[i]))).fold((0, 0.0), |m, v| if v.1 > m.1 { v } else { m });
    if far <= SIMPLIFY {
        return vec![a, b];
    }
    let mut out = simplify(&p[..=k]);
    out.pop();
    out.extend(simplify(&p[k..]));
    out
}

fn item(prefix: String, pts: &[Pt], h: f64, line: bool) -> Option<String> {
    let scale = if coarse() { 1.0 } else { 10.0 };
    let r = |v: f64| (v * scale).round() / scale + 0.0; // + 0.0 turns -0 into 0
    let kept;
    let pts = if coarse() && pts.len() > 3 {
        let mut ring = pts.to_vec();
        if !line {
            ring.push(pts[0]);
        }
        kept = simplify(&ring);
        &kept[..]
    } else {
        pts
    };
    let mut txt: Vec<String> = pts
        .iter()
        .map(|p| format!("{} {}", r(p.0), r(h - p.1)))
        .collect();
    txt.dedup();
    if !line && txt.len() > 1 && txt[0] == txt[txt.len() - 1] {
        txt.pop();
    }
    (txt.len() >= if line { 2 } else { 3 }).then(|| format!("{prefix} {}", txt.join(" ")))
}

/// Area of a written `B <height> x y ...` line.
fn line_area(line: &str) -> f64 {
    let v: Vec<f64> = line.split(' ').skip(2).filter_map(|x| x.parse().ok()).collect();
    area2(&v.chunks_exact(2).map(|c| (c[0], c[1])).collect::<Vec<_>>()).abs() / 2.0
}

fn convert(osm: &Osm, name: &str, [s, west, n, e]: [f64; 4]) -> String {
    let ky = 111_320.0;
    let kx = ky * ((s + n) / 2.0).to_radians().cos();
    let (w, h) = ((e - west) * kx, (n - s) * ky);
    let xy = |refs: &[i64]| -> Vec<Option<Pt>> {
        refs.iter()
            .map(|id| {
                osm.nodes
                    .get(id)
                    .map(|&(lat, lon)| ((lon - west) * kx, (lat - s) * ky))
            })
            .collect()
    };
    // output lines by kind, in draw order
    let mut out: [(char, Vec<String>); 6] = ['W', 'L', 'P', 'B', 'R', 'G'].map(|k| (k, Vec::new()));
    // one entry per B line: the ability from the building's own tags
    let mut own: Vec<Option<(u8, &str)>> = Vec::new();
    let mut push = |kind: char, line: Option<String>, t: Option<&Tags>| {
        let line = line.filter(|l| kind != 'B' || !coarse() || t.and_then(special).is_some() || line_area(l) >= SHED);
        if kind == 'B' && line.is_some() {
            own.push(t.and_then(special));
        }
        out.iter_mut().find(|o| o.0 == kind).unwrap().1.extend(line)
    };
    let polygon = |prefix: String, pts: Vec<Pt>| item(prefix, &clip_poly(pts, w, h), h, false);
    let outline = |prefix: String, refs: &[i64]| polygon(prefix, ring(xy(refs), w, h));
    let prefix = |kind: char, t: &Tags, _id: i64| match kind {
        'B' => format!("B {}", building_height(t)),
        k => k.to_string(),
    };
    let closed = |r: &[i64]| r.len() > 3 && r[0] == r[r.len() - 1];

    // An outline drawn again as a building of its own would fill its courtyard back in.
    let holed: HashSet<i64> = osm
        .relations
        .iter()
        .filter(|r| area_kind(&r.tags) == Some('B') && r.members.iter().any(|m| m.1))
        .flat_map(|r| r.members.iter().filter(|m| !m.1).map(|m| m.0))
        .collect();
    let mut coast = Vec::new();
    for (&id, way) in &osm.ways {
        let t = &way.tags;
        if tag(t, "natural") == "coastline" {
            coast.push(way.refs.clone());
        }
        let hw = tag(t, "highway");
        if !matches!(
            hw,
            "" | "proposed" | "construction" | "platform" | "corridor" | "elevator"
        ) && matches!(tag(t, "tunnel"), "" | "no" | "building_passage")
            && tag(t, "indoor") != "yes"
            && !(coarse() && matches!(hw, "footway" | "path" | "cycleway" | "steps") && matches!(tag(t, "bridge"), "" | "no"))
        {
            let kind = if matches!(tag(t, "bridge"), "" | "no") {
                'R'
            } else {
                'G'
            };
            let pts = xy(&way.refs);
            let last = pts.len().saturating_sub(1);
            let (cut_start, cut_end) = (pts.first() == Some(&None), pts.get(last) == Some(&None));
            let parts = runs(pts, false);
            for (i, mut part) in parts.iter().cloned().enumerate() {
                // carry a cut road on to the map edge, but only if the edge is close: no long made-up roads
                let edge = |p: Pt| {
                    Some(nearest_edge(p, w, h)).filter(|e| (e.0 - p.0).hypot(e.1 - p.1) < 50.0)
                };
                if i > 0 || cut_start {
                    if let Some(e) = edge(part[0]) {
                        part.insert(0, e);
                    }
                }
                if i + 1 < parts.len() || cut_end {
                    part.extend(edge(part[part.len() - 1]));
                }
                for piece in clip_line(&part, w, h) {
                    push(
                        kind,
                        item(format!("{kind} {}", road_width(hw)), &piece, h, true),
                        None,
                    );
                }
            }
        }
        if let Some(kind) = area_kind(t).filter(|&k| k != 'B' || !holed.contains(&id)) {
            if closed(&way.refs) && !(!hw.is_empty() && tag(t, "area") != "yes") {
                push(kind, outline(prefix(kind, t, id), &way.refs), Some(t));
            }
        }
    }
    for rel in &osm.relations {
        let Some(kind) = area_kind(&rel.tags) else {
            continue;
        };
        let rings = |inner: bool| {
            let parts = rel.members.iter().filter(|m| m.1 == inner).filter_map(|m| osm.ways.get(&m.0));
            // rings left open by the extract's edge are closed with a straight line
            stitch(parts.map(|p| p.refs.clone()).collect(), true)
        };
        // Courtyards are cut into the outline, so they stay open ground.
        let mut holes: Vec<Vec<Pt>> = Vec::new();
        if kind == 'B' {
            holes = rings(true).iter().map(|r| clip_poly(ring(xy(r), w, h), w, h)).filter(|p| area2(p).abs() > 100.0).collect();
        }
        for refs in rings(false) {
            let mut pts = clip_poly(ring(xy(&refs), w, h), w, h);
            if pts.len() > 2 {
                let mine: Vec<Vec<Pt>> = holes.iter().filter(|c| contains(&pts, c[0])).cloned().collect();
                pts = cut_holes(pts, mine);
            }
            push(kind, item(prefix(kind, &rel.tags, rel.id), &pts, h, false), Some(&rel.tags));
        }
        if kind == 'W' {
            for refs in rings(true) {
                push('L', outline("L".into(), &refs), None);
            }
        }
    }

    let mut chains = Vec::new();
    for c in stitch(coast, false) {
        let (pts, is_ring) = (xy(&c), c[0] == c[c.len() - 1]);
        if pts.iter().all(Option::is_some) {
            chains.push((pts.into_iter().flatten().collect(), is_ring));
        } else {
            chains.extend(
                runs(pts, is_ring)
                    .into_iter()
                    .filter(|r| r.len() > 1)
                    .map(|r| (r, false)),
            );
        }
    }
    let (water, land) = coast_polys(chains, w, h);
    for p in water {
        push('W', polygon("W".into(), p), None);
    }
    for p in land {
        push('L', polygon("L".into(), p), None);
    }

    let r = |v: f64| (v * 10.0).round() / 10.0;
    let mut text = format!("zmap 1\nname {name}\nsize {} {}\n", r(w), r(h));
    for line in out.iter().flat_map(|o| &o.1) {
        text.push_str(line);
        text.push('\n');
    }
    // S <ability> <index of the B line>: own tags first, else the best POI inside the footprint.
    let pois: Vec<(Pt, (u8, &str))> = osm.pois.iter().map(|&(lat, lon, a)| (((lon - west) * kx, h - (lat - s) * ky), a)).collect();
    let buildings = &out.iter().find(|o| o.0 == 'B').unwrap().1;
    for (i, (line, own)) in buildings.iter().zip(own).enumerate() {
        let v: Vec<f64> = line.split(' ').skip(2).filter_map(|x| x.parse().ok()).collect();
        let poly: Vec<Pt> = v.chunks_exact(2).map(|c| (c[0], c[1])).collect();
        let found = own.or_else(|| pois.iter().filter(|p| contains(&poly, p.0)).map(|p| p.1).min());
        if let Some((_, ability)) = found {
            text.push_str(&format!("S {ability} {i}\n"));
        }
    }
    text
}

fn contains(poly: &[Pt], q: Pt) -> bool {
    let mut inside = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a.1 <= q.1) != (b.1 <= q.1) && q.0 < a.0 + (q.1 - a.1) / (b.1 - a.1) * (b.0 - a.0) {
            inside = !inside;
        }
    }
    inside
}

fn numbers<const N: usize>(s: &str) -> Res<[f64; N]> {
    let v = s.split(',').map(|x| x.trim().parse::<f64>()).collect::<Result<Vec<_>, _>>()?;
    let v: [f64; N] = v.try_into().map_err(|_| format!("expected {N} numbers: {s}"))?;
    if v.iter().any(|x| !x.is_finite()) {
        return Err("numbers must be finite".into());
    }
    Ok(v)
}

fn main() -> Res<()> {
    let usage = "usage: import_osm INPUT.osm[.pbf] \"Name\" OUTPUT.map [--crop west,south,east,north] [--focus lon,lat] [--coarse]";
    let (mut args, mut crop, mut focus) = (Vec::new(), None, None);
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--crop" => {
                let [w, s, e, n] = numbers(&it.next().ok_or(usage)?)?;
                if w >= e || s >= n {
                    return Err("--crop must be west,south,east,north".into());
                }
                crop = Some([s, w, n, e]);
            }
            "--focus" => focus = Some(numbers(&it.next().ok_or(usage)?)?.into()),
            "--coarse" => COARSE.store(true, std::sync::atomic::Ordering::Relaxed),
            _ => args.push(a),
        }
    }
    let [input, name, output] = args.as_slice() else {
        return Err(usage.into());
    };
    let osm = load(input)?;
    let area = match crop {
        Some(c) => c,
        None => data_bbox(&osm)?,
    };
    let bbox = window(area, focus.map(|[lon, lat]: [f64; 2]| (lon, lat)));
    println!("area (west,south,east,north): {:.5},{:.5},{:.5},{:.5}", bbox[1], bbox[0], bbox[3], bbox[2]);
    std::fs::write(
        output,
        convert(&osm, &name.replace(['\n', '\r'], " "), bbox),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sea(pts: &[Pt]) -> Vec<Pt> {
        coast_polys(vec![(pts.to_vec(), false)], 10.0, 10.0)
            .0
            .remove(0)
    }

    #[test]
    fn coastline_water_is_on_the_right() {
        let south = sea(&[(-1.0, 5.0), (11.0, 5.0)]);
        assert_eq!(area2(&south), -100.0);
        assert!(south.iter().all(|p| p.1 <= 5.0));
        let north = sea(&[(11.0, 5.0), (-1.0, 5.0)]);
        assert!(north.iter().all(|p| p.1 >= 5.0));
    }

    #[test]
    fn lone_island_is_surrounded_by_sea() {
        let ring = vec![(2.0, 2.0), (8.0, 2.0), (8.0, 8.0), (2.0, 2.0)];
        let (water, land) = coast_polys(vec![(ring, true)], 10.0, 10.0);
        assert_eq!((land.len(), area2(&water[0]).abs()), (1, 200.0));
    }

    #[test]
    fn gaps_follow_the_border() {
        // corner lake: the two nodes outside the map are missing
        let lake = ring(
            vec![
                Some((2.0, 9.0)),
                Some((2.0, 7.0)),
                Some((1.0, 7.0)),
                None,
                None,
                Some((2.0, 9.0)),
            ],
            10.0,
            10.0,
        );
        assert!(
            lake.contains(&(0.0, 7.0))
                && lake.contains(&(2.0, 10.0))
                && lake.contains(&(0.0, 10.0))
        );
    }

    #[test]
    fn stitching_and_clipping() {
        assert_eq!(
            stitch(vec![vec![2, 3], vec![1, 2]], false),
            vec![vec![1, 2, 3]]
        );
        assert_eq!(
            stitch(vec![vec![1, 2], vec![3, 2], vec![3, 1]], true),
            vec![vec![1, 2, 3, 1]]
        );
        assert_eq!(
            clip_line(&[(-5.0, 5.0), (15.0, 5.0)], 10.0, 10.0),
            vec![vec![(0.0, 5.0), (10.0, 5.0)]]
        );
    }

    #[test]
    fn xml_poi_inside_a_building_makes_it_special() {
        let osm = load_xml(
            r#"<osm><bounds minlat="0" minlon="0" maxlat="0.001" maxlon="0.002"/>
            <node id="1" lat="0.0002" lon="0.0002"/><node id="2" lat="0.0002" lon="0.0008"/>
            <node id="3" lat="0.0008" lon="0.0008"/><node id="4" lat="0.0008" lon="0.0002"/>
            <node id="5" lat="0.0005" lon="0.0005"><tag k="amenity" v="police"/></node>
            <way id="9"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="building" v="yes"/></way></osm>"#,
        )
        .unwrap();
        let map = convert(&osm, "x", data_bbox(&osm).unwrap());
        assert!(map.ends_with("\nS police 0\n"), "{map}");
    }

    #[test]
    fn a_courtyard_stays_open() {
        let square = |a: f64, b: f64| vec![(a, a), (b, a), (b, b), (a, b)];
        let cut = cut_holes(square(0.0, 10.0), vec![square(2.0, 4.0), square(6.0, 8.0)]);
        assert!(!contains(&cut, (3.0, 3.0)) && !contains(&cut, (7.0, 7.0)) && contains(&cut, (5.0, 1.0)));
        assert!((area2(&cut).abs() - 2.0 * (100.0 - 8.0)).abs() < 5.0);
    }

    #[test]
    fn simplify_keeps_corners() {
        let l = [(0.0, 0.0), (5.0, 0.4), (10.0, 0.0), (10.0, 10.0)];
        assert_eq!(simplify(&l), vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]);
    }

    #[test]
    fn window_is_wide() {
        let [s, w, n, e] = window([0.0, 0.0, 0.09, 0.016], Some((0.0, 0.09)));
        assert!(((e - w) / (n - s) - 16.0 / 9.0).abs() < 1e-3);
        assert!((n - 0.09).abs() < 1e-9 && w == 0.0);
    }
}
