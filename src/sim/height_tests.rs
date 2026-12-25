use super::*;

/// A 50 m ridge in the middle of a 600 by 300 m map, with a tall block in front of it.
fn game() -> Game {
    let mut map = Map::parse("zmap 1\nsize 600 300\nB 20 40 140 60 140 60 160 40 160\nB 30 190 20 210 20 210 80 190 80\n").unwrap();
    map.add_elev("zelev 1\ncredit X\nsize 600 300\ngrid 5 1\n0 0 50 0 0\n").unwrap();
    Game::new(map, 0, 1)
}

#[test]
fn roof_height_adds_reach() {
    let g = game();
    let gun = |kind| Unit { kind, pos: p(50.0, 150.0), building: Some(0), level: 0, base: 0, paid: 0, aim: 0.0, ammo: 0, reloads: 0, cooldown: 0.0, fuse: None, dead: false, kills: 0 };
    for (kind, per_metre) in [(Kind::Sniper, 4.7), (Kind::Mortar, 2.0), (Kind::FireMortar, 2.0), (Kind::GasMortar, 2.0)] {
        let reach = g.reach(&gun(kind)).unwrap().1;
        assert!((reach - g.tune.weapons[kind as usize].range - 20.0 * per_metre).abs() < 0.01, "{}", kind.name());
    }
}

#[test]
fn hills_block_direct_fire_but_buildings_do_not() {
    let mut g = game();
    let (near, over) = (p(100.0, 50.0), p(500.0, 50.0));
    // A 30 m building stands between `near` and x = 250; nothing but the ridge hides `over`.
    assert!(g.line_of_sight(near, p(240.0, 50.0), None) && g.sight(near, None, 600.0).sees(p(240.0, 50.0)));
    assert!(!g.line_of_sight(near, over, None), "ridge between");
    assert!(!g.sight(near, None, 600.0).sees(over));
    // Tank shells pick only what the tank sees; arcing fire picks anything.
    g.spawn_zombie(over);
    g.index_zombies();
    assert!(g.area_target(near, 0.0, 600.0, true).is_none());
    assert!(g.area_target(near, 0.0, 600.0, false).is_some());
}
