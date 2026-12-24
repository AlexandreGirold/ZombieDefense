//! `--models DIR`: pictures of the vehicle models and what drawing them costs.

use crate::map::{p, Terrain, P};
use crate::sim::{Game, Kind, Phase};
use crate::models::{Fleet, Model, Pose};
use crate::view::{self, Cam};
use crate::{Action, App, Tool};
use macroquad::prelude::*;
use std::time::Instant;

fn pose(at: P, heading: f32, alt: f32) -> Pose {
    Pose { at, heading, alt, aim: None, spin: 0.35 }
}

pub fn save(dir: &str, name: &str) -> Result<(), String> {
    // export_png panics on a bad path, so check the file is writable first.
    let path = format!("{dir}/{name}.png");
    std::fs::File::create(&path).map_err(|e| format!("cannot write {path}: {e}"))?;
    let mut img = get_screen_data();
    // The see-through parts lower the window's alpha; a viewer would show them too light.
    img.bytes.chunks_exact_mut(4).for_each(|px| px[3] = 255);
    img.export_png(&path);
    Ok(())
}

fn text(s: &str, x: f32, y: f32, size: f32, color: Color) {
    let m = measure_text(s, None, size as u16, 1.0);
    draw_text(s, x - m.width * 0.5, y, size, color);
}

/// A frame of the game with vehicles above the city and below the panels.
fn scene(app: &App, fleet: &Fleet, list: &[(Model, Pose)]) {
    clear_background(BLACK);
    view::world(&app.cam, &app.game, fleet, &app.city, 0, false, &app.walls, &app.tint, &app.trail, &app.effects, 0.0, None);
    fleet.draw(&app.cam, list);
    crate::ui::draw(app);
}

/// Every model large, with the size it has in the game next to it.
fn sheet(fleet: &Fleet, spin: f32) {
    clear_background(Color::from_rgba(38, 41, 58, 255));
    let (cols, w, h) = (5, screen_width() / 5.0, screen_height() / 4.0);
    for (i, model) in Model::ALL.into_iter().enumerate() {
        let (x, y) = ((i % cols) as f32 * w, (i / cols) as f32 * h);
        draw_rectangle_lines(x, y, w, h, 2.0, Color::from_rgba(58, 62, 84, 255));
        // A camera whose middle is this cell.
        let cam = |cx: f32, cy: f32, zoom: f32| Cam { center: p(0.0, 0.0), zoom, quality: 2, screen: (cx * 2.0, cy * 2.0 + view::BOTTOM - view::TOP) };
        let at = Pose { spin, ..pose(p(0.0, 0.0), -0.5, 0.0) };
        fleet.draw(&cam(x + w * 0.5, y + h * 0.5, h * 0.62 / fleet.length(model)), &[(model, at)]);
        if model != Model::Battleship {
            fleet.draw(&cam(x + w - 48.0, y + h - 44.0, 1.5), &[(model, at)]);
        }
        let name = match model {
            Model::Apc => "APC".to_string(),
            Model::Bus => "Security bus".to_string(),
            Model::Mlrs => "MLRS".to_string(),
            Model::FireMortar => "Fire mortar".to_string(),
            Model::GasMortar => "Gas mortar".to_string(),
            m => format!("{m:?}"),
        };
        text(&name, x + w * 0.5, y + 28.0, 28.0, WHITE);
        text(&format!("{} triangles", fleet.triangles(model)), x + w * 0.5, y + h - 14.0, 20.0, LIGHTGRAY);
    }
}

/// Open spots of a terrain near `c`, spread apart.
fn spots(app: &App, c: P, reach: f32, gap: f32, on: Terrain) -> Vec<P> {
    let g = &app.game;
    let mut out: Vec<P> = Vec::new();
    let n = (reach / 12.0) as i32;
    for (y, x) in (-n..=n).flat_map(|y| (-n..=n).map(move |x| (y, x))) {
        let q = p(c.x + x as f32 * 12.0, c.y + y as f32 * 7.0);
        let clear = |d: f32| (0..8).all(|k| {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            g.terrain[g.cell(p(q.x + a.cos() * d, q.y + a.sin() * d))] == on
        });
        if clear(4.0) && out.iter().all(|o| o.dist(q) > gap) {
            out.push(q);
        }
    }
    out
}

/// A busy late battle: 48 vehicles and guns, aircraft last.
fn busy(app: &App, c: P) -> Vec<(Model, Pose)> {
    let mut list = Vec::new();
    let angle = |i: usize| i as f32 * 2.4;
    let water = spots(app, c, 420.0, 260.0, Terrain::Water);
    list.extend(water.iter().take(2).map(|&q| (Model::Battleship, pose(q, 0.45, 0.0))));
    let roofs = spots(app, c, 260.0, 48.0, Terrain::Building);
    let guns = [Model::Turret, Model::Mortar, Model::Howitzer, Model::Mlrs];
    list.extend(roofs.iter().take(24).enumerate().map(|(i, &q)| (guns[i % 4], Pose { aim: Some(angle(i)), ..pose(q, 0.0, 0.0) })));
    let streets = spots(app, c, 260.0, 60.0, Terrain::Ground);
    let ground = [Model::Tank, Model::Apc, Model::Bus, Model::Bulldozer];
    list.extend(streets.iter().take(14).enumerate().map(|(i, &q)| (ground[i % 4], Pose { aim: Some(angle(i + 3)), ..pose(q, angle(i), 0.0) })));
    let air = [Model::Helicopter, Model::Medivac, Model::Helicopter, Model::Gunship];
    for i in 0..8 {
        let a = i as f32 * 0.785 + 0.3;
        list.push((air[i % 4], pose(p(c.x + a.cos() * 230.0, c.y + a.sin() * 120.0), a + 1.8, 30.0)));
    }
    list
}

/// Place guns of every kind through the rules, nearest roofs first.
fn arm(g: &mut Game, c: P, count: usize) {
    use Kind::*;
    let kinds = [Garrison, Sniper, Turret, Mortar, Howitzer, Mlrs, Railgun, FireMortar, GasMortar];
    g.cash = 1_000_000;
    let mut roofs: Vec<P> = g.map.buildings.iter().map(|b| b.center).collect();
    roofs.sort_by(|a, b| a.dist(c).total_cmp(&b.dist(c)));
    for q in roofs {
        if g.units.len() < count {
            let _ = g.place(kinds[g.units.len() % kinds.len()], q);
        }
    }
}

/// The real game, nothing staged on top: guns placed, then fighting.
async fn guns(app: &mut App, dir: &str) -> Result<(), String> {
    app.act(Action::NewPlan);
    app.update(0.0);
    let c = app.cam.center;
    arm(&mut app.game, c, 100);
    app.cam.zoom = 2.3;
    let list = view::guns(&app.cam, &app.game);
    cost(app, "100 placed guns", &list).await;

    app.act(Action::NewPlan);
    app.update(0.0);
    arm(&mut app.game, c, 18);
    app.tool = Tool::Place(Kind::Howitzer);
    app.cam.zoom = 4.0;
    let taken = app.game.units[0].pos;
    let free = app.game.map.buildings.iter().filter(|b| b.area > 400.0).map(|b| b.center).filter(|&q| app.game.quote_unit(Kind::Howitzer, q).is_ok()).min_by(|a, b| a.dist(taken).total_cmp(&b.dist(taken)));
    for (at, name) in [(free.unwrap_or(taken), "guns-planning"), (taken, "guns-roof-taken")] {
        app.cam.center = at;
        app.mouse = app.cam.to_screen(at);
        app.update(0.0);
        app.draw();
        save(dir, name)?;
        next_frame().await;
    }
    app.tool = Tool::None;
    app.mouse = vec2(0.0, 0.0);
    app.game.tune.outside_delay = 0.0;
    app.act(Action::Ready);
    app.speed = 1.0;
    while app.game.phase == Phase::Battle && app.game.time < 25.0 {
        app.update(1.0 / 20.0);
    }
    app.cam.center = c;
    for (zoom, name) in [(2.3, "guns-battle"), (0.8, "guns-battle-far"), (4.5, "guns-battle-close")] {
        app.cam.zoom = zoom;
        app.cam.clamp(app.game.map.w, app.game.map.h);
        for _ in 0..4 {
            app.update(1.0 / 20.0);
            app.draw();
            next_frame().await;
        }
        app.draw();
        save(dir, name)?;
        next_frame().await;
    }
    println!("guns: {:?} at {:.0} s, {} kills", app.game.phase, app.game.time, app.game.kills);
    Ok(())
}

/// The same still picture, frames with and without the extra `list` taking turns.
async fn cost(app: &App, what: &str, list: &[(Model, Pose)]) {
    let (mut whole, mut cpu, mut sent) = ([Vec::new(), Vec::new()], Vec::new(), 0);
    let mut last = Instant::now();
    for i in 0..400 {
        app.draw();
        if i % 2 == 1 {
            let t = Instant::now();
            sent = app.fleet.draw(&app.cam, list);
            cpu.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        next_frame().await;
        whole[i % 2].push(last.elapsed().as_secs_f64() * 1000.0);
        last = Instant::now();
    }
    let median = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let [mut without, mut with] = whole;
    println!("{what}: {} models, {sent} triangles sent with shadows", list.len());
    println!("our CPU work: median {:.3} ms a frame", median(&mut cpu));
    println!("whole frame: median {:.2} ms without, {:.2} ms with", median(&mut without), median(&mut with));
}

/// Paratroopers coming down behind their plane, the first ones nearly landed.
fn drop(c: P) -> Vec<(Model, Pose)> {
    let mut list: Vec<_> = (0..20)
        .map(|i| {
            let (along, side) = (i as f32 * 9.0 - 130.0, (i * 7 % 5) as f32 * 5.0 - 10.0);
            (Model::Parachute, pose(p(c.x + along, c.y - along * 0.35 + side), i as f32, 2.0 + i as f32 * 1.4))
        })
        .collect();
    list.push((Model::Transport, pose(p(c.x + 95.0, c.y - 33.0), -0.337, 34.0)));
    list
}

pub async fn run(app: &mut App, dir: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {dir}: {e}"))?;
    let t = Instant::now();
    let fleet = Fleet::new();
    println!("building all models once: {:.3} ms", t.elapsed().as_secs_f64() * 1000.0);
    for m in Model::ALL {
        println!("{m:?}: {} triangles", fleet.triangles(m));
    }
    // The font atlas fills on first use; the first frames have garbled text.
    for _ in 0..3 {
        sheet(&fleet, 0.35);
        app.draw();
        next_frame().await;
    }
    sheet(&fleet, 0.35);
    save(dir, "models-all")?;
    next_frame().await;

    app.act(Action::Ready);
    for _ in 0..500 {
        app.game.step();
        app.game.fx.clear();
    }
    app.update(0.0);
    let c = app.cam.center;
    app.cam.zoom = 2.0;
    scene(app, &fleet, &busy(app, c));
    save(dir, "models-battle")?;
    next_frame().await;

    // The helicopter alone, over the horde.
    let g = &app.game;
    let near = |q: P| g.zombies.iter().filter(|z| z.pos.dist(q) < 40.0).count();
    let horde = g.zombies.iter().step_by((g.zombies.len() / 200).max(1)).map(|z| z.pos).max_by_key(|&q| near(q)).unwrap_or(c);
    app.cam.center = horde;
    for (zoom, name) in [(4.5, "helicopter-close"), (2.0, "helicopter-normal")] {
        app.cam.zoom = zoom;
        app.cam.clamp(app.game.map.w, app.game.map.h);
        scene(app, &fleet, &[(Model::Helicopter, pose(p(horde.x + 12.0, horde.y - 6.0), -0.6, 18.0))]);
        save(dir, name)?;
        next_frame().await;
    }

    app.cam.center = c;
    for (zoom, name) in [(4.5, "paratroopers-close"), (1.5, "paratroopers-normal")] {
        app.cam.zoom = zoom;
        app.cam.clamp(app.game.map.w, app.game.map.h);
        scene(app, &fleet, &drop(app.cam.center));
        save(dir, name)?;
        next_frame().await;
    }

    app.cam.center = c;
    app.cam.zoom = 2.0;
    cost(app, "busy battle", &busy(app, c)).await;
    cost(app, "paratrooper drop", &drop(c)).await;
    guns(app, dir).await
}
