//! Campaign progress: the best score per city and stage, and which perks that unlocks.
//! Saved like the key bindings. Lines it does not understand are written back as they were, and a
//! save that cannot be read is left alone until the player resets.

use crate::keys::store;
use crate::sim::Perk;

/// Every perk, what unlocks it: a city's first stage (false) or all of its stages (true).
pub const UNLOCKS: [(Perk, &str, bool); 8] = [
    (Perk::ExtraZones, "helsinki", false),
    (Perk::QuickDeploy, "helsinki", true),
    (Perk::WeakBridges, "kotka", false),
    (Perk::HotterFire, "kotka", true),
    (Perk::GasBlasts, "paris", false),
    (Perk::ExplodingOfficers, "paris", true),
    (Perk::FlammableGas, "paris-north", false),
    (Perk::CollapseGas, "paris-north", true),
];
const FILE: &str = "progress";

#[derive(Clone, PartialEq, Debug)]
pub struct Progress {
    /// All perks and stages open whatever has been won.
    pub unlock_all: bool,
    /// (city, stage, best score in percent); a stage is cleared when it is here.
    best: Vec<(String, usize, f32)>,
    other: Vec<String>,
    /// The save could not be read, or this run must not save.
    pub locked: bool,
}

impl Default for Progress {
    fn default() -> Progress {
        Progress { unlock_all: true, best: Vec::new(), other: Vec::new(), locked: false }
    }
}

impl Progress {
    pub fn from_text(s: &str) -> Progress {
        let mut p = Progress::default();
        for line in s.lines() {
            let score = line.split_once('=').and_then(|(k, v)| {
                let (city, stage) = k.split_once('.')?;
                let v: f32 = v.parse().ok().filter(|v| (0.0..=100.0).contains(v))?;
                Some((city, stage.parse().ok().filter(|&n| n > 0)?, v))
            });
            match score {
                Some((city, stage, v)) => {
                    p.record(city, stage, v);
                }
                None if line == "unlock_all=1" => p.unlock_all = true,
                None if line == "unlock_all=0" => p.unlock_all = false,
                None => p.other.push(line.into()),
            }
        }
        p
    }

    pub fn to_text(&self) -> String {
        let mut s = format!("unlock_all={}\n", self.unlock_all as u8);
        for (city, stage, score) in &self.best {
            s += &format!("{city}.{stage}={score}\n");
        }
        for line in &self.other {
            s += line;
            s += "\n";
        }
        s
    }

    /// Note a win; true when that changed anything.
    pub fn record(&mut self, city: &str, stage: usize, score: f32) -> bool {
        match self.best.iter_mut().find(|b| b.0 == city && b.1 == stage) {
            Some(b) if b.2 >= score => false,
            Some(b) => {
                b.2 = score;
                true
            }
            None => {
                self.best.push((city.into(), stage, score));
                true
            }
        }
    }

    pub fn best(&self, city: &str, stage: usize) -> Option<f32> {
        self.best.iter().find(|b| b.0 == city && b.1 == stage).map(|b| b.2)
    }

    /// The first stage not yet won; the last one when all are.
    pub fn next_stage(&self, city: &str, stages: usize) -> usize {
        (1..=stages).find(|&s| self.best(city, s).is_none()).unwrap_or(stages)
    }

    pub fn stage_open(&self, city: &str, stage: usize) -> bool {
        self.unlock_all || (1..stage).all(|s| self.best(city, s).is_some())
    }

    /// `stages` is how many the perk's city has.
    pub fn unlocked(&self, perk: Perk, stages: impl Fn(&str) -> usize) -> bool {
        let Some(&(_, city, all)) = UNLOCKS.iter().find(|u| u.0 == perk) else { return true };
        self.unlock_all || (1..=if all { stages(city) } else { 1 }).all(|s| self.best(city, s).is_some())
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
        assert!(Progress::default().unlock_all);
        let mut p = Progress::from_text("unlock_all=0\nparis.1=12.5\nparis.2=oops\nfuture=thing\nparis.3=NaN\n\u{0}\u{1}");
        assert_eq!((p.best("paris", 1), p.best("paris", 2), p.next_stage("paris", 3)), (Some(12.5), None, 2));
        assert!(!p.record("paris", 1, 3.0) && p.record("paris", 1, 40.0));
        assert_eq!(Progress::from_text(&p.to_text()), p);
        assert!(p.to_text().contains("paris.2=oops\nfuture=thing"));
        p.reset();
        assert_eq!((p.best("paris", 1), p.unlock_all), (None, false));
    }

    #[test]
    fn perks_and_stages_open_by_wins() {
        let three = |_: &str| 3;
        let mut p = Progress { unlock_all: false, ..Default::default() };
        assert!(UNLOCKS.iter().all(|u| !p.unlocked(u.0, three)));
        assert!(p.stage_open("kotka", 1) && !p.stage_open("kotka", 2));
        p.record("kotka", 1, 10.0);
        assert!(p.unlocked(Perk::WeakBridges, three) && !p.unlocked(Perk::HotterFire, three) && p.stage_open("kotka", 2));
        p.record("kotka", 2, 10.0);
        p.record("kotka", 3, 10.0);
        assert!(p.unlocked(Perk::HotterFire, three) && !p.unlocked(Perk::GasBlasts, three));
        p.unlock_all = true;
        assert!(UNLOCKS.iter().all(|u| p.unlocked(u.0, three)));
    }
}
