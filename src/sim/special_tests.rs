use super::*;

#[test]
fn all_fifteen_abilities_are_offered_by_class() {
    let of = |class| Ability::ALL.iter().filter(|a| a.class() == class).count();
    assert_eq!(["Civic", "Armory", "Trade", "Medic", "Airlift", "Evacuate", "Fuel"].map(of), [4, 4, 3, 1, 1, 1, 1]);
}

/// The test map with its building (100..130) made special.
fn game(ability: Ability) -> Game {
    let mut m = tests::test_map();
    m.specials.push((0, ability));
    let mut g = Game::new(m, 0, 1);
    g.outbreaks.clear();
    g.initial_civs = 1;
    g
}

fn enclose(g: &mut Game) {
    g.cash = 10_000;
    g.add_wall(vec![p(60.0, 60.0), p(180.0, 60.0), p(180.0, 180.0), p(60.0, 180.0)], true).unwrap();
}

fn civ(x: f32, y: f32) -> Civ {
    Civ { pos: p(x, y), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }
}

/// Battle with a frozen zombie far away, so nothing ends the game.
fn run(g: &mut Game, seconds: f32) {
    if g.phase == Phase::Planning {
        g.start();
        g.spawn_zombie(p(560.0, 560.0));
        g.zombies[0].stun = 1e9;
    }
    for _ in 0..(seconds / DT).round() as usize {
        g.step();
    }
}

#[test]
fn chosen_ability_is_same_class_and_carries_over() {
    let mut g = game(Ability::Supply);
    assert!(g.set_ability(0, Ability::Budget).is_err());
    g.set_ability(0, Ability::CommandPost).unwrap();
    assert_eq!((g.specials[0].ability, g.specials[0].radius), (Ability::CommandPost, 650.0));
    let mut m = (*g.map).clone();
    m.stages = vec![vec![p(0.0, 0.0), p(m.w, 0.0), p(m.w, m.h), p(0.0, m.h)]];
    g.map = Arc::new(m);
    assert_eq!(g.next_stage().unwrap().specials[0].ability, Ability::CommandPost);
    g.start();
    assert!(g.set_ability(0, Ability::Supply).is_err(), "planning only");
}

#[test]
fn a_stage_opened_on_its_own_gets_the_earlier_cash() {
    let map = || Map::parse(include_str!("../../maps/paris.map")).unwrap();
    let open = |stage| Game::opened(map(), civ_base(&map()), 1, stage, Rules::default()).cash;
    let own = |stage| Game::new_stage(map(), civ_base(&map()), 1, stage).cash;
    assert_eq!((open(1), open(3)), (own(1), own(1) + own(2) + own(3)));
}

#[test]
fn needs_the_whole_footprint_and_an_intact_zone() {
    let mut g = game(Ability::Supply);
    g.add_wall(vec![p(60.0, 60.0), p(120.0, 60.0), p(120.0, 180.0), p(60.0, 180.0)], true).unwrap();
    assert!(!g.specials[0].active, "half inside is not enough");
    g.refund_all();
    enclose(&mut g);
    assert!(g.specials[0].active);
    let c = (0..g.wall_hp.len()).find(|&c| g.wall_hp[c] > 0.0).unwrap();
    g.breach(c);
    g.walls_changed();
    assert!(!g.specials[0].active);
}

#[test]
fn two_per_cell_of_different_classes_largest_first() {
    let m = Map::parse("zmap 1\nname T\nsize 600 600\nB 9 10 10 20 10 20 20\nB 9 100 100 160 100 160 160\nB 9 200 200 230 200 230 230\nS supply 0\nS police 1\nS broadcast 2\n").unwrap();
    let g = Game::new(m, 0, 1);
    assert_eq!(g.specials.iter().map(|s| s.building).collect::<Vec<_>>(), [1, 0]);
}

#[test]
fn guns_turn_to_their_target_but_cones_stay() {
    for kind in [Kind::Turret, Kind::Garrison, Kind::Sniper] {
        let mut g = Game::new(Map::parse("zmap 1\nname T\nsize 600 600\nB 20 100 100 130 100 130 130 100 130\n").unwrap(), 0, 1);
        g.outbreaks.clear();
        (g.initial_civs, g.cash, g.tune.outside_delay) = (1, 10_000, 0.0);
        g.civs = vec![civ(500.0, 500.0)];
        g.place(kind, p(115.0, 115.0)).unwrap();
        g.start();
        let at = p(g.units[0].pos.x + 74.0, g.units[0].pos.y);
        g.units[0].aim = if kind == Kind::Sniper { 0.1 } else { 2.0 };
        g.spawn_zombie(at);
        (g.zombies[0].stun, g.zombies[0].damage) = (1e9, -1e9);
        let before = g.units[0].ammo;
        for _ in 0..40 {
            g.step();
        }
        assert!(g.units[0].ammo < before, "{kind:?} fired");
        let want = if kind == Kind::Sniper { 0.1 } else { 0.0 };
        assert!((g.units[0].aim - want).abs() < 0.05, "{kind:?} points at {}", g.units[0].aim);
    }
}

/// A gun on the special roof, walls or not.
fn roof_gun(g: &mut Game, kind: Kind) -> Unit {
    g.cash = 10_000;
    g.place(kind, p(115.0, 115.0)).unwrap();
    g.units[0].clone()
}

#[test]
fn roof_range_and_reduced_cost_need_no_walls() {
    let mut plain = game(Ability::Speed);
    let base = roof_gun(&mut plain, Kind::Sniper);
    let reach = plain.reach(&base).unwrap().1;
    let mut g = game(Ability::Range);
    let u = roof_gun(&mut g, Kind::Sniper);
    assert!((g.reach(&u).unwrap().1 - 1.4 * reach).abs() < 0.1);
    let mut g = game(Ability::Discount);
    let u = roof_gun(&mut g, Kind::Sniper);
    assert_eq!(u.paid, (base.paid as f32 * 0.4).round() as i32);
    g.upgrade(u.pos).unwrap();
    // 50 + 100 at +20%, less 60%.
    assert_eq!(g.units[0].paid, 72);
}

#[test]
fn speed_fires_faster() {
    let shots = |ability| {
        let mut g = game(ability);
        roof_gun(&mut g, Kind::Garrison);
        g.tune.outside_delay = 0.0;
        g.civs = vec![civ(500.0, 500.0)];
        run(&mut g, DT);
        g.spawn_zombie(p(150.0, 115.0));
        g.zombies.iter_mut().for_each(|z| (z.stun, z.damage) = (1e9, -1e9));
        let full = g.units[0].ammo;
        run(&mut g, 2.0);
        full - g.units[0].ammo
    };
    let (slow, fast) = (shots(Ability::Range), shots(Ability::Speed));
    assert!((fast as f32 / slow as f32 - 1.6).abs() < 0.1, "{slow} {fast}");
}

#[test]
fn militia_arms_a_third_when_its_zone_is_breached() {
    let mut g = game(Ability::Militia);
    enclose(&mut g);
    g.civs = (0..100).map(|i| civ(70.0 + (i % 10) as f32, 140.0 + (i / 10) as f32)).collect();
    run(&mut g, DT);
    assert!(g.officers.is_empty());
    let wall = (0..g.wall_hp.len()).find(|&c| g.wall_hp[c] > 0.0).unwrap();
    g.breach(wall);
    g.walls_changed();
    assert_eq!((g.officers.len(), g.civs.len()), (35, 65));
}

#[test]
fn foot_soldiers_hunt_unless_told_to_guard() {
    let mut g = game(Ability::Police);
    enclose(&mut g);
    assert!(g.hunts(0) && g.hunts(1) && g.hunts(loadout::MILITIA));
    g.specials[0].pursue = false;
    assert!(!g.hunts(1));
}

#[test]
fn budget_discounts_and_follows_the_walls() {
    let mut g = game(Ability::Budget);
    g.cash = 10_000;
    g.place(Kind::Mine, p(150.0, 150.0)).unwrap();
    enclose(&mut g);
    assert_eq!(g.units[0].paid, 12);
    g.place(Kind::Turret, p(115.0, 115.0)).unwrap();
    assert_eq!(g.units[1].paid, 72);
    g.refund_all();
    assert_eq!(g.cash, starting_cash(1, &g.tune));
}

#[test]
fn airlifted_civilians_stay_saved() {
    for ability in [Ability::Airlift, Ability::Evacuate] {
        let mut g = game(ability);
        enclose(&mut g);
        g.civs = (0..12).map(|i| civ(70.0 + i as f32, 150.0)).collect();
        g.initial_civs = 12;
        run(&mut g, 1.0);
        assert_eq!((g.airlifted, g.civs.len()), (5, 7));
        run(&mut g, 3.0);
        assert_eq!((g.airlifted, g.saved_percent(), g.phase), (12, 100.0, Phase::Won));
    }
}

#[test]
fn pursuing_police_leave_by_the_gate_and_kill_far_from_the_zone() {
    let play = |pursue: bool| {
        let mut g = game(Ability::Police);
        enclose(&mut g);
        g.add_gate(p(120.0, 180.0)).unwrap();
        g.tune.die_out_count = 0;
        g.specials[0].pursue = pursue;
        g.civs = vec![civ(100.0, 100.0)];
        g.start();
        // Held still, 250 m south of the zone: out of range from inside it.
        for i in 0..10 {
            g.spawn_zombie(p(110.0 + i as f32 * 3.0, 430.0));
            g.zombies[i].stun = 1e9;
        }
        for _ in 0..(90.0 / DT) as usize {
            g.step();
        }
        let out = g.officers.iter().filter(|o| g.inside[g.cell(o.pos)] == 0).count();
        let (kills, left) = (g.kills, g.zombies.len());
        // Called off the hunt, they come back in (a frozen zombie keeps the battle going).
        g.spawn_zombie(p(560.0, 560.0));
        g.zombies.last_mut().unwrap().stun = 1e9;
        g.specials[0].pursue = false;
        g.phase = Phase::Battle;
        for _ in 0..(60.0 / DT) as usize {
            g.step();
        }
        assert!(g.officers.iter().all(|o| g.inside[g.cell(o.pos)] > 0), "left outside");
        (kills, out, left)
    };
    assert_eq!(play(false), (0, 0, 10), "guards stay behind their walls");
    let (kills, out, left) = play(true);
    assert!(kills == 10 && left == 0 && out > 0, "{kills} killed, {out} outside");
}

#[test]
fn foot_soldiers_back_away_slowly_and_keep_firing() {
    let mut g = game(Ability::Police);
    g.outbreaks.clear();
    g.officers.push(Officer { pos: p(400.0, 400.0), cooldown: 0.0, dead: false, station: 0, medic_used: false });
    g.spawn_zombie(p(415.0, 400.0));
    // Too tough to drop, so it stays a threat.
    (g.zombies[0].stun, g.zombies[0].damage) = (1e9, -1000.0);
    g.index_zombies();
    for _ in 0..(1.0 / DT) as usize {
        g.fire_officers();
    }
    let x = g.officers[0].pos.x;
    assert!((394.0..398.0).contains(&x), "{x}");
    assert!(g.zombies[0].damage > -1000.0);
}

#[test]
fn police_send_officers_who_walk_to_the_attacked_wall() {
    let mut g = game(Ability::Police);
    enclose(&mut g);
    g.specials[0].pursue = false;
    g.civs = vec![civ(500.0, 500.0)];
    run(&mut g, 4.1);
    assert_eq!(g.officers.len(), 2);
    let wall = g.cell(p(180.0, 120.0));
    let before = g.officers[0].pos.dist(g.center(wall));
    let mut field = std::mem::take(&mut g.to_attack);
    g.flood(&mut field, std::iter::once(wall), UNREACHED - 1, |g, _, b| g.walkable(b));
    g.to_attack = field;
    g.fire_officers();
    assert!(g.officers[0].pos.dist(g.center(wall)) < before);
}

#[test]
fn medic_saves_an_officer_once() {
    let mut g = game(Ability::Medic);
    enclose(&mut g);
    g.officers.push(Officer { pos: p(150.0, 150.0), cooldown: 9.0, dead: false, station: 0, medic_used: false });
    g.spawn_zombie(p(150.0, 150.0));
    g.index_zombies();
    g.bite();
    assert!(!g.officers[0].dead && g.zombies[0].damage > 1e9);
    g.bite();
    assert!(g.officers[0].dead);
}

#[test]
fn repair_heals_standing_walls() {
    let mut g = game(Ability::Repair);
    enclose(&mut g);
    g.civs = vec![civ(500.0, 500.0)];
    let c = (0..g.wall_hp.len()).find(|&c| g.wall_hp[c] > 0.0).unwrap();
    g.wall_hp[c] = 100.0;
    run(&mut g, 2.0);
    assert_eq!(g.wall_hp[c], 180.0);
}

#[test]
fn broadcast_calls_distant_civilians_in() {
    let mut g = game(Ability::Broadcast);
    enclose(&mut g);
    g.add_gate(p(120.0, 180.0)).unwrap();
    g.civs = vec![civ(120.0, 420.0)];
    run(&mut g, 14.0);
    assert!(g.inside[g.cell(g.civs[0].pos)] > 0);
}

#[test]
fn supply_command_post_and_radio_boost_guns() {
    // one second of a garrison shooting at an unkillable zombie
    let fire = |ability, at: P| {
        let mut g = game(ability);
        enclose(&mut g);
        g.civs = vec![civ(100.0, 100.0), civ(500.0, 500.0)];
        g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
        g.start();
        g.spawn_zombie(at);
        g.zombies[0].stun = 1e9;
        g.zombies[0].damage = -1e9;
        for _ in 0..20 {
            g.step();
        }
        g
    };
    let near = p(150.0, 160.0);
    let used = |g: Game| magazine(&g.tune, Kind::Garrison, 0) - g.units[0].ammo;
    let (plain, boosted) = (used(fire(Ability::Medic, near)), used(fire(Ability::CommandPost, near)));
    assert!((19..=22).contains(&plain) && (24..=28).contains(&boosted), "{plain} {boosted}");
    // garrison range here is 109 m; this zombie is about 135 m away
    let far = p(115.0, 250.0);
    assert_eq!(used(fire(Ability::Medic, far)), 0);
    assert!(used(fire(Ability::RadioTower, far)) > 0);
    for (ability, wait) in [(Ability::Medic, 6.0), (Ability::Supply, 6.0 / 1.3)] {
        let mut g = fire(ability, near);
        g.units[0].ammo = 0;
        g.units[0].cooldown = 0.0;
        g.step();
        assert!((g.units[0].cooldown - wait).abs() < 0.01);
    }
}

/// Choose, enclose, start, step with zombies on the move; each against a building without that ability.
#[test]
fn abilities_take_effect_in_a_running_battle() {
    use Ability::*;
    // The building starts on another ability of its class, then the player picks `ability`.
    let chosen = |ability: Ability| {
        let first = Ability::ALL.into_iter().find(|a| a.class() == ability.class()).unwrap();
        let mut g = game(first);
        g.set_ability(0, ability).unwrap();
        g.tune.outside_delay = 0.0;
        g.cash = 10_000;
        g
    };
    let go = |g: &mut Game, zombies: &[P], frozen: bool, seconds: f32| {
        g.start();
        for &q in zombies {
            g.spawn_zombie(q);
        }
        if frozen {
            g.zombies.iter_mut().for_each(|z| (z.stun, z.damage) = (1e9, -1e9));
        }
        for _ in 0..(seconds / DT) as usize {
            g.step();
        }
    };
    // A garrison on the special roof, shooting for a minute at one zombie that cannot die.
    let shots = |ability, zombie: P| {
        let mut g = chosen(ability);
        enclose(&mut g);
        g.civs = vec![civ(70.0, 70.0), civ(500.0, 500.0)];
        g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
        // Ammunition gone over a minute, reloads included.
        let mut used = 0;
        g.start();
        g.spawn_zombie(zombie);
        (g.zombies[0].stun, g.zombies[0].damage) = (1e9, -1e9);
        for _ in 0..(60.0 / DT) as usize {
            let before = g.units[0].ammo;
            g.step();
            used += before.saturating_sub(g.units[0].ammo);
        }
        used
    };
    let (near, far) = (p(150.0, 160.0), p(115.0, 240.0));
    let plain = shots(Discount, near);
    for better in [Supply, CommandPost, Speed] {
        let used = shots(better, near);
        assert!(used > plain, "{better:?}: {used} rounds against {plain}");
    }
    assert_eq!(shots(Discount, far), 0);
    for longer in [RadioTower, Range] {
        assert!(shots(longer, far) > 0, "{longer:?}");
    }

    // A ship bought before the walls gets the discount once they close.
    let mut g = chosen(Budget);
    let gw = g.gw;
    g.terrain.iter_mut().enumerate().filter(|(c, _)| c / gw > 65).for_each(|(_, t)| *t = Terrain::Water);
    g.place_ship(p(250.0, 260.0)).unwrap();
    let full = g.vehicles[0].paid;
    enclose(&mut g);
    assert_eq!(g.vehicles[0].paid, (full as f32 * 0.8).round() as i32);

    for (ability, paid) in [(Budget, 72), (Repair, 90)] {
        let mut g = chosen(ability);
        enclose(&mut g);
        g.place(Kind::Turret, p(115.0, 115.0)).unwrap();
        assert_eq!(g.units[0].paid, paid, "{ability:?}");
    }

    // Zombies chewing the south wall.
    let horde: Vec<P> = (0..40).map(|i| p(80.0 + 2.0 * i as f32, 186.0)).collect();
    let wall = |ability| {
        let mut g = chosen(ability);
        enclose(&mut g);
        g.civs = vec![civ(70.0, 70.0), civ(500.0, 500.0)];
        go(&mut g, &horde, false, 8.0);
        g.wall_hp.iter().sum::<f32>()
    };
    let (mended, plain) = (wall(Repair), wall(Budget));
    assert!(mended > plain, "{mended} against {plain}");

    for ability in [Militia, RadioTower] {
        let mut g = chosen(ability);
        enclose(&mut g);
        g.civs = (0..100).map(|i| civ(70.0 + (i % 10) as f32, 70.0 + (i / 10) as f32)).collect();
        g.initial_civs = 100;
        let crowd: Vec<P> = (0..600).map(|i| p(80.0 + (i % 80) as f32, 184.0 + (i / 80) as f32)).collect();
        g.start();
        crowd.iter().for_each(|&q| g.spawn_zombie(q));
        let mut armed = false;
        for _ in 0..(120.0 / DT) as usize {
            g.step();
            armed |= g.officers.iter().any(|o| o.station == loadout::MILITIA);
        }
        assert!(g.zones[0].breached, "the horde should get in");
        assert_eq!(armed, ability == Militia);
    }

    for ability in [Broadcast, RadioTower] {
        let mut g = chosen(ability);
        enclose(&mut g);
        g.add_gate(p(120.0, 180.0)).unwrap();
        g.civs = vec![civ(120.0, 420.0)];
        go(&mut g, &[p(560.0, 560.0)], true, 14.0);
        assert_eq!(g.inside[g.cell(g.civs[0].pos)] > 0, ability == Broadcast, "{ability:?}");
    }

    // A paratrooper with a zombie on top of them.
    for enclosed in [true, false] {
        let mut g = chosen(Medic);
        if enclosed {
            enclose(&mut g);
        }
        g.civs = vec![civ(500.0, 500.0)];
        g.officers.push(Officer { pos: p(150.0, 150.0), cooldown: 9.0, dead: false, station: 0, medic_used: false });
        go(&mut g, &[p(150.0, 150.0)], false, DT);
        assert_eq!(g.officers.len(), enclosed as usize);
    }

    for ability in [Airlift, Evacuate] {
        let mut g = chosen(ability);
        enclose(&mut g);
        g.civs = (0..12).map(|i| civ(70.0 + i as f32, 150.0)).collect();
        g.initial_civs = 12;
        go(&mut g, &[p(560.0, 560.0)], true, 1.0);
        assert_eq!(g.airlifted, 5, "{ability:?}");
    }

    for ability in [Police, RadioTower] {
        let mut g = chosen(ability);
        enclose(&mut g);
        g.civs = vec![civ(500.0, 500.0)];
        go(&mut g, &[p(560.0, 560.0)], true, 4.1);
        assert_eq!(g.officers.len(), if ability == Police { 2 } else { 0 });
    }

    // Our own mortar fires at zombies by the fuel store, which goes up.
    let mut m = tests::test_map();
    m.specials.push((0, Explosive));
    // A second roof, far enough off for a mortar's minimum range.
    let roof = vec![p(100.0, 340.0), p(130.0, 340.0), p(130.0, 370.0), p(100.0, 370.0)];
    m.buildings.push(crate::map::Building { height: 9.0, unknown: false, area: 900.0, center: p(115.0, 355.0), poly: roof });
    let mut g = Game::new(m, 0, 1);
    g.outbreaks.clear();
    (g.initial_civs, g.cash, g.tune.outside_delay) = (1, 10_000, 0.0);
    g.civs = vec![civ(500.0, 500.0)];
    g.place(Kind::Mortar, p(115.0, 355.0)).unwrap();
    go(&mut g, &[p(137.0, 115.0)], true, 15.0);
    assert!(g.specials[0].destroyed);
}

/// Every building ability that was crowded off the maps, on the maps themselves.
#[test]
fn crowded_out_abilities_work_on_the_real_maps() {
    use Ability::*;
    const CHECKED: [Ability; 6] = [Supply, CommandPost, Speed, Range, Airlift, Evacuate];
    let mut seen = [0; 6];
    for text in [include_str!("../../maps/paris.map"), include_str!("../../maps/helsinki.map"), include_str!("../../maps/kotka.map")] {
        let map = Map::parse(text).unwrap();
        for stage in 1..=map.stages.len() {
            let base = Game::new_stage(map.clone(), 0, 7, stage);
            for (n, ability) in CHECKED.into_iter().enumerate() {
                let Some(i) = base.specials.iter().position(|s| s.ability.class() == ability.class()) else { continue };
                seen[n] += 1;
                let mut g = base.clone();
                g.set_ability(i, ability).unwrap();
                let s = g.specials[i].clone();
                g.specials[i].active = true;
                match ability {
                    Speed | Range => {
                        let gun = Unit { kind: Kind::Sniper, pos: s.pos, building: Some(s.building), level: 0, base: 0, paid: 0, aim: 0.0, ammo: 0, reloads: 0, cooldown: 0.0, fuse: None, dead: false, kills: 0 };
                        let boosted = g.reach(&gun).unwrap().1;
                        assert!(g.roof_has(gun.building, ability));
                        g.specials[i].active = false;
                        let factor = boosted / g.reach(&gun).unwrap().1;
                        assert!((factor - if ability == Range { 1.4 } else { 1.0 }).abs() < 0.01, "{ability:?} {factor}");
                    }
                    Supply | CommandPost => assert!(g.bonus(ability, s.pos, 0.3, 0.15) >= 1.3, "{ability:?}"),
                    _ => {
                        // Someone in a safe zone beside the building is flown out.
                        let at = s.pos;
                        g.zones.push(Zone { poly: vec![p(at.x - 9.0, at.y - 9.0), p(at.x + 9.0, at.y - 9.0), p(at.x + 9.0, at.y + 9.0), p(at.x - 9.0, at.y + 9.0)], closed: true, level: 0, paid: 0, base: 0, breached: false, people: 0, land: 0.0 });
                        let c = g.cell(at);
                        g.inside[c] = g.zones.len() as u16;
                        g.civs = vec![civ(at.x, at.y)];
                        for _ in 0..20 {
                            g.run_specials();
                        }
                        assert_eq!(g.airlifted, 1, "{ability:?}");
                    }
                }
            }
        }
    }
    // No map has a helipad or hangar, so there is no Airlift building to check.
    assert!(seen.iter().zip(CHECKED).all(|(&n, a)| (n > 0) == (a != Airlift)), "{seen:?}");
}

#[test]
fn explosive_goes_off_half_a_second_after_a_blast() {
    let mut g = game(Ability::Explosive);
    g.civs = vec![civ(115.0, 200.0), civ(500.0, 500.0)];
    run(&mut g, 0.05);
    g.blasts.push(Blast { at: p(140.0, 115.0), radius: 20.0, damage: 1.0, delay: 0.0, hits_safe_zones: false, heavy: false, structure: 0.0, effect: Effect::Damage, by: By::Nobody, unit: None, from: None });
    run(&mut g, 0.3);
    assert!(g.specials[0].destroyed && g.civs.len() == 2);
    run(&mut g, 0.4);
    assert_eq!(g.civs.len(), 1, "85 m from a 30 m wide station");
}

#[test]
fn two_special_buildings_a_cell_of_different_classes() {
    let map = Map::parse(include_str!("../../maps/paris.map")).unwrap();
    let g = Game::new_stage(map, 1000, 1, 2);
    let mut cells = std::collections::HashMap::<(i32, i32), Vec<&str>>::new();
    for s in &g.specials {
        cells.entry(((s.pos.x / SPECIAL_CELL) as i32, (s.pos.y / SPECIAL_CELL) as i32)).or_default().push(s.ability.class());
    }
    assert!(!cells.is_empty() && cells.values().all(|c| c.len() == 1 || c.len() == 2 && c[0] != c[1]), "{cells:?}");
}

#[test]
fn explosive_mutants_bring_down_a_small_house() {
    let mut g = game(Ability::Supply);
    enclose(&mut g);
    g.cash = 10_000;
    g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
    g.start();
    for _ in 0..2 {
        // Against the zone's wall, within 9 m of nothing but open ground: move the wall next to the house.
        let c = g.cell(p(100.0, 115.0));
        g.wall_hp[c - 2] = 100.0;
        g.spawn_zombie(p(95.0, 115.0));
        g.zombies.last_mut().unwrap().kind = Mutant::Explosive;
        g.run_explosive();
    }
    assert!(g.fallen(0) && g.units[0].dead && g.specials[0].destroyed);
}

#[test]
fn every_card_and_fire_keeps_its_own_kills() {
    for (card, row) in [(Card::Airstrike, 5), (Card::Cruise, 6), (Card::Cluster, 7), (Card::FireBomb, 8), (Card::Nuke, 9), (Card::Cure, 10)] {
        let mut g = Game::new(tests::test_map(), 0, 1);
        g.sp = 500;
        g.tune.die_out_count = 0;
        g.buy(card).unwrap();
        g.outbreaks.clear();
        // Someone far off, or the battle is over at once.
        (g.initial_civs, g.civs) = (1, vec![civ(580.0, 580.0)]);
        g.start();
        g.time = 100.0;
        for i in 0..200 {
            g.spawn_zombie(p(195.0 + (i % 20) as f32, 195.0 + (i / 20) as f32));
            g.zombies[i].stun = 1e9;
        }
        g.use_card(card, p(200.0, 200.0), p(230.0, 200.0)).unwrap();
        for _ in 0..(70.0 / DT) as usize {
            if g.phase == Phase::Battle {
                g.step();
            }
        }
        assert!(g.kills > 0 && g.tally[row] == g.kills, "{card:?}: {} of {}", g.tally[row], g.kills);
    }
    // A fire mortar is credited for what its fire burns.
    let mut g = Game::new(tests::test_map(), 0, 1);
    g.cash = 100_000;
    g.outbreaks.clear();
    (g.initial_civs, g.civs) = (1, vec![civ(580.0, 580.0)]);
    g.place(Kind::FireMortar, p(115.0, 115.0)).unwrap();
    g.start();
    for i in 0..50 {
        g.spawn_zombie(p(110.0 + (i % 10) as f32, 365.0 + (i / 10) as f32));
        g.zombies[i].stun = 1e9;
    }
    for _ in 0..(30.0 / DT) as usize {
        if g.phase == Phase::Battle {
            g.step();
        }
    }
    assert!(g.kills > 0 && g.units[0].kills == g.kills, "{} of {}", g.units[0].kills, g.kills);
}

#[test]
fn a_stage_opened_on_its_own_has_a_point_more_than_the_one_before() {
    // So few people that the table gives every stage the same.
    let map = || Map::parse(include_str!("../../maps/paris.map")).unwrap();
    let sp = |stage| Game::opened(map(), 100, 1, stage, Rules::default()).sp;
    assert_eq!([sp(2), sp(3)], [sp(1) + 1, sp(1) + 2]);
}

#[test]
fn drums_c4_and_fire_mortars_are_credited() {
    for kind in [Kind::C4, Kind::Napalm, Kind::FireMortar] {
        let mut g = Game::new(tests::test_map(), 0, 1);
        g.cash = 100_000;
        g.outbreaks.clear();
        g.tune.die_out_count = 0;
        (g.initial_civs, g.civs) = (1, vec![civ(580.0, 580.0)]);
        let at = if kind == Kind::FireMortar { p(115.0, 115.0) } else { p(205.0, 120.0) };
        g.place(kind, at).unwrap();
        g.start();
        g.time = 20.0;
        for i in 0..20 {
            let y = if kind == Kind::FireMortar { 365.0 } else { 118.0 };
            g.spawn_zombie(p(200.0 + (i % 10) as f32 - if kind == Kind::FireMortar { 90.0 } else { 0.0 }, y + (i / 10) as f32));
            g.zombies[i].stun = 1e9;
        }
        if kind != Kind::FireMortar {
            g.detonate_c4().unwrap();
        }
        for _ in 0..(30.0 / DT) as usize {
            if g.phase == Phase::Battle {
                g.step();
            }
        }
        let credited = g.units.iter().map(|u| u.kills).sum::<u32>() + g.tally.iter().sum::<u32>();
        assert!(g.kills > 0 && credited == g.kills, "{kind:?}: {credited} of {}", g.kills);
    }
}
