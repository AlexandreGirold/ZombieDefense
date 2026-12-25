//! Campaign progress: the best score per city and stage, and what that unlocks.
//! Saved like the key bindings. Lines it does not understand are written back as they were, and a
//! save that cannot be read is left alone until the player resets.

use crate::keys::store;
use crate::sim::{Card, Deploy, Item, Kind, Perk, VKind};

const fn unit(k: Kind) -> Item {
    Item::Deploy(Deploy::Unit(k))
}
const fn ride(k: VKind) -> Item {
    Item::Card(Card::Vehicle(k))
}

/// What opens at 1, 2, ... different stages won, in any city. Units and cards not listed are open
/// from the start; perks go by city (`UNLOCKS`).
pub const TIERS: [&[Item]; 10] = [
    &[unit(Kind::Oil), unit(Kind::Napalm), ride(VKind::Helicopter), Item::Card(Card::CallToArms)],
    &[unit(Kind::Howitzer), ride(VKind::Tank)],
    &[unit(Kind::FireMortar), ride(VKind::Bulldozer), Item::Card(Card::FireBomb)],
    &[unit(Kind::ChemMine), unit(Kind::GasMortar), ride(VKind::Bus), Item::Card(Card::Gas)],
    &[unit(Kind::Mlrs), Item::Card(Card::Cluster), Item::Card(Card::SeekDestroy)],
    &[unit(Kind::Railgun), ride(VKind::Medivac), Item::Card(Card::Demolition)],
    &[Item::Deploy(Deploy::Ship), ride(VKind::Gunship)],
    &[Item::Card(Card::Cruise)],
    &[Item::Card(Card::Cure)],
    &[Item::Card(Card::Nuke)],
];

/// Wins after which the player is a veteran, and what that gives in every later single-player stage.
pub const VETERAN: [(usize, &str); 2] = [(4, "+1 skill point every stage"), (8, "+10% starting cash")];

/// How many wins a unit or card needs; 0 when open from the start.
pub fn wins_needed(item: Item) -> usize {
    TIERS.iter().position(|t| t.contains(&item)).map_or(0, |i| i + 1)
}

/// Every perk, what unlocks it: a city's first this many stages (0 for all of them).
pub const UNLOCKS: [(Perk, &str, usize); 8] = [
    (Perk::ExtraZones, "helsinki", 1),
    (Perk::QuickDeploy, "helsinki", 0),
    (Perk::WeakBridges, "kotka", 1),
    (Perk::HotterFire, "kotka", 0),
    (Perk::GasBlasts, "paris", 1),
    (Perk::FlammableGas, "paris", 2),
    (Perk::ExplodingOfficers, "paris", 3),
    (Perk::CollapseGas, "paris", 0),
];
/// Wins from before Paris North and the three stages of the old central map became one city.
const EARLIER: [(Perk, &str, usize); 3] = [(Perk::ExplodingOfficers, "paris", 3), (Perk::FlammableGas, "paris-north", 1), (Perk::CollapseGas, "paris-north", 3)];
const FILE: &str = "progress";
/// How a win was earned: "" is Normal, "free" is under mutators and does not count.
pub const TAGS: [&str; 5] = ["", "adaptive", "hardcore", "ultra", "free"];

#[derive(Clone, PartialEq, Debug)]
pub struct Progress {
    /// Everything and every stage open whatever has been won.
    pub unlock_all: bool,
    /// (city, stage, tag, best score in percent); a stage is cleared when it is here.
    best: Vec<(String, usize, &'static str, f32)>,
    /// (city, Adaptive wins in a row, or losses when negative).
    streaks: Vec<(String, i32)>,
    other: Vec<String>,
    /// The save could not be read, or this run must not save.
    pub locked: bool,
}

impl Default for Progress {
    fn default() -> Progress {
        Progress { unlock_all: false, best: Vec::new(), streaks: Vec::new(), other: Vec::new(), locked: false }
    }
}

impl Progress {
    pub fn from_text(s: &str) -> Progress {
        let mut p = Progress::default();
        for line in s.lines() {
            if let Some((city, n)) = line.strip_prefix("streak.").and_then(|l| l.split_once('=')).and_then(|(c, v)| Some((c, v.parse().ok()?))) {
                p.streaks.push((city.into(), n));
                continue;
            }
            let score = line.split_once('=').and_then(|(k, v)| {
                let (city, stage) = k.split_once('.')?;
                let (stage, tag) = stage.split_once('.').unwrap_or((stage, ""));
                let tag = *TAGS.iter().find(|&&t| t == tag)?;
                let v: f32 = v.parse().ok().filter(|v| (0.0..=100.0).contains(v))?;
                Some((city, stage.parse().ok().filter(|&n| n > 0)?, tag, v))
            });
            match score {
                Some((city, stage, tag, v)) => {
                    p.record_as(city, stage, tag, v);
                }
                None if line == "everything=1" => p.unlock_all = true,
                // "unlock_all=1" was in every older save just for being the default then.
                None if line == "everything=0" || line.starts_with("unlock_all=") => {}
                None => p.other.push(line.into()),
            }
        }
        p
    }

    pub fn to_text(&self) -> String {
        let mut s = format!("everything={}\n", self.unlock_all as u8);
        for (city, stage, tag, score) in &self.best {
            let dot = if tag.is_empty() { "" } else { "." };
            s += &format!("{city}.{stage}{dot}{tag}={score}\n");
        }
        for (city, n) in &self.streaks {
            s += &format!("streak.{city}={n}\n");
        }
        for line in &self.other {
            s += line;
            s += "\n";
        }
        s
    }

    /// Note a Normal win; true when that changed anything.
    #[cfg(test)]
    pub fn record(&mut self, city: &str, stage: usize, score: f32) -> bool {
        self.record_as(city, stage, "", score)
    }

    pub fn record_as(&mut self, city: &str, stage: usize, tag: &'static str, score: f32) -> bool {
        match self.best.iter_mut().find(|b| b.0 == city && b.1 == stage && b.2 == tag) {
            Some(b) if b.3 >= score => false,
            Some(b) => {
                b.3 = score;
                true
            }
            None => {
                self.best.push((city.into(), stage, tag, score));
                true
            }
        }
    }

    /// Best ranked score.
    pub fn best(&self, city: &str, stage: usize) -> Option<f32> {
        self.best.iter().filter(|b| b.0 == city && b.1 == stage && b.2 != "free").map(|b| b.3).reduce(f32::max)
    }

    pub fn won_as(&self, city: &str, stage: usize, tag: &str) -> bool {
        self.best.iter().any(|b| b.0 == city && b.1 == stage && b.2 == tag)
    }

    pub fn streak(&self, city: &str) -> i32 {
        self.streaks.iter().find(|s| s.0 == city).map_or(0, |s| s.1)
    }

    /// An Adaptive battle ended.
    pub fn settle(&mut self, city: &str, won: bool) {
        let n = self.streak(city);
        let n = if won { n.max(0) + 1 } else { n.min(0) - 1 }.clamp(-4, 5);
        self.streaks.retain(|s| s.0 != city);
        self.streaks.push((city.into(), n));
    }

    /// The first stage not yet won; the last one when all are.
    pub fn next_stage(&self, city: &str, stages: usize) -> usize {
        (1..=stages).find(|&s| self.best(city, s).is_none()).unwrap_or(stages)
    }

    pub fn stage_open(&self, city: &str, stage: usize) -> bool {
        self.unlock_all || (1..stage).all(|s| self.best(city, s).is_some())
    }

    /// Different stages won, unranked games aside.
    pub fn wins(&self) -> usize {
        let mut won: Vec<(&str, usize)> = self.best.iter().filter(|b| b.2 != "free").map(|b| (b.0.as_str(), b.1)).collect();
        won.sort_unstable();
        won.dedup();
        won.len()
    }

    /// How many of the `VETERAN` bonuses are earned.
    pub fn veteran(&self) -> u8 {
        VETERAN.iter().filter(|v| self.wins() >= v.0).count() as u8
    }

    /// `stages` is how many a perk's city has.
    pub fn unlocked(&self, item: Item, stages: impl Fn(&str) -> usize) -> bool {
        let perk = match item {
            Item::Perk(p) => p,
            _ => return self.unlock_all || self.wins() >= wins_needed(item),
        };
        let Some(&(_, city, n)) = UNLOCKS.iter().find(|u| u.0 == perk) else { return true };
        let won = |city: &str, n: usize| (1..=n).all(|s| self.best(city, s).is_some());
        self.unlock_all || won(city, if n == 0 { stages(city) } else { n }) || EARLIER.iter().any(|e| e.0 == perk && won(e.1, e.2))
    }

    /// Forget every win; the unlock switch stays as it is.
    pub fn reset(&mut self) {
        *self = Progress { unlock_all: self.unlock_all, ..Default::default() };
    }

    pub fn load() -> Progress {
        match store::read(FILE) {
            Ok(s) => Progress::from_text(&s.unwrap_or_default()),
            Err(()) => Progress { locked: true, ..Default::default() },
        }
    }

    pub fn save(&self) -> Result<(), &'static str> {
        if self.locked {
            return Err("Progress not saved: the old save cannot be read");
        }
        store::write(FILE, &self.to_text()).ok_or("Could not save progress")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wins_persist_and_junk_survives() {
        assert_eq!(Progress::from_text(""), Progress::default());
        assert!(!Progress::default().unlock_all);
        let mut p = Progress::from_text("unlock_all=1\nparis.1=12.5\nparis.2=oops\nfuture=thing\nparis.3=NaN\n\u{0}\u{1}");
        assert_eq!((p.best("paris", 1), p.best("paris", 2), p.next_stage("paris", 3), p.unlock_all), (Some(12.5), None, 2, false));
        assert!(!p.record("paris", 1, 3.0) && p.record("paris", 1, 40.0));
        assert_eq!(Progress::from_text(&p.to_text()), p);
        assert!(p.to_text().contains("paris.2=oops\nfuture=thing"));
        p.reset();
        assert_eq!((p.best("paris", 1), p.unlock_all), (None, false));
    }

    #[test]
    fn modes_and_streaks_persist() {
        let mut p = Progress { unlock_all: false, ..Default::default() };
        p.record_as("kotka", 1, "ultra", 20.0);
        p.record_as("kotka", 2, "free", 50.0);
        p.settle("kotka", false);
        p.settle("kotka", false);
        let q = Progress::from_text(&p.to_text());
        assert_eq!(q, p);
        assert_eq!((q.best("kotka", 1), q.best("kotka", 2), q.streak("kotka")), (Some(20.0), None, -2));
        assert!(q.won_as("kotka", 1, "ultra") && q.won_as("kotka", 2, "free") && !q.won_as("kotka", 1, ""));
        p.settle("kotka", true);
        assert_eq!(p.streak("kotka"), 1);
    }

    #[test]
    fn perks_and_stages_open_by_wins() {
        let three = |_: &str| 3;
        let mut p = Progress { unlock_all: false, ..Default::default() };
        assert!(UNLOCKS.iter().all(|u| !p.unlocked(Item::Perk(u.0), three)));
        assert!(p.stage_open("kotka", 1) && !p.stage_open("kotka", 2));
        p.record("kotka", 1, 10.0);
        assert!(p.unlocked(Item::Perk(Perk::WeakBridges), three) && !p.unlocked(Item::Perk(Perk::HotterFire), three) && p.stage_open("kotka", 2));
        p.record("kotka", 2, 10.0);
        p.record("kotka", 3, 10.0);
        assert!(p.unlocked(Item::Perk(Perk::HotterFire), three) && !p.unlocked(Item::Perk(Perk::GasBlasts), three));
        p.unlock_all = true;
        assert!(UNLOCKS.iter().all(|u| p.unlocked(Item::Perk(u.0), three)));
    }

    #[test]
    fn perks_won_on_the_old_paris_maps_stay() {
        let six = |_: &str| 6;
        let mut p = Progress::default();
        for stage in 1..=3 {
            p.record("paris-north", stage, 10.0);
        }
        assert!(p.unlocked(Item::Perk(Perk::FlammableGas), six) && p.unlocked(Item::Perk(Perk::CollapseGas), six));
        assert!(!p.unlocked(Item::Perk(Perk::ExplodingOfficers), six));
    }

    #[test]
    fn units_and_cards_open_with_wins() {
        let three = |_: &str| 3;
        let mut p = Progress::default();
        // The starting hand is open; every tier item is shut and listed once.
        for row in crate::sim::default_slots() {
            assert!(row.iter().flatten().all(|&i| p.unlocked(i, three)));
        }
        let all: Vec<Item> = TIERS.iter().flat_map(|t| t.iter().copied()).collect();
        assert!(all.iter().enumerate().all(|(n, i)| !all[..n].contains(i) && !p.unlocked(*i, three)));
        p.record_as("paris", 1, "free", 50.0);
        assert_eq!((p.wins(), p.veteran()), (0, 0));
        p.record("paris", 1, 50.0);
        p.record_as("paris", 1, "ultra", 50.0);
        assert!(p.wins() == 1 && p.unlocked(unit(Kind::Oil), three) && !p.unlocked(unit(Kind::Howitzer), three));
        for (city, stage) in [("paris", 2), ("paris", 3), ("kotka", 1)] {
            p.record(city, stage, 50.0);
        }
        assert_eq!((p.wins(), p.veteran()), (4, 1));
    }
}
