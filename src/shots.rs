//! `--shots DIR`: build a plan through the sim API, play it without input, save screenshots and timings.

use crate::map::{p, point_in, Terrain, P};
use crate::sim::{Game, Kind, Order, Phase};
use crate::view::Cam;
use crate::{Action, App, Tool};
use macroquad::prelude::*;
use std::time::Instant;

/// An outline as a player would draw it: twelve corners around `c`, each pulled onto a nearby street
/// or river bank, so the edges run at angles.
fn outline(g: &Game, c: P, r: f32) -> Vec<P> {
    let corners = || g.map.water.iter().flatten().chain(g.map.roads.iter().flat_map(|l| &l.pts));
    (0..12)
        .map(|i| {
            let a = i as f32 * std::f32::consts::TAU / 12.0;
            let want = p(c.x + r * a.cos(), c.y + r * a.sin());
            // Within a quarter of the radius the corners cannot swap places.
            corners().copied().filter(|q| q.dist(want) < r * 0.25).min_by(|a, b| a.dist(want).total_cmp(&b.dist(want))).unwrap_or(want)
        })
        .collect()
}

/// Safe zone on the biggest affordable crowd, then guns, a gate, an evacuation corridor and traps.
fn plan(g: &mut Game) -> Result<P, String> {
    let mut best: Option<(usize, P, f32)> = None;
    for i in (0..g.civs.len()).step_by(40) {
        let c = g.civs[i].pos;
        for half in [100.0, 140.0, 180.0] {
            // The cheap checks first: drawing the outline searches every street corner.
            if !g.outbreaks.iter().all(|o| o.dist(c) > half + 120.0) {
                continue;
            }
            let poly = outline(g, c, half);
            let (cost, land, _) = g.quote_wall(&poly, true);
            let inside = poly.iter().all(|&q| g.playable(g.cell(q)));
            if !inside || cost > 1400 || land / g.walkable_land > 0.28 {
                continue;
            }
            let mut n = g.civs.iter().filter(|v| point_in(&poly, v.pos)).count();
            // A river bank makes the better picture.
            if g.map.water.iter().flatten().any(|q| q.dist(c) < half * 1.2) {
                n *= 3;
            }
            if best.map_or(true, |b| n > b.0) {
                best = Some((n, c, half));
            }
        }
    }
    let (_, c, half) = best.ok_or("no affordable safe zone on this map")?;
    let poly = outline(g, c, half);
    g.add_wall(poly.clone(), true)?;

    // Gate: first spot on the outline that takes one.
    let gate = (0..poly.len()).flat_map(|side| (1..10).map(move |i| (side, i))).find_map(|(side, i)| {
        let (a, b) = (poly[side], poly[(side + 1) % poly.len()]);
        let t = i as f32 / 10.0;
        let q = p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        (g.terrain[g.cell(q)] == Terrain::Ground && g.add_gate(q).is_ok()).then(|| g.gates.last().unwrap().at)
    });
    if let Some(gate) = gate {
        // Evacuate the nearest crowd outside the walls.
        let crowd = g.civs.iter().map(|v| v.pos).filter(|q| g.inside[g.cell(*q)] == 0 && q.dist(gate) > 90.0).min_by(|a, b| a.dist(gate).total_cmp(&b.dist(gate)));
        if let Some(from) = crowd {
            let _ = g.add_goal(Order::Corridor, from, gate);
        }
    }

    // Roofs inside the walls, nearest to the threat first.
    let threat = g.outbreaks.iter().copied().min_by(|a, b| a.dist(c).total_cmp(&b.dist(c))).unwrap_or(c);
    let mut roofs: Vec<P> = g.map.buildings.iter().map(|b| b.center).filter(|&q| g.inside[g.cell(q)] > 0).collect();
    roofs.sort_by(|a, b| a.dist(threat).total_cmp(&b.dist(threat)));
    let mut roofs = roofs.into_iter();
    for kind in [Kind::Turret, Kind::Mortar, Kind::Sniper] {
        for q in roofs.by_ref() {
            if g.place(kind, q).is_ok() {
                break;
            }
        }
    }
    let mut guns = 0;
    for q in roofs {
        if guns < 6 && g.cash > 250 && g.place(Kind::Garrison, q).is_ok() {
            guns += 1;
        }
    }
    // Traps on the way in from the closest outbreak.
    let d = threat.dist(c).max(1.0);
    let towards = |dist: f32| p(c.x + (threat.x - c.x) / d * dist, c.y + (threat.y - c.y) / d * dist);
    for i in 0..3 {
        let _ = g.place(Kind::Mine, towards(half * 1.25 + i as f32 * 9.0));
    }
    for i in 0..15 {
        let _ = g.place(Kind::Spikes, towards(half * 1.1 + i as f32 * 3.0));
    }
    Ok(c)
}

/// Median frame time of the same frozen scene, held still and while panning.
async fn bench(app: &mut App, label: &str) {
    let cam = app.cam;
    let mut out = String::new();
    for quality in [2, 1, 0] {
        let mut ms = [0.0; 2];
        for (pan, ms) in ms.iter_mut().enumerate() {
            let mut frames = Vec::new();
            app.cam = crate::view::Cam { quality, ..cam };
            for i in 0..30 {
                app.cam.center.x = cam.center.x + (pan * (i % 2)) as f32;
                let t = Instant::now();
                app.draw();
                next_frame().await;
                frames.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            frames.sort_by(f64::total_cmp);
            *ms = frames[frames.len() / 2];
        }
        out += &format!("  {} {:.1} (panning {:.1})", crate::QUALITY[quality as usize], ms[0], ms[1]);
    }
    app.cam = cam;
    println!("bench {label}, ms:{out}");
}

async fn shot(app: &mut App, dir: &str, name: &str) -> Result<(), String> {
    // export_png panics on a bad path, so check the file is writable first.
    let path = format!("{dir}/{name}.png");
    std::fs::File::create(&path).map_err(|e| format!("cannot write {path}: {e}"))?;
    app.draw();
    get_screen_data().export_png(&path);
    next_frame().await;
    Ok(())
}

/// A battle seen from as far out as the view goes.
async fn far(app: &mut App, dir: &str) -> Result<(), String> {
    let near = app.cam;
    plan(&mut app.game)?;
    app.act(Action::Ready);
    while app.game.phase == Phase::Battle && app.game.time < 25.0 {
        app.game.step();
        app.game.fx.clear();
    }
    let crowd = (app.game.zombies.len(), app.game.civs.len());
    bench(app, "start view").await;
    app.cam.zoom = 0.0;
    app.cam.clamp(app.game.map.w, app.game.map.h);
    app.update(0.05);
    bench(app, "whole map").await;
    for _ in 0..2 {
        app.draw();
        crate::model_shots::save(dir, "far")?;
        next_frame().await;
    }
    println!("{} zombies, {} civilians, zoom {:.2} (start {:.2})", crowd.0, crowd.1, app.cam.zoom, near.zoom);
    Ok(())
}

/// `--growth DIR`: pictures and frame times of the way through every stage of the map.
pub async fn growth(app: &mut App, dir: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {dir}: {e}"))?;
    let dt = 1.0 / 30.0;
    for _ in 0..3 {
        app.draw();
        next_frame().await;
    }
    app.open_city();
    loop {
        let (mut clock, mut worst, mut all, mut frames) = (0.0f32, 0.0f64, 0.0, 0);
        while app.growth.is_some() {
            let t = Instant::now();
            app.input(dt);
            app.update(dt);
            app.draw();
            // In step with the clock below, whatever this machine's speed.
            if frames % 10 == 0 {
                crate::model_shots::save(dir, &format!("stage{}_{clock:.1}s", app.game.stage))?;
            }
            app.turn_page(dt);
            next_frame().await;
            if frames % 10 != 0 {
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                (worst, all) = (f64::max(worst, ms), all + ms);
            }
            (clock, frames) = (clock + dt, frames + 1);
        }
        println!("stage {}: {clock:.1} s, {:.1} ms a frame, worst {worst:.1}", app.game.stage, all / (frames - frames / 10) as f64);
        for name in ["fade", "after"] {
            app.draw();
            crate::model_shots::save(dir, &format!("stage{}_{name}", app.game.stage))?;
            for _ in 0..12 {
                app.turn_page(dt);
            }
            next_frame().await;
        }
        let near = app.cam;
        app.cam.zoom = 0.0;
        app.cam.clamp(app.game.map.w, app.game.map.h);
        app.draw();
        crate::model_shots::save(dir, &format!("stage{}_whole_map", app.game.stage))?;
        next_frame().await;
        app.cam = near;
        if app.game.stage == app.game.stage_count() {
            return far(app, dir).await;
        }
        app.game.phase = Phase::Won;
        for _ in 0..5 {
            app.update(dt);
            app.draw();
            let t = Instant::now();
            app.turn_page(dt);
            println!("  prepared in {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
            next_frame().await;
        }
        app.draw();
        crate::model_shots::save(dir, &format!("stage{}_won", app.game.stage))?;
        app.act(Action::NextStage);
        app.turn_page(dt);
        next_frame().await;
    }
}

pub async fn run(app: &mut App, dir: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {dir}: {e}"))?;
    next_frame().await;
    // The same outbreaks every run, so timings compare.
    app.game.randomize_outbreaks(7);
    app.update(0.0);
    // The font atlas fills on first use; the first frames have garbled text.
    for _ in 0..3 {
        app.draw();
        next_frame().await;
    }
    shot(app, dir, "first").await?;
    let zone = plan(&mut app.game)?;
    app.update(0.0);
    println!("plan: cash left ${}, {} units, {} gates, {} orders", app.game.cash, app.game.units.len(), app.game.gates.len(), app.game.goals.len());

    let home = app.cam;
    app.cam = Cam::cover(app.game.map.w, app.game.map.h, home.screen, zone, home.zoom);
    // Show a placement ghost on a free roof near the zone.
    app.tool = Tool::Place(Kind::Garrison);
    let g = &app.game;
    let roof = g.map.buildings.iter().map(|b| b.center).filter(|&c| g.quote_unit(Kind::Garrison, c).is_ok()).min_by(|a, b| a.dist(zone).total_cmp(&b.dist(zone)));
    if let Some(q) = roof {
        app.mouse = app.cam.to_screen(q);
    }
    shot(app, dir, "planning").await?;
    let near = app.cam;
    let overview = Cam::cover(app.game.map.w, app.game.map.h, home.screen, p(app.game.map.w * 0.5, app.game.map.h * 0.5), 0.0);
    app.cam.center = zone;
    app.cam.zoom = 2.5;
    app.classes = true;
    app.tool = Tool::Zone;
    app.points = vec![p(zone.x + 110.0, zone.y - 60.0), p(zone.x + 190.0, zone.y - 60.0), p(zone.x + 190.0, zone.y + 40.0)];
    app.mouse = app.cam.to_screen(p(zone.x + 110.0, zone.y + 40.0));
    shot(app, dir, "planning_zoom").await?;
    app.classes = false;
    app.cam = overview;
    app.tool = Tool::None;
    app.points.clear();
    app.mouse = vec2(0.0, 0.0);
    shot(app, dir, "overview").await?;
    // Classes view, hovering the special building nearest the zone.
    app.classes = true;
    let special = app.game.specials.iter().min_by(|a, b| a.pos.dist(zone).total_cmp(&b.pos.dist(zone))).map(|s| s.pos);
    if let Some(q) = special {
        app.mouse = app.cam.to_screen(q);
    }
    shot(app, dir, "classes").await?;
    app.classes = false;
    app.mouse = vec2(0.0, 0.0);
    app.cam = near;

    app.act(Action::Ready);
    let (mut frames, mut steps_ms, mut steps) = (Vec::new(), 0.0, 0u32);
    let mut peak = 0;
    // Mosh pits start at stage 2 by default; show them in this run.
    app.game.tune.mosh_from_stage = 1;
    let mut pending = vec![(20.0, "early"), (60.0, "mid")];
    let mut last = Instant::now();
    while app.game.phase == Phase::Battle && !pending.is_empty() {
        // 1x speed at a nominal 30 fps: the same work a real frame does.
        let t = Instant::now();
        let n = app.update(1.0 / 30.0);
        if n > 0 {
            steps_ms += t.elapsed().as_secs_f64() * 1000.0;
            steps += n;
        }
        peak = peak.max(app.game.zombies.len());
        app.draw();
        next_frame().await;
        frames.push(last.elapsed().as_secs_f64() * 1000.0);
        last = Instant::now();
        if app.game.time >= pending[0].0 {
            let name = pending.remove(0).1;
            println!("{name}: t={:.0}s zombies {} civilians {}", app.game.time, app.game.zombies.len(), app.game.civs.len());
            shot(app, dir, name).await?;
            if name == "early" {
                let (cam, view) = (app.cam, app.view);
                for (label, zoom, v) in [("near", cam.zoom, 0), ("close", 7.0, 0), ("overview", 0.0, 0), ("terrain", cam.zoom, 2), ("heights", cam.zoom, 1)] {
                    app.cam = if zoom == 0.0 { overview } else { Cam { center: zone, zoom, ..cam } };
                    app.view = v;
                    bench(app, label).await;
                    for quality in [2, 1, 0] {
                        app.cam.quality = quality;
                        app.draw();
                        next_frame().await;
                        shot(app, dir, &format!("q{quality}_{label}")).await?;
                    }
                    app.cam.quality = 2;
                }
                (app.cam, app.view) = (cam, view);
            }
            last = Instant::now();
        }
    }

    app.act(Action::Panel);
    shot(app, dir, "panel").await?;
    app.act(Action::Panel);

    // Close-up on the densest street fight.
    let g = &app.game;
    let near = |q: P| g.zombies.iter().filter(|z| z.pos.dist(q) < 30.0).count().min(150) + g.civs.iter().filter(|c| c.pos.dist(q) < 30.0).count().min(40) * 3;
    let focus = g.zombies.iter().step_by((g.zombies.len() / 300).max(1)).map(|z| z.pos).max_by_key(|&q| near(q)).unwrap_or(zone);
    app.cam.center = focus;
    app.cam.zoom = 7.0;
    for _ in 0..4 {
        app.update(0.05);
    }
    shot(app, dir, "closeup").await?;
    app.cam.center = zone;
    app.cam.zoom = 2.5;
    // Show strike markers and the airstrike ghost while paused.
    app.paused = true;
    app.tool = Tool::Card(crate::sim::Card::Airstrike);
    app.mouse = app.cam.to_screen(p(zone.x + 40.0, zone.y + 140.0));
    shot(app, dir, "zone").await?;
    app.paused = false;
    app.tool = Tool::None;

    // Fast-forward to the result.
    app.cam = overview;
    while app.game.phase == Phase::Battle && app.game.time < 1800.0 {
        for _ in 0..100 {
            app.game.step();
            app.game.fx.clear();
        }
        peak = peak.max(app.game.zombies.len());
        app.update(0.0);
        app.draw();
        next_frame().await;
    }
    println!("end: {:?} at t={:.0}s, saved {:.1}%, zombies {}, kills {}, peak zombies {peak}", app.game.phase, app.game.time, app.game.saved_percent(), app.game.zombies.len(), app.game.kills);
    shot(app, dir, "end").await?;

    if let Some(next) = app.game.next_stage() {
        let kept = std::mem::replace(&mut app.game, next);
        app.game.dirty = true;
        let cam = app.cam;
        app.cam = crate::start_cam(&app.game, cam.screen);
        app.update(0.0);
        // Stage change needs a fresh city texture.
        app.redraw_city();
        shot(app, dir, "stage2").await?;
        app.cam = cam;
        app.game = kept;
        app.game.dirty = true;
        app.redraw_city();
    }

    // Retry must bring the plan back.
    app.act(Action::Retry);
    println!("retry: {:?}, {} units, {} gates, cash ${}", app.game.phase, app.game.units.len(), app.game.gates.len(), app.game.cash);
    shot(app, dir, "retry").await?;

    let n = frames.len().max(1);
    let avg = frames.iter().sum::<f64>() / n as f64;
    frames.sort_by(|a, b| b.total_cmp(a));
    let worst = &frames[..(frames.len() / 100).max(1).min(frames.len())];
    println!("frames {}: avg {avg:.1} ms, 1% worst {:.1} ms", frames.len(), worst.iter().sum::<f64>() / worst.len().max(1) as f64);
    println!("sim: avg step {:.2} ms over {steps} steps", steps_ms / steps.max(1) as f64);
    Ok(())
}
