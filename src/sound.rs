//! Every sound is made here in code, so there are no files and no licences.

use crate::keys::store;
use crate::map::P;
use crate::sim::{Fx, Game, Kind, Phase};
use crate::sim::VKind;
use crate::view::Cam;
use macroquad::audio::{self, PlaySoundParams};

const RATE: f32 = 22050.0;
/// Sounds playing at once; alarms and explosions may go a little over.
const VOICES: usize = 12;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Clip {
    Rifle,
    Sniper,
    Gun,
    Rail,
    Pistol,
    Launch,
    Boom,
    BigBoom,
    Thud,
    Alarm,
    Scream,
    Growl,
    Plane,
    Rotor,
    Click,
    Rise,
}

const CLIPS: [Clip; 16] = {
    use Clip::*;
    [Rifle, Sniper, Gun, Rail, Pistol, Launch, Boom, BigBoom, Thud, Alarm, Scream, Growl, Plane, Rotor, Click, Rise]
};

impl Clip {
    /// Length in seconds, shortest pause before the same sound starts again, loudness.
    fn spec(self) -> (f32, f32, f32) {
        match self {
            Clip::Rifle => (0.12, 0.09, 0.35),
            Clip::Sniper => (0.6, 0.3, 0.55),
            Clip::Gun => (0.08, 0.07, 0.3),
            Clip::Rail => (0.4, 0.25, 0.4),
            Clip::Pistol => (0.1, 0.12, 0.25),
            Clip::Launch => (0.3, 0.2, 0.5),
            Clip::Boom => (0.8, 0.12, 0.6),
            Clip::BigBoom => (2.0, 0.4, 0.9),
            Clip::Thud => (0.25, 0.5, 0.5),
            Clip::Alarm => (1.6, 4.0, 0.35),
            Clip::Scream => (0.5, 0.8, 0.2),
            Clip::Growl => (0.9, 1.7, 0.4),
            Clip::Plane => (1.2, 1.0, 0.3),
            Clip::Rotor => (1.2, 1.0, 0.35),
            Clip::Click => (0.03, 0.03, 0.4),
            Clip::Rise => (2.8, 0.5, 0.45),
        }
    }

    fn samples(self) -> Vec<f32> {
        let len = self.spec().0;
        let n = (len * RATE) as usize;
        let mut seed = 0x2545_f491u32 ^ self as u32;
        let mut noise = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32 * 2.0 - 1.0
        };
        // One-pole low pass: the smaller `k`, the duller.
        let mut low = 0.0f32;
        let mut lp = move |x: f32, k: f32| {
            low += (x - low) * k;
            low
        };
        let mut phase = 0.0f32;
        let mut osc = move |hz: f32| {
            phase = (phase + hz / RATE).fract();
            phase
        };
        let sine = |p: f32| (p * std::f32::consts::TAU).sin();
        (0..n)
            .map(|i| {
                let t = i as f32 / RATE;
                let decay = |k: f32| (-t * k).exp();
                // Fades both ends, for the sounds that are repeated into a drone.
                let swell = (t / 0.2).min((len - t) / 0.2).clamp(0.0, 1.0);
                let x = match self {
                    Clip::Rifle => lp(noise(), 0.6) * decay(40.0) + sine(osc(140.0)) * decay(35.0) * 0.5,
                    Clip::Sniper => noise() * decay(30.0) + lp(noise(), 0.12) * decay(6.0) * 2.0,
                    Clip::Gun => lp(noise(), 0.4) * decay(60.0) * 1.3,
                    Clip::Rail => (osc(200.0 + 2200.0 * decay(14.0)) * 2.0 - 1.0) * decay(8.0) * 0.7 + noise() * decay(40.0) * 0.4,
                    Clip::Pistol => lp(noise(), 0.8) * decay(55.0),
                    Clip::Launch => sine(osc(60.0 + 70.0 * decay(12.0))) * decay(11.0) + lp(noise(), 0.1) * decay(20.0),
                    Clip::Boom => lp(noise(), 0.09) * decay(5.0) * 3.0,
                    Clip::BigBoom => lp(noise(), 0.04) * decay(2.2) * 4.0 + sine(osc(42.0)) * decay(2.5) * 0.6,
                    Clip::Thud => sine(osc(75.0)) * decay(18.0) + lp(noise(), 0.15) * decay(30.0) * 1.5,
                    Clip::Alarm => sine(osc(600.0 + 300.0 * sine((t / 0.8).fract()).abs())) * swell * 0.7,
                    Clip::Scream => {
                        let hz = 900.0 + 250.0 * decay(5.0) + 45.0 * sine((t * 11.0).fract());
                        let p = osc(hz);
                        (sine(p) + sine((p * 2.0).fract()) * 0.4) * (t * 30.0).min(1.0) * decay(6.0)
                    }
                    Clip::Growl => {
                        let saw = osc(72.0 + 14.0 * sine((t * 1.3).fract())) * 2.0 - 1.0;
                        lp(saw + noise() * 0.6, 0.08) * (1.0 + 0.6 * sine((t * 23.0).fract())) * swell * 1.6
                    }
                    Clip::Plane => lp((osc(92.0) * 2.0 - 1.0) + noise() * 0.5, 0.07) * swell * 1.8,
                    Clip::Rotor => lp(noise(), 0.1) * (0.5 + 0.5 * sine((t * 11.0).fract())).powi(3) * swell * 3.5,
                    // Wind that brightens, over a slowly climbing hum: the city limits growing.
                    Clip::Rise => {
                        let up = t / len;
                        let hum = sine(osc(70.0 + 70.0 * up));
                        (lp(noise(), 0.02 + 0.10 * up) * 1.6 + hum * 0.35) * (up * 3.0).min(1.0) * ((1.0 - up) * 3.0).min(1.0)
                    }
                    Clip::Click => sine(osc(1100.0)) * decay(150.0),
                };
                x.clamp(-1.0, 1.0)
            })
            .collect()
    }

    /// The samples as a 16 bit mono WAV file.
    fn wav(self) -> Vec<u8> {
        let data = self.samples();
        let bytes = data.len() as u32 * 2;
        let mut out = Vec::with_capacity(44 + bytes as usize);
        out.extend(b"RIFF");
        out.extend((36 + bytes).to_le_bytes());
        out.extend(b"WAVEfmt ");
        out.extend(16u32.to_le_bytes());
        out.extend([1u16, 1].iter().flat_map(|v| v.to_le_bytes()));
        out.extend([RATE as u32, RATE as u32 * 2].iter().flat_map(|v| v.to_le_bytes()));
        out.extend([2u16, 16].iter().flat_map(|v| v.to_le_bytes()));
        out.extend(b"data");
        out.extend(bytes.to_le_bytes());
        out.extend(data.iter().flat_map(|&x| ((x * 32000.0) as i16).to_le_bytes()));
        out
    }
}

pub struct Sounds {
    /// In `CLIPS` order. Empty until loaded, and in tests and screenshot runs: nothing plays.
    clips: Vec<audio::Sound>,
    /// 0 to 100 in steps of 10.
    pub volume: u32,
    pub muted: bool,
    /// When each sound playing now ends.
    voices: Vec<f64>,
    /// Earliest next start of each sound.
    ready: [f64; CLIPS.len()],
    clock: f64,
    /// The battle as last heard, to notice what changed.
    time: f32,
    breaches: usize,
    civs: usize,
    /// The wall and gate cells standing when the battle was first heard, and their health then.
    walls: Option<Vec<(usize, f32)>>,
    walls_at: f64,
}

impl Sounds {
    pub fn new() -> Sounds {
        let saved = store::read("sound").ok().flatten().unwrap_or_default();
        let mut words = saved.split_whitespace();
        let volume = words.next().and_then(|w| w.parse().ok()).unwrap_or(60).min(100);
        let muted = words.next() == Some("muted");
        Sounds { clips: Vec::new(), volume, muted, voices: Vec::new(), ready: [0.0; CLIPS.len()], clock: 0.0, time: 0.0, breaches: 0, civs: 0, walls: None, walls_at: 0.0 }
    }

    pub async fn load(&mut self) {
        for c in CLIPS {
            match audio::load_sound_from_bytes(&c.wav()).await {
                Ok(s) => self.clips.push(s),
                Err(e) => return eprintln!("No sound: {e}"),
            }
        }
    }

    pub fn save(&self) -> Result<(), &'static str> {
        let state = if self.muted { "muted" } else { "on" };
        store::write("sound", &format!("{} {state}", self.volume)).ok_or("Could not save the volume")
    }

    pub fn click(&mut self) {
        self.play(Clip::Click, 1.0);
    }

    /// The city limits grow.
    pub fn rise(&mut self) {
        self.play(Clip::Rise, 1.0);
    }

    /// Takes a voice if the sound is due and there is room.
    fn admit(&mut self, c: Clip) -> bool {
        let (len, gap, _) = c.spec();
        let now = self.clock;
        self.voices.retain(|&end| end > now);
        let room = VOICES + if matches!(c, Clip::Alarm | Clip::Boom | Clip::BigBoom | Clip::Click) { 4 } else { 0 };
        if now < self.ready[c as usize] || self.voices.len() >= room {
            return false;
        }
        self.ready[c as usize] = now + gap as f64;
        self.voices.push(now + len as f64);
        true
    }

    fn play(&mut self, c: Clip, near: f32) {
        let volume = c.spec().2 * near * self.volume as f32 / 100.0;
        if self.muted || volume < 0.01 || !self.admit(c) {
            return;
        }
        if let Some(sound) = self.clips.get(c as usize) {
            audio::play_sound(sound, PlaySoundParams { looped: false, volume });
        }
    }

    /// One frame of the battle: call before the effects are taken out of `g.fx`.
    pub fn frame(&mut self, g: &Game, cam: &Cam, paused: bool, dt: f32) {
        self.clock += dt as f64;
        if g.phase != Phase::Battle || paused || g.time < self.time {
            self.time = g.time;
            (self.breaches, self.civs) = (g.breaches.len(), g.civs.len());
            self.walls = None;
            return;
        }
        self.time = g.time;
        for (c, at) in self.events(g) {
            let near = near(cam, at);
            self.play(c, near);
        }
    }

    /// What can be heard now and where. Only looks for sounds that are due.
    fn events(&mut self, g: &Game) -> Vec<(Clip, P)> {
        let mut out: Vec<(Clip, P)> = Vec::new();
        let due = |s: &Sounds, c: Clip, out: &[(Clip, P)]| s.clock >= s.ready[c as usize] && out.iter().all(|o| o.0 != c);
        for fx in &g.fx {
            match *fx {
                Fx::Boom(at, r) => {
                    let c = if r >= 40.0 { Clip::BigBoom } else { Clip::Boom };
                    if due(self, c, &out) {
                        out.push((c, at));
                    }
                }
                Fx::Launch(at) => {
                    if due(self, Clip::Launch, &out) {
                        out.push((Clip::Launch, at));
                    }
                }
                Fx::Shot(from, _) => {
                    let guns = [Clip::Rifle, Clip::Sniper, Clip::Gun, Clip::Rail, Clip::Pistol];
                    if !guns.iter().any(|&c| due(self, c, &out)) {
                        continue;
                    }
                    // Who fired: the gun or vehicle standing where the shot starts, else an officer.
                    let c = match g.units.iter().find(|u| (u.pos.x, u.pos.y) == (from.x, from.y)).map(|u| u.kind) {
                        Some(Kind::Sniper) => Clip::Sniper,
                        Some(Kind::Turret) => Clip::Gun,
                        Some(Kind::Railgun) => Clip::Rail,
                        Some(_) => Clip::Rifle,
                        None if g.vehicles.iter().any(|v| (v.pos.x, v.pos.y) == (from.x, from.y)) => Clip::Gun,
                        None => Clip::Pistol,
                    };
                    if due(self, c, &out) {
                        out.push((c, from));
                    }
                }
            }
        }
        if g.breaches.len() > self.breaches && due(self, Clip::Alarm, &out) {
            // As loud wherever the view is: it is a warning.
            out.push((Clip::Alarm, P { x: f32::NAN, y: f32::NAN }));
        }
        self.breaches = g.breaches.len();
        if g.civs.len() < self.civs && due(self, Clip::Scream, &out) {
            // The bitten rise at once, so the newest zombie is where it happened.
            if let Some(at) = g.rising.last().map(|r| r.1).or_else(|| g.zombies.last().map(|z| z.pos)) {
                out.push((Clip::Scream, at));
            }
        }
        self.civs = g.civs.len();
        // Walls losing health, compared twice a second.
        if self.clock >= self.walls_at {
            self.walls_at = self.clock + 0.5;
            // Nothing is built during a battle, so the whole map is searched only once.
            let walls = self.walls.get_or_insert_with(|| g.wall_hp.iter().copied().enumerate().filter(|w| w.1 > 0.0).collect());
            if let Some(&(c, _)) = walls.iter().find(|w| g.wall_hp[w.0] < w.1) {
                out.push((Clip::Thud, g.center(c)));
            }
            walls.iter_mut().for_each(|w| w.1 = g.wall_hp[w.0]);
        }
        if due(self, Clip::Growl, &out) && !g.zombies.is_empty() {
            // Any one of the horde; nearer ones are heard louder.
            let i = (self.clock * 7919.0) as usize % g.zombies.len();
            out.push((Clip::Growl, g.zombies[i].pos));
        }
        if due(self, Clip::Plane, &out) {
            let gunship = g.vehicles.iter().find(|v| v.kind == VKind::Gunship && v.away <= 0.0).map(|v| v.pos);
            if let Some(at) = gunship.or_else(|| g.drops.first().map(|d| d.plane())) {
                out.push((Clip::Plane, at));
            }
        }
        if due(self, Clip::Rotor, &out) {
            if let Some(v) = g.vehicles.iter().find(|v| matches!(v.kind, VKind::Helicopter | VKind::Medivac) && v.away <= 0.0) {
                out.push((Clip::Rotor, v.pos));
            }
        }
        out
    }
}

/// 1 in the middle of the view, fading with the distance from it. No position: heard everywhere.
fn near(cam: &Cam, at: P) -> f32 {
    if at.x.is_nan() {
        return 1.0;
    }
    let half = cam.screen.0 * 0.5 / cam.zoom;
    let d = at.dist(cam.center) / half.max(1.0);
    1.0 / (1.0 + 2.0 * d * d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::p;

    #[test]
    fn every_clip_is_a_wav_that_makes_noise() {
        for (i, c) in CLIPS.into_iter().enumerate() {
            assert_eq!(c as usize, i);
            let s = c.samples();
            assert_eq!(s.len(), (c.spec().0 * RATE) as usize);
            assert!(s.iter().any(|x| x.abs() > 0.3) && s.iter().all(|x| x.abs() <= 1.0), "{c:?}");
            assert_eq!(c.wav().len(), 44 + s.len() * 2);
        }
    }

    #[test]
    fn a_crowd_of_sounds_is_limited() {
        let mut s = Sounds::new();
        assert!(s.admit(Clip::Rifle) && !s.admit(Clip::Rifle), "the same sound waits its turn");
        for i in 0..2000 {
            s.clock += 0.001;
            s.admit(CLIPS[i % CLIPS.len()]);
            assert!(s.voices.len() <= VOICES + 4, "{}", s.voices.len());
        }
    }

    #[test]
    fn a_battle_is_heard() {
        let mut g = Game::new(crate::sim::tests::test_map(), 0, 1);
        g.phase = Phase::Battle;
        let mut s = Sounds::new();
        s.clock = 1.0;
        let at = p(10.0, 10.0);
        g.fx = vec![Fx::Boom(at, 50.0), Fx::Launch(at), Fx::Shot(at, at)];
        g.breaches.push(at);
        let heard: Vec<Clip> = s.events(&g).iter().map(|e| e.0).collect();
        assert_eq!(heard, [Clip::BigBoom, Clip::Launch, Clip::Pistol, Clip::Alarm]);
        g.fx.clear();
        assert!(s.events(&g).is_empty(), "an old breach is not a new one");
    }

    #[test]
    fn near_is_louder_than_far() {
        let cam = Cam::cover(1000.0, 800.0, (1600.0, 900.0), p(500.0, 400.0), 0.0);
        assert!(near(&cam, p(500.0, 400.0)) > near(&cam, p(900.0, 400.0)));
    }
}
