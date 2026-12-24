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
/// How a win was earned: "" is Normal, "free" is under mutators and does not count.
pub const TAGS: [&str; 5] = ["", "adaptive", "hardcore", "ultra", "free"];

#[derive(Clone, PartialEq, Debug)]
pub struct Progress {
    /// All perks and stages open whatever has been won.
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
        Progress { unlock_all: true, best: Vec::new(), streaks: Vec::new(), other: Vec::new(), locked: false }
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
                None if line == "unlock_all=1" => p.unlock_all = true,
                None if line == "unlock_all=0" => p.unlock_all = false,
                None => p.other.push(line.into()),
            }
        }
        p
    }

    pub fn to_text(&self) -> String {
        let mut s = format!("unlock_all={}\n", self.unlock_all as u8);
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
