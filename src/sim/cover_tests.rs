use super::*;

#[test]
fn a_building_half_in_a_zone_is_partly_covered() {
    let square = [p(0.0, 0.0), p(12.0, 0.0), p(12.0, 12.0), p(0.0, 12.0)];
    let pts = Game::outline(&square);
    let zone = [p(-1.0, -1.0), p(6.5, -1.0), p(6.5, 13.0), p(-1.0, 13.0)];
    let inside = Game::covered(&pts, [&zone[..]].into_iter()).iter().filter(|&&x| x).count();
    assert!(inside > 0 && inside < pts.len());
    assert!((35..=65).contains(&Game::percent_out(inside, pts.len())));
}
