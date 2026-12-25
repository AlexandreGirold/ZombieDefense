//! Draws the vehicles with their low-poly models, plus selection and status.

use crate::models::{Fleet, Model, Pose};
use crate::sim::{Game, Stance, VKind};
use crate::view::{self, Cam};
use macroquad::prelude::*;

const PLANE_ALT: f32 = 34.0;

fn model(k: VKind) -> Model {
    match k {
        VKind::Helicopter => Model::Helicopter,
        VKind::Apc => Model::Apc,
        VKind::Tank => Model::Tank,
        VKind::Gunship => Model::Gunship,
        VKind::Bulldozer => Model::Bulldozer,
        VKind::Bus => Model::Bus,
        VKind::Medivac => Model::Medivac,
        VKind::Battleship => Model::Battleship,
    }
}

pub fn draw(fleet: &Fleet, cam: &Cam, g: &Game, selected: Option<usize>, time: f32) {
    let there = || g.vehicles.iter().filter(|v| v.away <= 0.0);
    // Fliers last, so they cover what drives under them.
    let list: Vec<(Model, Pose)> = [false, true]
        .into_iter()
        .flat_map(|air| there().filter(move |v| v.kind.flies() == air))
        .map(|v| (model(v.kind), Pose { at: v.pos, heading: v.heading, alt: if v.kind.flies() { 14.0 } else { 0.0 }, aim: v.aim, spin: time * 18.0 }))
        .collect();
    // Canopies first, so the plane covers them.
    let mut air: Vec<(Model, Pose)> = g.drops.iter().flat_map(|d| d.chutes()).enumerate()
        .map(|(i, (at, fall))| (Model::Parachute, Pose { at, heading: i as f32 * 2.4, alt: PLANE_ALT * fall, aim: None, spin: 0.0 }))
        .collect();
    air.extend(g.drops.iter().map(|d| (Model::Transport, Pose { at: d.plane(), heading: d.dir.y.atan2(d.dir.x), alt: PLANE_ALT, aim: None, spin: 0.0 })));
    fleet.draw(cam, &list.into_iter().chain(air).collect::<Vec<_>>());
    for (i, v) in g.vehicles.iter().enumerate() {
        if v.away > 0.0 {
            continue;
        }
        let s = cam.to_screen(v.pos);
        if selected == Some(i) {
            let r = (fleet.length(model(v.kind)) * 0.7).max(20.0 / cam.zoom);
            view::circle(cam, v.pos, r, 2.0, GOLD);
            if v.kind != VKind::Battleship && v.stance != Stance::Pursue {
                view::circle(cam, v.post, 6.0, 2.0, GOLD);
                view::line(cam, v.pos, v.post, 1.0, Color::new(1.0, 0.8, 0.0, 0.5));
            }
        }
        if selected == Some(i) && v.kind == VKind::Battleship {
            view::ship_range(cam, g, v.pos);
        }
        let mut label = String::new();
        if v.kind.carries() {
            label = format!("{}", v.passengers);
        } else if v.kind != VKind::Bulldozer {
            label = match (v.kind, v.ammo) {
                (_, 0) if v.rearm > 0.0 => "RELOADING".into(),
                (_, 0) => "OUT OF AMMO".into(),
                (VKind::Helicopter | VKind::Apc, n) => format!("ammo {n}  loads {}", v.reloads),
                // Its salvos are free; it leaves when its time is up.
                (VKind::Gunship, _) => String::new(),
                (_, n) => format!("ammo {n}"),
            };
        }
        if selected == Some(i) && v.kind != VKind::Battleship {
            label = format!("{} {} {label}", v.kind.name(), v.stance.name());
        }
        if !label.is_empty() {
            // A dark box, or the text is lost on a white crowd.
            let w = measure_text(&label, None, 18, 1.0).width;
            draw_rectangle(s.x - 24.0, s.y - 45.0, w + 8.0, 20.0, Color::new(0.0, 0.0, 0.0, 0.75));
            draw_text(&label, s.x - 20.0, s.y - 30.0, 18.0, WHITE);
        }
    }
    for &(at, _) in g.rallies.iter().filter(|_| g.phase == crate::sim::Phase::Battle) {
        view::circle(cam, at, 200.0, 2.0, Color::new(1.0, 0.8, 0.2, 0.6));
    }
}
