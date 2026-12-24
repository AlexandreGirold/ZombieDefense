use super::*;

#[test]
fn seine_is_only_crossed_by_its_bridges() {
    let mut g = Game::new_stage(Map::parse(include_str!("../../maps/paris.map")).unwrap(), 0, 7, 3);
    let find = |g: &Game, q: P| (0..g.terrain.len()).filter(|&c| g.walkable(c)).min_by(|&a, &b| g.center(a).dist(q).total_cmp(&g.center(b).dist(q))).unwrap();
    let (north, south) = (find(&g, p(1465.0, 300.0)), find(&g, p(1100.0, 1300.0)));
    let mut field = vec![UNREACHED; g.terrain.len()];
    g.flood(&mut field, std::iter::once(north), UNREACHED - 1, |g, _, b| g.walkable(b));
    assert!(field[south] != UNREACHED);
    for i in 0..g.bridges.len() {
        g.collapse(i);
    }
    g.flood(&mut field, std::iter::once(north), UNREACHED - 1, |g, _, b| g.walkable(b));
    assert!(field[south] == UNREACHED);
}
