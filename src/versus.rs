//! Two players on one network: one defends, the other runs the zombies.
//!
//! Lockstep: both browsers run the same simulation and only orders travel. Seat 1 (the first to join) is
//! the clock: it decides how many steps have passed and where each order falls between them, so the two
//! games stay identical. `tools/host.py` passes the lines from one player to the other.

use crate::keys::Act;
use crate::map::{p, Ability, P};
use crate::sim::horde::{Horde, Power, ZPerk, MUTATE_RADIUS, MUTATIONS, RALLY_PICK, ROUND_SECONDS, WARNING};
use crate::sim::horde::save_goal;
use crate::sim::{Card, Game, Item, Kind, Mutant, Order, Phase, DT, ROWS};
use crate::ui::{button, panel, text, Button, DIM, INK};
use crate::{Action, App, Tool};
use macroquad::prelude::*;
use std::collections::VecDeque;

/// Whether this build offers two players at all.
pub const ON: bool = cfg!(feature = "coop");

/// Longest planning log accepted from the other side.
const PLAN_LINES: usize = 20_000;

const KINDS: [Kind; 15] = [Kind::Garrison, Kind::Mortar, Kind::Sniper, Kind::Turret, Kind::Spikes, Kind::Mine, Kind::C4, Kind::Railgun, Kind::Howitzer, Kind::Mlrs, Kind::FireMortar, Kind::GasMortar, Kind::ChemMine, Kind::Napalm, Kind::Oil];

/// Everything a player can do to the game.
#[derive(Clone, PartialEq, Debug)]
pub enum Cmd {
    Wall(bool, Vec<P>),
    Gate(P),
    Place(Kind, P),
    PaintPlace(Kind, P),
    Upgrade(P),
    Refund(P),
    PaintRefund(P),
    RefundAll,
    Goal(bool, P, P, f32),
    Ship(P),
    Corner(usize, usize, P),
    Ability(usize, Ability),
    Pursue(usize),
    Choose(usize, usize, usize),
    Unequip(usize, usize),
    Swap(usize, usize, usize),
    Buy(usize),
    Sell(usize),
    LevelGate(usize),
    SellGate(usize),
    Aim(usize, f32),
    Card(usize, P, P),
    Vehicle(usize, P),
    Stance(Option<usize>),
    Detonate,
    Rally(P, P),
    Mutate(usize, P),
    Power(usize, P),
}

struct Words<'a>(std::str::SplitAsciiWhitespace<'a>);

impl Words<'_> {
    fn n(&mut self) -> Option<usize> {
        self.0.next()?.parse().ok()
    }
    /// Finite and within any map.
    fn f(&mut self) -> Option<f32> {
        self.0.next()?.parse().ok().filter(|v: &f32| v.is_finite() && v.abs() <= 100_000.0)
    }
    fn p(&mut self) -> Option<P> {
        Some(p(self.f()?, self.f()?))
    }
}

fn xy(q: P) -> String {
    format!("{} {}", q.x, q.y)
}

impl Cmd {
    pub fn zombie(&self) -> bool {
        matches!(self, Cmd::Rally(..) | Cmd::Mutate(..) | Cmd::Power(..))
    }

    pub fn encode(&self) -> String {
        let kind = |k: &Kind| KINDS.iter().position(|x| x == k).unwrap_or(0);
        match self {
            Cmd::Wall(closed, poly) => format!("wall {} {}", *closed as u8, poly.iter().map(|&q| xy(q)).collect::<Vec<_>>().join(" ")),
            Cmd::Gate(q) => format!("gate {}", xy(*q)),
            Cmd::Place(k, q) => format!("place {} {}", kind(k), xy(*q)),
            Cmd::PaintPlace(k, q) => format!("paint {} {}", kind(k), xy(*q)),
            Cmd::Upgrade(q) => format!("up {}", xy(*q)),
            Cmd::Refund(q) => format!("refund {}", xy(*q)),
            Cmd::PaintRefund(q) => format!("unpaint {}", xy(*q)),
            Cmd::RefundAll => "refundall".into(),
            Cmd::Goal(hold, a, b, w) => format!("goal {} {} {} {w}", *hold as u8, xy(*a), xy(*b)),
            Cmd::Ship(q) => format!("ship {}", xy(*q)),
            Cmd::Corner(z, i, q) => format!("corner {z} {i} {}", xy(*q)),
            Cmd::Ability(i, a) => format!("ability {i} {}", Ability::ALL.iter().position(|x| x == a).unwrap_or(0)),
            Cmd::Pursue(i) => format!("pursue {i}"),
            Cmd::Choose(r, i, n) => format!("choose {r} {i} {n}"),
            Cmd::Unequip(r, i) => format!("unequip {r} {i}"),
            Cmd::Swap(r, a, b) => format!("swap {r} {a} {b}"),
            Cmd::Buy(c) => format!("buy {c}"),
            Cmd::Sell(c) => format!("sell {c}"),
            Cmd::LevelGate(i) => format!("levelgate {i}"),
            Cmd::SellGate(i) => format!("sellgate {i}"),
            Cmd::Aim(i, a) => format!("aim {i} {a}"),
            Cmd::Card(c, a, b) => format!("card {c} {} {}", xy(*a), xy(*b)),
            Cmd::Vehicle(i, q) => format!("vehicle {i} {}", xy(*q)),
            Cmd::Stance(i) => format!("stance {}", i.map_or(-1, |i| i as i64)),
            Cmd::Detonate => "detonate".into(),
            Cmd::Rally(a, b) => format!("rally {} {}", xy(*a), xy(*b)),
            Cmd::Mutate(m, q) => format!("mutate {m} {}", xy(*q)),
            Cmd::Power(n, q) => format!("power {n} {}", xy(*q)),
        }
    }

    /// `None` for anything malformed: the other side is not trusted.
    pub fn decode(line: &str) -> Option<Cmd> {
        let mut w = Words(line.split_ascii_whitespace());
        let verb = w.0.next()?;
        let slot = |w: &mut Words| w.n().filter(|&i| i < 7);
        let row = |w: &mut Words| w.n().filter(|&r| r < ROWS.len());
        Some(match verb {
            "wall" => {
                let closed = w.n()? == 1;
                let mut poly = Vec::new();
                while poly.len() <= 64 {
                    let Some(x) = w.f() else { break };
                    poly.push(p(x, w.f()?));
                }
                if poly.len() > 64 {
                    return None;
                }
                Cmd::Wall(closed, poly)
            }
            "gate" => Cmd::Gate(w.p()?),
            "place" => Cmd::Place(*KINDS.get(w.n()?)?, w.p()?),
            "paint" => Cmd::PaintPlace(*KINDS.get(w.n()?)?, w.p()?),
            "up" => Cmd::Upgrade(w.p()?),
            "levelgate" => Cmd::LevelGate(w.n()?),
            "sellgate" => Cmd::SellGate(w.n()?),
            "refund" => Cmd::Refund(w.p()?),
            "unpaint" => Cmd::PaintRefund(w.p()?),
            "refundall" => Cmd::RefundAll,
            "goal" => Cmd::Goal(w.n()? == 1, w.p()?, w.p()?, w.f()?.clamp(50.0, 400.0)),
            "ship" => Cmd::Ship(w.p()?),
            "corner" => Cmd::Corner(w.n()?, w.n()?, w.p()?),
            "ability" => Cmd::Ability(w.n()?, *Ability::ALL.get(w.n()?)?),
            "pursue" => Cmd::Pursue(w.n()?),
            "choose" => Cmd::Choose(row(&mut w)?, slot(&mut w)?, w.n()?),
            "unequip" => Cmd::Unequip(row(&mut w)?, slot(&mut w)?),
            "swap" => Cmd::Swap(row(&mut w)?, slot(&mut w)?, slot(&mut w)?),
            "buy" => Cmd::Buy(w.n().filter(|&c| c < Card::ALL.len())?),
            "sell" => Cmd::Sell(w.n().filter(|&c| c < Card::ALL.len())?),
            "aim" => Cmd::Aim(w.n()?, w.f()?),
            "card" => Cmd::Card(w.n().filter(|&c| c < Card::ALL.len())?, w.p()?, w.p()?),
            "vehicle" => Cmd::Vehicle(w.n()?, w.p()?),
            "stance" => Cmd::Stance(w.n()),
            "detonate" => Cmd::Detonate,
            "rally" => Cmd::Rally(w.p()?, w.p()?),
            "mutate" => Cmd::Mutate(w.n()?, w.p()?),
            "power" => Cmd::Power(w.n().filter(|&n| n < Power::ALL.len())?, w.p()?),
            _ => return None,
        })
    }

    pub fn apply(&self, g: &mut Game) -> Result<(), &'static str> {
        match *self {
            Cmd::Wall(closed, ref poly) => g.add_wall(poly.clone(), closed),
            Cmd::Gate(q) => g.add_gate(g.gate_snap(q)),
            Cmd::Place(k, q) => g.place(k, q),
            Cmd::PaintPlace(k, q) => g.paint_place(k, q),
            Cmd::Upgrade(q) => g.upgrade(q),
            Cmd::Refund(q) => g.refund(q),
            Cmd::PaintRefund(q) => g.paint_refund(q),
            Cmd::LevelGate(i) if i < g.gates.len() => g.upgrade_gate(i),
            Cmd::SellGate(i) if i < g.gates.len() => g.sell_gate(i),
            Cmd::LevelGate(_) | Cmd::SellGate(_) => Ok(()),
            Cmd::RefundAll => {
                g.refund_all();
                Ok(())
            }
            Cmd::Goal(true, a, b, _) => g.add_goal(Order::Hold, a, b),
            Cmd::Goal(false, a, b, w) => g.add_order(Order::Corridor, a, b, w),
            Cmd::Ship(q) => g.place_ship(q),
            Cmd::Corner(z, i, q) => g.move_corner(z, i, q),
            Cmd::Ability(i, a) => g.set_ability(i, a),
            Cmd::Pursue(i) => {
                if let Some(s) = g.specials.get_mut(i) {
                    s.pursue = !s.pursue;
                }
                Ok(())
            }
            Cmd::Choose(r, i, n) => Item::all(r).get(n).map_or(Ok(()), |&item| g.choose(r, i, item)),
            Cmd::Unequip(r, i) if i < ROWS[r] => g.unequip(r, i),
            Cmd::Unequip(..) => Ok(()),
            Cmd::Swap(r, a, b) => {
                g.swap_slots(r, a, b);
                Ok(())
            }
            Cmd::Buy(c) => g.buy(Card::ALL[c]),
            Cmd::Sell(c) => g.sell(Card::ALL[c]),
            Cmd::Aim(i, a) => {
                g.aim(i, a);
                Ok(())
            }
            Cmd::Card(c, a, b) => g.use_card(Card::ALL[c], a, b),
            Cmd::Vehicle(i, q) => {
                g.order_vehicle(i, q);
                Ok(())
            }
            Cmd::Stance(only) => {
                g.cycle_stance(only);
                if only.is_none() {
                    g.pursue = !g.pursue;
                }
                Ok(())
            }
            Cmd::Detonate => g.detonate_c4(),
            Cmd::Rally(a, b) => g.horde_rally(a, b),
            Cmd::Mutate(m, q) => g.horde_mutate(m, q),
            Cmd::Power(n, q) => g.horde_power(Power::ALL[n], q),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum ZTool {
    Rally,
    Mutate(usize),
    Power(usize),
}

#[derive(Clone, Copy, PartialEq)]
pub enum VAct {
    Open,
    Leave,
    /// Seat 1 starts the match as defender (true) or as the zombies.
    Start(bool),
    Perk(usize),
    ClearSpots,
    Ready,
    Tool(ZTool),
    Next,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Stage {
    Lobby,
    Planning,
    Battle,
    Over,
}

enum Event {
    Order(Cmd),
    Ticks(u32),
    Check(u64, u64),
}

pub struct Versus {
    /// When "Leave two players" was last clicked.
    leaving: f64,
    /// 1 or 2, 0 until the server says.
    pub seat: u8,
    pub peer: bool,
    pub stage: Stage,
    pub round: u8,
    /// Which seat defends this round.
    defender: u8,
    /// Sent READY this round, and whether the other side has.
    ready: bool,
    peer_ready: bool,
    /// My planning orders, and those received.
    log: Vec<Cmd>,
    peer_plan: Vec<Cmd>,
    perks: Vec<ZPerk>,
    spots: Vec<P>,
    peer_zplan: (Vec<ZPerk>, Vec<P>),
    queue: VecDeque<Event>,
    out: Vec<String>,
    /// Per round: the defending seat, the share saved, the time survived and whether the defender held.
    pub results: Vec<(u8, f32, f32, bool)>,
    pub tool: ZTool,
    drag: Option<P>,
    desync: bool,
    /// Clock only: the last tick the other side said it reached.
    peer_at: u64,
    /// Seconds since the battle last moved on this screen.
    quiet: f32,
}

/// The clock stops this far ahead of the other side (10 s), so a lost connection costs neither player.
const MAX_LEAD: u64 = 200;

impl Versus {
    fn new() -> Versus {
        Versus { leaving: -10.0, seat: 0, peer: false, stage: Stage::Lobby, round: 0, defender: 1, ready: false, peer_ready: false, log: Vec::new(), peer_plan: Vec::new(), perks: Vec::new(), spots: Vec::new(), peer_zplan: Default::default(), queue: VecDeque::new(), out: Vec::new(), results: Vec::new(), tool: ZTool::Rally, drag: None, desync: false, peer_at: 0, quiet: 0.0 }
    }

    pub fn defending(&self) -> bool {
        self.seat == self.defender
    }

    fn zplan_line(&self) -> String {
        let perks: String = self.perks.iter().map(|k| ZPerk::ALL.iter().position(|x| x == k).unwrap_or(0).to_string()).collect();
        format!("zplan z{perks} {}", self.spots.iter().map(|&q| xy(q)).collect::<Vec<_>>().join(" "))
    }

    fn read_zplan(rest: &str) -> Option<(Vec<ZPerk>, Vec<P>)> {
        let mut w = Words(rest.split_ascii_whitespace());
        let mut perks = Vec::new();
        for c in w.0.next()?.strip_prefix('z')?.chars() {
            let k = *ZPerk::ALL.get(c.to_digit(10)? as usize)?;
            if !perks.contains(&k) && perks.len() < ZPerk::MAX {
                perks.push(k);
            }
        }
        let mut spots = Vec::new();
        while spots.len() < 40 {
            let Some(x) = w.f() else { break };
            spots.push(p(x, w.f()?));
        }
        Some((perks, spots))
    }

    /// The match so far: rounds won by each seat, then who saved more while defending.
    pub fn winner(&self) -> Option<u8> {
        let [a, b] = [1, 2].map(|seat| {
            let wins = self.results.iter().filter(|r| (r.0 == seat) == r.3).count();
            // A fallen round always ends just under the goal, so only the time it lasted counts.
            let mine = self.results.iter().filter(|r| r.0 == seat).fold((0.0, 0.0), |s, r| (s.0 + if r.3 { r.1 } else { 0.0 }, s.1 + r.2));
            (wins, mine.0, mine.1)
        });
        (a.partial_cmp(&b)).and_then(|o| match o {
            std::cmp::Ordering::Greater => Some(1),
            std::cmp::Ordering::Less => Some(2),
            std::cmp::Ordering::Equal => None,
        })
    }
}

/// A number both games must agree on.
fn fingerprint(g: &Game) -> u64 {
    let mut h = (g.civs.len() as u64) << 40 ^ (g.zombies.len() as u64) << 20 ^ g.officers.len() as u64;
    for q in g.civs.iter().step_by(17).map(|c| c.pos).chain(g.zombies.iter().step_by(17).map(|z| z.pos)) {
        h = h.wrapping_mul(1_099_511_628_211) ^ ((q.x.to_bits() as u64) << 32 | q.y.to_bits() as u64);
    }
    h
}

#[cfg(all(target_arch = "wasm32", feature = "coop"))]
mod link {
    #[link(wasm_import_module = "env")]
    extern "C" {
        fn net_open() -> i32;
        fn net_close();
        fn net_send(ptr: *const u8, len: usize);
        fn net_recv(ptr: *mut u8, cap: usize) -> usize;
    }
    /// False when the page was not served by the host program.
    pub fn open() -> bool {
        unsafe { net_open() == 1 }
    }
    pub fn close() {
        unsafe { net_close() }
    }
    pub fn send(text: &str) {
        unsafe { net_send(text.as_ptr(), text.len()) }
    }
    pub fn recv() -> Option<String> {
        let mut buf = [0u8; 4096];
        let n = unsafe { net_recv(buf.as_mut_ptr(), buf.len()) };
        (n > 0).then(|| String::from_utf8_lossy(&buf[..n.min(buf.len())]).into_owned())
    }
}

#[cfg(not(all(target_arch = "wasm32", feature = "coop")))]
mod link {
    pub fn open() -> bool {
        false
    }
    pub fn close() {}
    pub fn send(_: &str) {}
    pub fn recv() -> Option<String> {
        None
    }
}

impl App {
    /// The one way the game is changed by a player.
    pub fn run(&mut self, cmd: Cmd) -> Result<(), &'static str> {
        let Some(v) = &mut self.versus else {
            let before = self.game.equipped;
            let r = cmd.apply(&mut self.game);
            if self.game.equipped != before {
                self.slots = Some(self.game.equipped);
                if !self.progress.locked && crate::keys::store::write(crate::SLOTS_FILE, &crate::sim::slots_to_text(&self.game.equipped)).is_none() {
                    return Err("Could not save the loadout");
                }
            }
            return r;
        };
        // The other side drops what it cannot read (a wall of more than 64 corners): so must we.
        if Cmd::decode(&cmd.encode()).as_ref() != Some(&cmd) {
            return Err("Too many corners for a two-player game");
        }
        match v.stage {
            Stage::Planning if v.defending() && !v.ready => {
                v.log.push(cmd.clone());
                cmd.apply(&mut self.game)
            }
            // The clock orders everything; the other side waits to hear its own order back.
            Stage::Battle => {
                v.out.push(format!("c {}", cmd.encode()));
                if v.seat == 1 {
                    cmd.apply(&mut self.game)
                } else {
                    Ok(())
                }
            }
            _ => Err("Waiting for the other player"),
        }
    }

    /// Both sides build this from the same numbers, so both get the same city and horde places.
    fn versus_city(&mut self, map: &str, stage: usize, seed: u64) {
        let Ok((map, _)) = crate::load_map(map) else { return };
        let mut game = crate::fresh_game(map.clone(), stage, seed);
        crate::sim::horde::versus_tune(&mut game.tune);
        crate::sim::horde::versus_hordes(&mut game, seed);
        let new_city = map.name != self.map.name || game.stage != self.game.stage;
        self.map = map;
        self.round_seed = seed;
        self.cities = None;
        (self.next, self.growth, self.fade, self.leaving) = (None, None, None, false);
        self.snapshot = None;
        self.tool = Tool::None;
        self.points.clear();
        (self.drag, self.aiming, self.corner, self.selected, self.vehicle) = (None, None, None, None, None);
        (self.paused, self.speed, self.accum, self.panel, self.keys_page, self.loadout) = (false, 1.0, 0.0, None, None, false);
        self.game = game;
        self.effects.clear();
        self.trail = Default::default();
        if new_city {
            self.city = crate::view::raster(&self.game);
            self.bridge_lines = crate::view::bridge_lines(&self.game);
            self.cam = crate::view::Cam { quality: self.cam.quality, ..crate::start_cam(&self.game, self.cam.screen) };
        }
        self.bridges_down = crate::down_count(&self.game);
        self.game.dirty = true;
        self.sync();
    }

    /// Seat 1 only: set up the next round and tell the other side.
    fn new_round(&mut self, defender: u8) {
        let (map, stage, seed) = (crate::built_in(&self.map.name).unwrap_or("paris"), self.game.stage, crate::fresh_seed());
        let line = format!("round {} {defender} {map} {stage} {seed}", self.versus.as_ref().map_or(0, |v| v.round) + 1);
        if let Some(v) = &mut self.versus {
            v.out.push(line.clone());
        }
        self.heard(&line);
    }

    /// One line from the server or the other player.
    fn heard(&mut self, line: &str) {
        let Some(v) = &mut self.versus else { return };
        let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
        match verb {
            "seat" => v.seat = rest.parse().unwrap_or(0),
            "full" => {
                self.leave_versus();
                self.say(Err("Two players are already in this game"));
            }
            "gone" => {
                self.leave_versus();
                self.say(Err("Lost the connection to the host"));
            }
            "peer" => {
                let here = rest == "1";
                if v.peer && !here {
                    let seat = v.seat;
                    *v = Versus { seat, ..Versus::new() };
                    self.say(Err("The other player left"));
                } else {
                    v.peer = here;
                }
            }
            "round" => {
                let mut w = rest.split_ascii_whitespace();
                let (Some(n), Some(defender), Some(map), Some(stage), Some(seed)) = (w.next(), w.next(), w.next(), w.next(), w.next()) else { return };
                let (Ok(n), Ok(defender), Ok(stage), Ok(seed)) = (n.parse::<u8>(), defender.parse::<u8>(), stage.parse::<usize>(), seed.parse::<u64>()) else { return };
                let results = if n == 1 { Vec::new() } else { std::mem::take(&mut v.results) };
                *v = Versus { seat: v.seat, peer: true, stage: Stage::Planning, round: n, defender, results, out: std::mem::take(&mut v.out), ..Versus::new() };
                let map = map.to_string();
                self.versus_city(&map, stage, seed);
            }
            "plan" if v.peer_plan.len() < PLAN_LINES => {
                if let Some(c) = Cmd::decode(rest).filter(|c| !c.zombie()) {
                    v.peer_plan.push(c);
                }
            }
            "planned" => v.peer_ready = true,
            "zplan" => {
                if let Some(z) = Versus::read_zplan(rest) {
                    v.peer_zplan = z;
                    v.peer_ready = true;
                }
            }
            "go" if v.seat == 2 && v.stage == Stage::Planning => self.start_round(),
            "c" => {
                if let Some(c) = Cmd::decode(rest).filter(|_| v.stage == Stage::Battle) {
                    // The clock only takes what the other side's role allows.
                    if v.seat == 2 {
                        v.queue.push_back(Event::Order(c));
                    } else if c.zombie() == v.defending() {
                        v.out.push(format!("c {}", c.encode()));
                        let _ = c.apply(&mut self.game);
                    }
                }
            }
            "t" if v.seat == 2 => {
                if let Some(n) = rest.parse().ok().filter(|&n| n <= crate::MAX_STEPS) {
                    v.queue.push_back(Event::Ticks(n));
                }
            }
            "h" if v.seat == 2 => {
                if let Some((t, h)) = rest.split_once(' ') {
                    if let (Ok(t), Ok(h)) = (t.parse(), h.parse()) {
                        v.queue.push_back(Event::Check(t, h));
                    }
                }
            }
            "at" if v.seat == 1 => v.peer_at = rest.parse().unwrap_or(v.peer_at),
            "next" if v.seat == 1 && v.stage == Stage::Over => {
                let d = 3 - v.defender;
                self.new_round(d);
            }
            _ => {}
        }
    }

    fn start_round(&mut self) {
        let Some(v) = &mut self.versus else { return };
        // The clock holds one plan of its own; the other side was sent both.
        let (plan, (perks, spots)) = if v.seat == 1 {
            if v.defending() {
                (v.log.clone(), v.peer_zplan.clone())
            } else {
                (v.peer_plan.clone(), (v.perks.clone(), v.spots.clone()))
            }
        } else {
            (v.peer_plan.clone(), v.peer_zplan.clone())
        };
        if v.seat == 1 {
            v.out.extend(plan.iter().map(|c| format!("plan {}", c.encode())));
            let z = Versus { perks: perks.clone(), spots: spots.clone(), ..Versus::new() };
            v.out.push(z.zplan_line());
            v.out.push("go".into());
        }
        v.stage = Stage::Battle;
        let (map, stage, seed) = (crate::built_in(&self.map.name).unwrap_or("paris"), self.game.stage, self.round_seed);
        self.versus_city(map, stage, seed);
        for c in &plan {
            let _ = c.apply(&mut self.game);
        }
        self.game.horde = Some(Horde::new(perks, spots));
        // A plan that overspends would not start: hand the money back rather than stall the match.
        if self.game.cash < 0 {
            self.game.refund_all();
        }
        // `walls` is filled while planning, which a round never draws.
        self.game.dirty = true;
        self.sync();
        self.game.start();
        self.game.dirty = true;
        self.sync();
    }

    /// Network traffic, once per frame.
    pub fn versus_pump(&mut self) {
        if self.versus.is_none() {
            return;
        }
        while let Some(line) = link::recv() {
            self.heard(&line);
        }
        let Some(v) = &mut self.versus else { return };
        if v.seat == 1 && v.stage == Stage::Planning && v.ready && v.peer_ready {
            self.start_round();
        }
        self.versus_flush();
    }

    fn versus_flush(&mut self) {
        if let Some(v) = &mut self.versus {
            if !v.out.is_empty() {
                link::send(&v.out.join("\n"));
                v.out.clear();
            }
        }
    }

    /// Advance a two-player battle; returns the steps taken. `step` runs one.
    pub fn versus_steps(&mut self, dt: f32) -> u32 {
        let Some(v) = &mut self.versus else { return 0 };
        if v.stage != Stage::Battle {
            return 0;
        }
        let mut steps = 0;
        if v.seat == 1 {
            let due = crate::take_steps(&mut self.accum, dt.min(0.1)).min((v.peer_at + MAX_LEAD).saturating_sub(self.game.tick) as u32);
            let mut unsent = 0;
            for _ in 0..due {
                if self.game.phase != Phase::Battle {
                    break;
                }
                self.trail_mark();
                self.game.step();
                (steps, unsent) = (steps + 1, unsent + 1);
                if self.game.tick % 100 == 0 {
                    let h = fingerprint(&self.game);
                    if let Some(v) = &mut self.versus {
                        v.out.push(format!("t {unsent}\nh {} {h}", self.game.tick));
                    }
                    unsent = 0;
                }
            }
            if let Some(v) = self.versus.as_mut().filter(|_| unsent > 0) {
                v.out.push(format!("t {unsent}"));
            }
            self.trail.alpha = self.accum / DT;
        } else {
            let (start, before) = (macroquad::miniquad::date::now(), self.game.tick / 40);
            while let Some(e) = self.versus.as_mut().and_then(|v| v.queue.pop_front()) {
                match e {
                    Event::Order(c) => {
                        let r = c.apply(&mut self.game);
                        if self.versus.as_ref().is_some_and(|v| c.zombie() != v.defending()) {
                            self.say(r);
                        }
                    }
                    Event::Ticks(n) => {
                        for _ in 0..n {
                            self.trail_mark();
                            self.game.step();
                            steps += 1;
                        }
                    }
                    Event::Check(tick, h) => {
                        if self.game.tick == tick && fingerprint(&self.game) != h {
                            if let Some(v) = &mut self.versus {
                                v.desync = true;
                            }
                        }
                    }
                }
                // Catch up over several frames if this machine is behind.
                if macroquad::miniquad::date::now() - start > 0.03 {
                    break;
                }
            }
            self.trail.alpha = 1.0;
            // Tell the clock how far this side got, so it does not run away.
            if let Some(v) = self.versus.as_mut().filter(|_| self.game.tick / 40 != before) {
                v.out.push(format!("at {}", self.game.tick));
            }
        }
        if let Some(v) = &mut self.versus {
            v.quiet = if steps == 0 { v.quiet + dt } else { 0.0 };
        }
        if matches!(self.game.phase, Phase::Won | Phase::Lost) {
            let (saved, time, held) = (self.game.saved_percent(), self.game.time, self.game.phase == Phase::Won);
            if let Some(v) = &mut self.versus {
                v.stage = Stage::Over;
                v.results.push((v.defender, saved, time, held));
            }
        }
        steps
    }

    pub fn leave_versus(&mut self) {
        if self.versus.take().is_none() {
            return;
        }
        link::close();
        // No round was set up: the city is still the player's own, plan and all.
        if std::mem::take(&mut self.round_seed) == 0 {
            return;
        }
        // The match had its own numbers.
        self.game.tune = Default::default();
        let game = Game::new_stage(self.map.clone(), crate::sim::civ_base(&self.map), crate::SEED, self.game.stage);
        self.restore(game);
    }

    pub fn versus_act(&mut self, a: VAct) {
        if a == VAct::Open {
            if self.custom_map {
                self.say(Err("Two players: built-in maps only"));
            } else if link::open() {
                self.versus = Some(Versus::new());
                self.panel = None;
                self.tool = Tool::None;
                self.points.clear();
            } else {
                self.say(Err("Two players: start tools/host.py and open the address it prints"));
            }
            return;
        }
        // Asked twice: one stray click must not end the match.
        if a == VAct::Leave {
            match &mut self.versus {
                Some(v) if get_time() - v.leaving >= 3.0 => v.leaving = get_time(),
                _ => self.leave_versus(),
            }
            return;
        }
        let Some(v) = &mut self.versus else { return };
        match a {
            VAct::Start(defend) if v.seat == 1 && v.peer && v.stage == Stage::Lobby => self.new_round(if defend { 1 } else { 2 }),
            VAct::Perk(i) if !v.ready => {
                let k = ZPerk::ALL[i];
                if let Some(at) = v.perks.iter().position(|&x| x == k) {
                    v.perks.remove(at);
                } else if v.perks.len() < ZPerk::MAX {
                    v.perks.push(k);
                }
            }
            VAct::ClearSpots if !v.ready => v.spots.clear(),
            VAct::Ready if v.stage == Stage::Planning && !v.ready => {
                if v.defending() {
                    if self.game.cash < 0 {
                        return self.say(Err("Cash below $0"));
                    }
                    if !self.points.is_empty() {
                        return self.say(Err("Finish or cancel the zone first"));
                    }
                    v.ready = true;
                    if v.seat == 2 {
                        v.out.extend(v.log.iter().map(|c| format!("plan {}", c.encode())));
                        v.out.push("planned".into());
                    }
                    self.tool = Tool::None;
                    self.loadout = false;
                } else {
                    v.ready = true;
                    if v.seat == 2 {
                        let line = v.zplan_line();
                        v.out.push(line);
                    }
                }
            }
            VAct::Tool(t) => v.tool = t,
            VAct::Next if v.stage == Stage::Over => {
                if v.seat == 2 {
                    v.out.push("next".into());
                } else if v.peer_at + 40 < self.game.tick {
                    // A slower computer has not seen the end yet: the next round would wipe its result.
                    self.say(Err("Wait: the other player's game is still finishing"));
                } else {
                    let d = 3 - v.defender;
                    self.new_round(d);
                }
            }
            _ => {}
        }
    }

    /// Whether the two-player screens take over from the defender's controls.
    pub fn versus_takes_over(&self) -> bool {
        self.versus.as_ref().is_some_and(|v| v.stage == Stage::Lobby || v.stage == Stage::Over || !v.defending() || v.ready && v.stage == Stage::Planning)
    }

    /// Clicks and keys of the lobby, the zombie player and the result screen.
    pub fn versus_input(&mut self) {
        let Some(v) = &self.versus else { return };
        let zombie = !v.defending() && matches!(v.stage, Stage::Planning | Stage::Battle);
        let (stage, tool, drag) = (v.stage, v.tool, v.drag);
        let at = self.game.clamp(self.cam.to_world(self.mouse));
        if zombie && stage == Stage::Battle {
            let acts = [Act::Slot1, Act::Slot2, Act::Slot3, Act::Slot4, Act::Slot5, Act::Slot6, Act::Slot7, Act::Speed1, Act::Speed2, Act::Speed3, Act::Speed4];
            for (a, t) in acts.into_iter().zip(ztools()) {
                if self.hit(a) {
                    self.versus_act(VAct::Tool(t));
                }
            }
        }
        if is_mouse_button_pressed(MouseButton::Left) {
            if let Some(b) = buttons(self).into_iter().find(|b| b.rect.contains(self.mouse)) {
                return self.act(b.action);
            }
            if !zombie || self.mouse.y < 70.0 || self.mouse.y > screen_height() - BAR {
                return;
            }
            match (stage, tool) {
                (Stage::Planning, _) => {
                    let room = self.game.outbreaks.len();
                    let c = self.game.cell(at);
                    if !self.game.open_terrain(c) || self.game.stage_poly().is_some_and(|poly| !crate::map::point_in(poly, at)) {
                        self.say(Err("Start them on open ground in the stage"));
                    } else if let Some(v) = self.versus.as_mut().filter(|v| !v.ready) {
                        if v.spots.len() == room {
                            v.spots.remove(0);
                        }
                        v.spots.push(at);
                    }
                }
                (_, ZTool::Rally) => {
                    if let Some(v) = &mut self.versus {
                        v.drag = Some(at);
                    }
                }
                (_, ZTool::Mutate(m)) => {
                    let r = self.run(Cmd::Mutate(m, at));
                    self.say(r);
                }
                (_, ZTool::Power(n)) => {
                    let r = self.run(Cmd::Power(n, at));
                    self.say(r);
                }
            }
        }
        if is_mouse_button_released(MouseButton::Left) {
            if let (Some(from), true) = (drag, stage == Stage::Battle) {
                if let Some(v) = &mut self.versus {
                    v.drag = None;
                }
                let r = self.run(Cmd::Rally(from, at));
                self.say(r);
            }
        }
    }

    pub fn versus_draw(&self) {
        let Some(v) = &self.versus else { return };
        let (w, h) = (screen_width(), screen_height());
        let at = self.cam.to_world(self.mouse);
        let ring = |q: P, radius: f32, color: Color, fill: f32| {
            let s = self.cam.to_screen(q);
            draw_circle(s.x, s.y, radius * self.cam.zoom, Color { a: fill, ..color });
            draw_circle_lines(s.x, s.y, radius * self.cam.zoom, 2.0, color);
        };
        // The zombie player has to find their own among thousands of civilians.
        if !v.defending() && v.stage == Stage::Battle {
            let size = (self.cam.zoom * 2.0).max(5.0);
            for z in &self.game.zombies {
                let s = self.cam.to_screen(z.pos);
                let color = if z.kind == Mutant::Plain { Color::new(0.3, 1.0, 0.3, 1.0) } else { Color::new(1.0, 0.25, 0.9, 1.0) };
                draw_rectangle(s.x - size * 0.5, s.y - size * 0.5, size, size, color);
            }
        }
        // Both players see what is coming, so there is time to react.
        for c in self.game.horde.iter().flat_map(|h| &h.casts) {
            let (name, radius, color) = match c.power {
                Some(k) => (k.name(), k.radius(), Color::new(0.85, 0.3, 1.0, 1.0)),
                None => ("Mutating", MUTATE_RADIUS, Color::new(1.0, 0.55, 0.2, 1.0)),
            };
            let coming = c.age < WARNING;
            ring(c.at, radius, color, if coming { 0.05 } else { 0.18 });
            let s = self.cam.to_screen(c.at);
            let label = if coming { format!("{name} in {:.0}", (WARNING - c.age).ceil()) } else { name.to_string() };
            text(&label, s.x - 40.0, s.y, 20.0, WHITE);
        }
        let zombie = !v.defending();
        if zombie && v.stage == Stage::Planning {
            for (i, &q) in v.spots.iter().enumerate() {
                let s = self.cam.to_screen(q);
                draw_circle(s.x, s.y, 10.0, Color::new(0.3, 1.0, 0.5, 0.9));
                text(&(i + 1).to_string(), s.x - 4.0, s.y + 5.0, 18.0, BLACK);
            }
        }
        if zombie && v.stage == Stage::Battle {
            match v.tool {
                ZTool::Rally => {
                    ring(v.drag.unwrap_or(at), RALLY_PICK, Color::new(0.3, 1.0, 0.5, 0.8), 0.08);
                    if let Some(from) = v.drag {
                        let (a, b) = (self.cam.to_screen(from), self.mouse);
                        draw_line(a.x, a.y, b.x, b.y, 3.0, Color::new(0.3, 1.0, 0.5, 0.9));
                    }
                }
                ZTool::Mutate(_) => ring(at, MUTATE_RADIUS, Color::new(1.0, 0.55, 0.2, 0.9), 0.08),
                ZTool::Power(n) => ring(at, Power::ALL[n].radius(), Color::new(0.85, 0.3, 1.0, 0.9), 0.08),
            }
            for r in self.game.horde.iter().flat_map(|h| h.rallies.iter().flatten()) {
                ring(r.at, 12.0, Color::new(0.3, 1.0, 0.5, 0.9), 0.2);
            }
        }

        let top = |lines: &[(String, Color)]| {
            let r = Rect::new(w * 0.5 - 250.0, 46.0, 500.0, 8.0 + 20.0 * lines.len() as f32);
            panel(r);
            for (i, (s, c)) in lines.iter().enumerate() {
                let width = measure_text(s, None, 20, 1.0).width;
                text(s, w * 0.5 - width * 0.5, r.y + 19.0 + i as f32 * 20.0, 20.0, *c);
            }
        };
        let green = Color::new(0.45, 1.0, 0.55, 1.0);
        let gold = Color::new(1.0, 0.95, 0.6, 1.0);
        let left = (ROUND_SECONDS - self.game.time).max(0.0) as u32;
        let role = if zombie { "YOU ARE THE ZOMBIES" } else { "YOU DEFEND" };
        match v.stage {
            Stage::Lobby => {
                panel(Rect::new(w * 0.5 - 330.0, h * 0.5 - 170.0, 660.0, 340.0));
                let lines = [
                    ("TWO PLAYERS".to_string(), 44.0, green),
                    (if v.seat == 0 { "Connecting...".into() } else if !v.peer { "Waiting for the other player to open the same address".into() } else if v.seat == 1 { "Both here. Pick your side for round 1.".into() } else { "Both here. The other player picks the sides.".into() }, 22.0, INK),
                    (format!("Two rounds of {} minutes, then you swap sides.", ROUND_SECONDS as u32 / 60), 18.0, DIM),
                    ("The defender wins a round by keeping enough people alive.".to_string(), 18.0, DIM),
                    ("The goal shows at the top. Below it, the zombies win at once.".to_string(), 18.0, DIM),
                    ("One round each: most people saved wins; both fell: longest defence.".to_string(), 18.0, DIM),
                ];
                let mut y = h * 0.5 - 120.0;
                for (s, size, c) in lines {
                    let width = measure_text(&s, None, size as u16, 1.0).width;
                    text(&s, w * 0.5 - width * 0.5, y, size, c);
                    y += size + 10.0;
                }
            }
            Stage::Planning if v.ready => top(&[("Waiting for the other player to be ready...".into(), INK)]),
            Stage::Planning if zombie => top(&[
                (format!("ROUND {} - {role}: get below {:.0}%", v.round, save_goal(&self.game)), green),
                (format!("Click to place your hordes ({} of {}), pick 2 perks", v.spots.len(), self.game.outbreaks.len()), INK),
            ]),
            Stage::Planning => top(&[(format!("ROUND {} - {role}: keep {:.0}% alive, then READY", v.round, save_goal(&self.game)), green)]),
            Stage::Battle => {
                let mut lines = vec![(format!("{}:{:02}   safe {:.0}% (goal {:.0}%)   {role}", left / 60, left % 60, self.game.saved_percent().floor(), save_goal(&self.game)), INK)];
                if let Some(h) = self.game.horde.as_ref().filter(|_| zombie) {
                    lines.push((format!("Brains {}   zombies {}", h.brains, self.game.zombies.len()), gold));
                }
                if v.quiet > 2.0 {
                    lines.push(("Waiting for the other player's computer...".into(), gold));
                }
                if v.desync {
                    lines.push(("The two games have drifted apart: reload both pages".into(), RED));
                }
                top(&lines);
            }
            Stage::Over => {
                panel(Rect::new(w * 0.5 - 300.0, h * 0.5 - 150.0, 600.0, 300.0));
                let Some(&(_, saved, time, held)) = v.results.last() else { return };
                let mine = |seat: u8| seat == v.seat;
                let (title, c) = if held == v.defending() { ("YOU WIN THE ROUND", green) } else { ("YOU LOSE THE ROUND", RED) };
                let mut lines = vec![(title.to_string(), 44.0, c), (format!("{saved:.1}% of the people left after {}:{:02}", time as u32 / 60, time as u32 % 60), 22.0, INK)];
                for (i, r) in v.results.iter().enumerate() {
                    lines.push((format!("Round {}: {} defended, {:.1}% left after {}:{:02}", i + 1, if mine(r.0) { "you" } else { "the other player" }, r.1, r.2 as u32 / 60, r.2 as u32 % 60), 18.0, DIM));
                }
                if v.results.len() >= 2 {
                    let line = match v.winner() {
                        Some(s) if mine(s) => ("YOU WIN THE MATCH", green),
                        Some(_) => ("THE OTHER PLAYER WINS THE MATCH", RED),
                        None => ("THE MATCH IS A DRAW", INK),
                    };
                    lines.push((line.0.to_string(), 30.0, line.1));
                }
                let mut y = h * 0.5 - 100.0;
                for (s, size, c) in lines {
                    let width = measure_text(&s, None, size as u16, 1.0).width;
                    text(&s, w * 0.5 - width * 0.5, y, size, c);
                    y += size + 8.0;
                }
            }
        }
        if zombie && matches!(v.stage, Stage::Planning | Stage::Battle) {
            panel(Rect::new(0.0, h - BAR, w, BAR));
        }
    }
}

const BAR: f32 = 66.0;

fn ztools() -> [ZTool; 11] {
    use ZTool::*;
    [Rally, Mutate(0), Mutate(1), Mutate(2), Mutate(3), Mutate(4), Mutate(5), Power(0), Power(1), Power(2), Power(3)]
}

/// The two-player buttons of the screen being shown.
pub fn buttons(app: &App) -> Vec<Button> {
    let Some(v) = &app.versus else { return Vec::new() };
    let (w, h) = (screen_width(), screen_height());
    let mut out = Vec::new();
    // The loadout screen covers the whole window.
    if app.loadout {
        return out;
    }
    let act = Action::Versus;
    let leave = button(204.0, 4.0, 160.0, 24.0, if get_time() - v.leaving < 3.0 { "Click again: leave" } else { "Leave two players" }, "", act(VAct::Leave), false);
    match v.stage {
        Stage::Lobby => {
            if v.seat == 1 && v.peer {
                out.push(button(w * 0.5 - 290.0, h * 0.5 + 100.0, 280.0, 44.0, "I defend first", "", act(VAct::Start(true)), true));
                out.push(button(w * 0.5 + 10.0, h * 0.5 + 100.0, 280.0, 44.0, "I play the zombies first", "", act(VAct::Start(false)), true));
            }
        }
        Stage::Over => {
            let label = if v.results.len() >= 2 { "Another round (swap sides)" } else { "Round 2: swap sides" };
            out.push(button(w * 0.5 - 150.0, h * 0.5 + 100.0, 300.0, 40.0, label, "", act(VAct::Next), true));
        }
        Stage::Planning if !v.defending() && !v.ready => {
            for (i, k) in ZPerk::ALL.into_iter().enumerate() {
                out.push(button(8.0 + i as f32 * 330.0, h - BAR + 6.0, 322.0, 26.0, k.name(), "", act(VAct::Perk(i)), v.perks.contains(&k)));
            }
            out.push(button(8.0, h - BAR + 36.0, 200.0, 26.0, "Clear hordes", "", act(VAct::ClearSpots), false));
            out.push(button(w - 188.0, h - BAR + 36.0, 180.0, 26.0, "READY", "", act(VAct::Ready), true));
        }
        Stage::Battle if !v.defending() => {
            let Some(horde) = &app.game.horde else { return out };
            let keys = [Act::Slot1, Act::Slot2, Act::Slot3, Act::Slot4, Act::Slot5, Act::Slot6, Act::Slot7, Act::Speed1, Act::Speed2, Act::Speed3, Act::Speed4];
            let cell = ((w - 8.0) / 6.0).min(220.0);
            for (i, t) in ztools().into_iter().enumerate() {
                let wait = |s: f32| if s > 0.0 { format!("{s:.0}s") } else { String::new() };
                let (name, note) = match t {
                    ZTool::Rally => ("Rally (drag)", wait(horde.rally_wait.ceil())),
                    ZTool::Mutate(m) => (MUTATIONS[m].1, MUTATIONS[m].2.to_string()),
                    ZTool::Power(n) => (Power::ALL[n].name(), if horde.power_wait[n] > 0.0 { wait(horde.power_wait[n].ceil()) } else { Power::ALL[n].cost().to_string() }),
                };
                out.push(button(4.0 + (i % 6) as f32 * cell, h - BAR + 4.0 + (i / 6) as f32 * 30.0, cell - 4.0, 28.0, format!("{} {name}", app.keys.label(keys[i])), note, act(VAct::Tool(t)), v.tool == t));
            }
        }
        _ => {}
    }
    out.push(leave);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_both_fall_the_longer_defence_wins() {
        let mut v = Versus::new();
        v.results = vec![(1, 39.95, 130.0, false), (2, 39.90, 248.0, false)];
        assert_eq!(v.winner(), Some(2));
    }

    #[test]
    fn orders_survive_the_wire_and_junk_does_not() {
        let q = p(1.5, -2.25);
        let all = [
            Cmd::Wall(true, vec![q, p(3.0, 4.0), p(5.0, 6.0)]),
            Cmd::Place(Kind::Oil, q),
            Cmd::Goal(false, q, q, 150.0),
            Cmd::Ability(3, Ability::Medic),
            Cmd::Choose(2, 1, 4),
            Cmd::Card(18, q, q),
            Cmd::Stance(None),
            Cmd::Stance(Some(2)),
            Cmd::Rally(q, q),
            Cmd::Power(3, q),
        ];
        for c in all {
            assert_eq!(Cmd::decode(&c.encode()), Some(c.clone()), "{}", c.encode());
        }
        for junk in ["", "gate", "gate nan 1", "gate 1e30 1", "place 99 1 1", "card 19 0 0 0 0", "unequip 3 0", "swap 0 9 0", "power 4 0 0", "rm -rf /"] {
            assert_eq!(Cmd::decode(junk), None, "{junk}");
        }
    }

    #[test]
    fn the_same_orders_give_the_same_battle() {
        let play = || {
            let (map, _) = crate::load_map("helsinki").unwrap();
            let mut g = crate::fresh_game(map, 1, 42);
            crate::sim::horde::versus_tune(&mut g.tune);
            g.horde = Some(Horde::new(vec![ZPerk::Contagion, ZPerk::Gnaw], Vec::new()));
            g.start();
            for i in 0..600 {
                if i % 100 == 50 {
                    let at = g.zombies[0].pos;
                    let _ = Cmd::Mutate(i / 100 % 3, at).apply(&mut g);
                    let _ = Cmd::Power(0, at).apply(&mut g);
                    let _ = Cmd::Rally(at, g.civs[0].pos).apply(&mut g);
                }
                g.step();
            }
            fingerprint(&g)
        };
        assert_eq!(play(), play());
    }
}
