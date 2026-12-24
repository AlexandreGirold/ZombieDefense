use super::*;

fn gun(kind: Kind, building: usize) -> Unit {
    Unit { kind, pos: p(0.0, 0.0), building: Some(building), level: 0, base: 0, paid: 0, aim: 0.0, ammo: 0, reloads: 0, cooldown: 0.0, fuse: None, dead: false, kills: 0 }
}

#[test]
fn prices_and_reach_by_width_and_height() {
    // A 20 m wide roof 30 m high, and a 100 m wide one 600 m high.
    let map = Map::parse("zmap 1\nsize 900 900\nB 30 100 100 120 100 120 120 100 120\nB 600 300 300 400 300 400 400 300 400\n").unwrap();
    let mut g = Game::new(map, 0, 1);
    // Outside costs a fifth more.
    assert_eq!(g.quote_unit(Kind::Garrison, p(110.0, 110.0)).unwrap().0, 60);
    assert_eq!(g.quote_unit(Kind::Garrison, p(350.0, 350.0)).unwrap().0, 225);
    assert_eq!(g.quote_unit(Kind::Garrison, p(350.0, 350.0)).unwrap().1, 270);
    assert_eq!(g.reach(&gun(Kind::Garrison, 0)).unwrap().1, 82.5);
    assert_eq!(g.reach(&gun(Kind::Garrison, 1)).unwrap().1, 262.5);
    assert_eq!(g.reach(&gun(Kind::Sniper, 0)).unwrap(), (80.0, 541.0));
    assert_eq!(g.reach(&gun(Kind::Sniper, 1)).unwrap(), (500.0, 2515.0));
    assert_eq!(g.reach(&gun(Kind::Mlrs, 1)).unwrap(), (200.0, 1200.0));
    for kind in [Kind::Turret, Kind::Railgun, Kind::Howitzer] {
        assert_eq!(g.reach(&gun(kind, 1)).unwrap().1, g.tune.weapons[kind as usize].range);
    }
    g.cash = 10_000;
    g.place(Kind::Howitzer, p(110.0, 110.0)).unwrap();
    assert_eq!(g.quote_unit(Kind::Howitzer, p(350.0, 350.0)).unwrap().0, 600);
}
