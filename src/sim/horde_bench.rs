use super::*;

/// `cargo test --release horde_time -- --ignored --nocapture`
#[test]
#[ignore]
fn horde_time() {
    let mut map = Map::parse(include_str!("../../maps/paris.map")).unwrap();
    // ELEV=0 times the flat map.
    if std::env::var("ELEV").as_deref() != Ok("0") {
        map.add_elev(include_str!("../../maps/paris.elev")).unwrap();
    }
    let last = map.stages.len() + 1;
    let mut g = Game::new_stage(map, 6000, 7, last.min(3));
    g.randomize_outbreaks(5);
    let count = g.outbreaks.len();
    g.start();
    let (mut total, mut worst, mut steps) = (0.0, 0.0f64, 0);
    while steps < 1200 && g.phase == Phase::Battle {
        let t = std::time::Instant::now();
        g.step();
        g.fx.clear();
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        total += ms;
        worst = worst.max(ms);
        steps += 1;
    }
    println!("paris stage {}: {count} hordes, {} people at start, avg {:.2} ms, worst {worst:.1} ms over {steps} steps", g.stage, g.initial_civs, total / steps as f64);
}
