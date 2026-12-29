mod city_ui;
mod keys;
mod growth;
mod loadout_ui;
mod map;
#[cfg(not(target_arch = "wasm32"))]
mod model_shots;
mod models;
mod progress;
#[cfg(not(target_arch = "wasm32"))]
mod shots;
mod sim;
mod sound;
mod tuning;
mod tuning_vehicles;
mod ui;
mod vehicle_view;
mod versus;
mod view;

use keys::{Act, Keys};
use macroquad::prelude::*;
use map::{p, Ability, Map, P};
use sim::{Card, Deploy, Item, Game, Kind, Mode, Phase, Rules, DT, GATE_COST};
use view::{Cam, Effect, Trail};
use versus::{Cmd, VAct, Versus};

const PARIS: &str = include_str!("../maps/paris-city.map");
const HELSINKI: &str = include_str!("../maps/helsinki.map");
const KOTKA: &str = include_str!("../maps/kotka.map");
const PARIS_ELEV: &str = include_str!("../maps/paris-city.elev");
const HELSINKI_ELEV: &str = include_str!("../maps/helsinki.elev");
const KOTKA_ELEV: &str = include_str!("../maps/kotka.elev");
const SEED: u64 = 7;
const MAX_STEPS: u32 = 12;
/// Once a frame has spent this many real seconds stepping the battle, it goes on to draw.
const STEP_BUDGET: f64 = 0.012;

#[derive(Clone, Copy, PartialEq)]
pub enum Tool {
    None,
    Place(Kind),
    Zone,
    Wall,
    Gate,
    Corridor,
    Hold,
    Upgrade,
    Refund,
    Card(Card),
    /// Moor a battleship (planning).
    Ship,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Pick(Tool),
    Ready,
    RefundAll,
    Pause,
    Speed(f32),
    Detonate,
    Retry,
    NewPlan,
    SwitchMap,
    Classes,
    Ranges,
    View(u8),
    Panel,
    /// Control panel: knob index and direction.
    Turn(usize, i32),
    ResetTuning,
    NextStage,
    /// Choose the selected special building's ability.
    Ability(Ability),
    /// Police station: guard walls or pursue.
    Pursue(usize),
    Loadout,
    /// Control panel: the other page.
    Page,
    /// Control panel: next graphics quality.
    Quality,
    /// Unit panel: upgrade or refund this unit.
    LevelUp(usize),
    SellUnit(usize),
    /// Gate panel: upgrade or refund this gate.
    LevelGate(usize),
    SellGate(usize),
    /// Volume up or down a step.
    Volume(i32),
    Mute,
    /// Open the key menu.
    Keys,
    /// Key menu: wait for the new key of this action.
    Rebind(Act),
    /// Key menu: take the AZERTY (true) or QWERTY preset.
    Preset(bool),
    Versus(VAct),
}

/// The key menu, a page of the control panel.
#[derive(Default)]
pub struct KeysPage {
    /// Action waiting for a key.
    pub waiting: Option<Act>,
    /// Taken key that a second press will swap.
    swap: Option<KeyCode>,
    pub warning: String,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Sel {
    /// Index into `Game::specials`.
    Special(usize),
    /// Index into `Game::units`.
    Unit(usize),
    /// Index into `Game::gates`.
    Gate(usize),
}

pub struct App {
    pub game: Game,
    map: Map,
    /// The plan as it was at READY, for retry.
    snapshot: Option<Game>,
    pub cam: Cam,
    city: Texture2D,
    bridges_down: usize,
    pub bridge_lines: Vec<usize>,
    walls: Vec<(usize, f32, bool)>,
    effects: Vec<Effect>,
    trail: Trail,
    pub tool: Tool,
    /// Corners of the zone or wall being drawn.
    pub points: Vec<P>,
    /// Where the current drag started.
    pub drag: Option<P>,
    /// Strip width of the next evac corridor, set with the wheel while dragging it.
    pub corridor_width: f32,
    /// Units already upgraded by the current drag.
    painted: Vec<usize>,
    /// Sniper being aimed, and where the press was: it turns once the mouse moves away from there.
    pub aiming: Option<(usize, Vec2)>,
    /// (zone, corner) being dragged.
    corner: Option<(usize, usize)>,
    /// What was clicked with no tool active.
    pub selected: Option<Sel>,
    pub mouse: Vec2,
    pub paused: bool,
    pub speed: f32,
    accum: f32,
    /// The longest a lost city of this stage had lasted before this try; `longest` keeps them for this visit.
    pub best_time: Option<f32>,
    longest: std::collections::HashMap<(String, usize), f32>,
    /// Steps owed to the battle clock, and whether the last one took more than a frame.
    due: u32,
    spread: bool,
    pub message: Option<(std::borrow::Cow<'static, str>, f64)>,
    pub custom_map: bool,
    /// [C]: colour the special buildings by class.
    pub classes: bool,
    /// Every unit's range at once; otherwise only while placing, or the unit looked at.
    pub ranges: bool,
    /// [V]: 0 normal, 1 building height, 2 ground elevation.
    pub view: u8,
    /// The control panel is open; holds whether the battle was already paused.
    pub panel: Option<bool>,
    pub keys: Keys,
    pub sound: sound::Sounds,
    pub keys_page: Option<KeysPage>,
    pub progress: progress::Progress,
    /// What the last win opened, for the end screen.
    pub news: Vec<&'static str>,
    /// The loadout the player last chose, kept from game to game. None: never changed.
    pub slots: Option<sim::Slots>,
    /// Mode and mutators the next city is started with.
    pub rules: Rules,
    /// The city screen is open.
    pub cities: Option<city_ui::CityPage>,
    /// Keys pressed this frame.
    pub pressed: Vec<KeyCode>,
    /// The loadout screen is open.
    pub loadout: bool,
    /// Loadout: the slot whose list of choices is open, and the slot being dragged.
    pub picker: Option<(usize, usize)>,
    pub grab: Option<(usize, usize)>,
    pub hint_closed: bool,
    /// (zones, gates) when Ready last warned.
    warned: Option<(usize, usize)>,
    /// The control panel shows vehicle numbers.
    pub vehicle_page: bool,
    /// Vehicle taking orders.
    pub vehicle: Option<usize>,
    fleet: models::Fleet,
    auto: AutoQuality,
    /// Real seconds the last sim step took, and all the steps of the last frame.
    sim_time: f64,
    /// The two-player match, if one is on.
    pub versus: Option<Versus>,
    /// Where chance put this round's hordes.
    round_seed: u64,
    /// The next stage, prepared while the result screen shows.
    next: Option<Next>,
    /// The city and stage picked on the city screen, not built yet.
    loading: Option<(usize, usize)>,
    /// The way to the next stage was chosen: goes once this frame is drawn.
    leaving: bool,
    shown_result: bool,
    pub growth: Option<growth::Growth>,
    /// The last picture before a cut, fading out over the new one.
    fade: Option<(Texture2D, f32)>,
}

/// Each part takes a moment to make, so they are made in separate frames.
struct Next {
    game: Game,
    raster: Option<view::Raster>,
    reveal: Option<view::Reveal>,
}

/// Seconds one picture takes to fade into the next.
const FADE: f32 = 0.35;

pub const QUALITY: [&str; 3] = ["Low", "Medium", "High"];

#[derive(Default, Clone, Copy)]
struct AutoQuality {
    /// Seconds of slow frames piled up towards dropping the quality.
    slow: f32,
    /// Seconds of fast frames towards raising it again, and how often it was dropped.
    calm: f32,
    dropped: u8,
    drops_ever: u8,
}

impl AutoQuality {
    /// Judge a frame of `dt` seconds of which `draw` went on drawing, not simulating.
    /// Drops after 3 s more slow (under 25 fps) than fast; gives a level back after a calm spell,
    /// which doubles with every drop so it cannot flicker.
    fn judge(&mut self, quality: u8, dt: f32, draw: f32) -> u8 {
        self.slow = (self.slow + if draw > 0.04 { dt } else { -dt }).max(0.0);
        self.calm = if draw < 0.025 && self.dropped > 0 { self.calm + dt } else { 0.0 };
        if self.slow > 3.0 && quality > 0 {
            (self.slow, self.calm, self.dropped, self.drops_ever) = (0.0, 0.0, self.dropped + 1, self.drops_ever.saturating_add(1));
            return quality - 1;
        }
        if self.calm > 10.0 * (1u32 << self.drops_ever.min(8)) as f32 {
            (self.calm, self.dropped) = (0.0, self.dropped - 1);
            return quality + 1;
        }
        quality
    }
}

fn mark(trail: &mut Trail, game: &Game) {
    trail.civs = game.civs.iter().map(|c| c.pos).collect();
    trail.zombies = game.zombies.iter().map(|z| z.pos).collect();
    trail.officers = game.officers.iter().map(|o| o.pos).collect();
}

fn down_count(g: &Game) -> usize {
    g.bridges.iter().filter(|b| b.down).count()
}

/// Fixed steps to run for `elapsed` game seconds. Backlog beyond the cap is dropped so it never spirals.
fn take_steps(accum: &mut f32, elapsed: f32) -> u32 {
    *accum += elapsed;
    let n = (*accum / DT) as u32;
    if n > MAX_STEPS {
        *accum = 0.0;
        return MAX_STEPS;
    }
    *accum -= n as f32 * DT;
    n
}

/// Where most civilians are: the view of a map with no stages starts here.
fn main_crowd(g: &Game) -> P {
    let near = |q: P| g.civs.iter().filter(|c| c.pos.dist(q) < 120.0).count();
    g.civs.iter().step_by(40).map(|c| c.pos).max_by_key(|&q| near(q)).unwrap_or(p(g.map.w * 0.5, g.map.h * 0.5))
}

/// Fill the window with the current stage, centred on it.
pub fn start_cam(g: &Game, screen: (f32, f32)) -> Cam {
    let (mut width, mut center) = (None, None);
    if let Some(poly) = g.stage_poly() {
        let lo = poly.iter().fold(p(f32::MAX, f32::MAX), |m, q| p(m.x.min(q.x), m.y.min(q.y)));
        let hi = poly.iter().fold(p(f32::MIN, f32::MIN), |m, q| p(m.x.max(q.x), m.y.max(q.y)));
        (width, center) = (Some(hi.x - lo.x), Some(p((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5)));
    }
    Cam::cover(g.map.w, g.map.h, screen, center.unwrap_or_else(|| main_crowd(g)), width.map_or(0.0, |w| screen.0 / w))
}

fn fresh_seed() -> u64 {
    (macroquad::miniquad::date::now() * 1000.0) as u64
}

/// The `--map` name of a built-in map. Reads only the header: it runs every frame.
fn built_in(name: &str) -> Option<&'static str> {
    MAPS.iter().find(|m| m.1.lines().take(3).any(|l| l.strip_prefix("name ") == Some(name))).map(|m| m.0)
}

/// How many stages a built-in city has, counted once: parsing a whole city takes too long for every frame.
fn stages_of(city: &str) -> usize {
    static STAGES: std::sync::OnceLock<[usize; MAPS.len()]> = std::sync::OnceLock::new();
    let all = STAGES.get_or_init(|| {
        MAPS.map(|m| {
            let first = |w| move |l: &&str| l.split_whitespace().next() == Some(w);
            m.1.lines().filter(first("A")).count() + !m.1.lines().any(|l| first("Z")(&l)) as usize
        })
    });
    MAPS.iter().position(|m| m.0 == city).map_or(1, |i| all[i])
}

/// An unplanned city whose horde places follow from `seed`.
fn fresh_game(map: Map, stage: usize, seed: u64) -> Game {
    let civs = sim::civ_base(&map);
    let mut game = Game::new_stage(map, civs, SEED, stage);
    game.randomize_outbreaks(seed);
    game
}

impl App {
    fn new(map: Map, custom_map: bool) -> App {
        let mut game = Game::new(map.clone(), sim::civ_base(&map), SEED);
        game.randomize_outbreaks(fresh_seed());
        App {
            cam: start_cam(&game, (screen_width(), screen_height())),
            city: view::raster(&game),
            bridge_lines: view::bridge_lines(&game),
            game,
            map,
            snapshot: None,
            bridges_down: 0,
            walls: Vec::new(),
            effects: Vec::new(),
            trail: Trail::default(),
            tool: Tool::None,
            points: Vec::new(),
            drag: None,
            corridor_width: sim::CORRIDOR_WIDTH,
            painted: Vec::new(),
            aiming: None,
            corner: None,
            selected: None,
            mouse: vec2(0.0, 0.0),
            paused: false,
            speed: 1.0,
            accum: 0.0,
            best_time: None,
            longest: Default::default(),
            due: 0,
            spread: false,
            message: None,
            custom_map,
            classes: false,
            ranges: false,
            view: 0,
            panel: None,
            keys: Keys::load(),
            sound: sound::Sounds::new(),
            keys_page: None,
            progress: progress::Progress::load(),
            news: Vec::new(),
            slots: keys::store::read(SLOTS_FILE).ok().flatten().map(|s| sim::slots_from_text(&s)),
            rules: Rules::default(),
            cities: None,
            pressed: Vec::new(),
            loadout: false,
            picker: None,
            grab: None,
            hint_closed: false,
            warned: None,
            vehicle_page: false,
            vehicle: None,
            fleet: models::Fleet::new(),
            auto: AutoQuality::default(),
            sim_time: 0.0,
            versus: None,
            round_seed: 0,
            next: None,
            loading: None,
            leaving: false,
            shown_result: false,
            growth: None,
            fade: None,
        }
    }

    pub fn say(&mut self, r: Result<(), &'static str>) {
        if let Some(e) = r.err().filter(|e| !e.is_empty()) {
            self.message = Some((e.into(), get_time()));
        }
    }

    fn pick(&mut self, tool: Tool) {
        let planning = self.game.phase == Phase::Planning;
        let ok = match tool {
            Tool::Card(c) => self.game.phase == Phase::Battle && self.game.uses_left(c) > 0,
            Tool::None => true,
            _ => planning,
        };
        if !ok {
            return self.say(Err(match tool {
                Tool::Card(_) if planning => "Cards are used during battle",
                Tool::Card(_) => "None left",
                _ => "Only during planning",
            }));
        }
        self.tool = tool;
        self.corner = None;
        self.points.clear();
        self.drag = None;
        self.selected = None;
    }

    pub fn hit(&self, a: Act) -> bool {
        self.keys.get(a).iter().any(|k| self.pressed.contains(k))
    }

    fn save_sound(&mut self) {
        if let Err(e) = self.sound.save() {
            self.say(Err(e));
        }
    }

    fn save_keys(&mut self) {
        let r = self.keys.save();
        self.say(r);
    }

    /// The key menu is waiting: the next key pressed is the new binding.
    fn capture(&mut self, act: Act) {
        let Some(&k) = self.pressed.iter().find(|k| !matches!(k, KeyCode::LeftShift | KeyCode::RightShift | KeyCode::LeftControl | KeyCode::RightControl | KeyCode::LeftAlt | KeyCode::RightAlt)) else { return };
        let Some(page) = &mut self.keys_page else { return };
        // Esc gives up, except when choosing the cancel key itself.
        if k == KeyCode::Escape && act != Act::Cancel {
            *page = KeysPage::default();
            return;
        }
        match self.keys.bind(act, k, page.swap == Some(k)) {
            Ok(()) => {
                *page = KeysPage::default();
                self.save_keys();
            }
            Err(warning) => (page.swap, page.warning) = (Some(k), warning),
        }
    }

    pub fn act(&mut self, a: Action) {
        // A two-player round cannot be paused, replayed or retuned by one side.
        if self.versus.is_some() && matches!(a, Action::Pause | Action::Speed(_) | Action::Retry | Action::NewPlan | Action::NextStage | Action::SwitchMap | Action::Panel | Action::Keys | Action::Turn(..) | Action::ResetTuning) {
            return;
        }
        match a {
            Action::Versus(v) => self.versus_act(v),
            Action::Ready if self.versus.is_some() => self.versus_act(VAct::Ready),
            Action::Pick(t) => self.pick(t),
            Action::Loadout => {
                if self.game.phase == Phase::Planning {
                    self.loadout = !self.loadout;
                }
            }
            Action::LevelUp(i) => {
                if let Some(at) = self.game.units.get(i).map(|u| u.pos) {
                    let r = self.run(Cmd::Upgrade(at));
                    self.say(r);
                }
            }
            Action::LevelGate(i) => {
                if i < self.game.gates.len() {
                    let r = self.run(Cmd::LevelGate(i));
                    self.say(r);
                }
            }
            Action::SellGate(i) => {
                if i < self.game.gates.len() {
                    let r = self.run(Cmd::SellGate(i));
                    self.say(r);
                    self.selected = None;
                }
            }
            Action::SellUnit(i) => {
                if let Some(at) = self.game.units.get(i).map(|u| u.pos) {
                    let r = self.run(Cmd::Refund(at));
                    self.say(r);
                    self.selected = None;
                }
            }
            Action::Page => self.vehicle_page = !self.vehicle_page,
            Action::Quality => {
                self.cam.quality = (self.cam.quality + 1) % 3;
                // The player's choice stands: nothing to give back.
                self.auto = AutoQuality::default();
            }
            Action::Ready => {
                if self.game.phase != Phase::Planning {
                } else if !self.points.is_empty() {
                    self.say(Err("Finish or cancel the zone first"));
                } else if self.game.cash < 0 {
                    self.say(Err("Cash below $0"));
                } else if let Some(why) = self.game.rule_block() {
                    self.say(Err(why));
                } else if let Some(warning) = self.game.ready_warning().filter(|_| self.warned != Some((self.game.zones.len(), self.game.gates.len()))) {
                    self.warned = Some((self.game.zones.len(), self.game.gates.len()));
                    // Stamped ahead, so it stays about 6 s: it was missed at the usual 2.5.
                    self.message = Some((warning.into(), get_time() + 3.5));
                } else {
                    self.pick(Tool::None);
                    self.snapshot = Some(self.game.planning_copy());
                    self.game.start();
                    self.paused = false;
                    self.speed = 1.0;
                    self.accum = 0.0;
                    self.due = 0;
                }
            }
            Action::RefundAll => {
                let _ = self.run(Cmd::RefundAll);
                self.selected = None;
                self.points.clear();
            }
            Action::Classes => self.classes = !self.classes,
            Action::Ranges => self.ranges = !self.ranges,
            Action::View(v) => self.view = v,
            Action::Pause => self.paused = !self.paused,
            Action::Speed(s) => self.speed = s,
            Action::Detonate => {
                let r = self.run(Cmd::Detonate);
                self.say(r);
            }
            Action::Retry | Action::NewPlan if self.game.rules.mode.wipes() => {
                self.snapshot = None;
                self.restore(self.game.fresh_run());
            }
            Action::Retry => {
                if let Some(mut g) = self.snapshot.take() {
                    g.adapt(self.streak());
                    self.restore(g);
                }
            }
            Action::NewPlan => {
                self.snapshot = None;
                let rules = Rules { streak: self.streak(), veteran: self.progress.veteran(), ..self.game.rules };
                self.restore(Game::opened(self.map.clone(), sim::civ_base(&self.map), SEED, self.game.stage, rules));
            }
            Action::NextStage => {
                self.leaving = self.game.phase == Phase::Won && self.game.stage < self.game.stage_count();
            }
            Action::Panel => match self.panel.take() {
                Some(was_paused) => {
                    self.paused = was_paused;
                    self.keys_page = None;
                }
                None => {
                    self.panel = Some(self.paused);
                    self.paused = true;
                    self.drag = None;
                }
            },
            Action::Keys => {
                self.act(Action::Panel);
                self.keys_page = Some(KeysPage::default());
            }
            Action::Rebind(a) => {
                if let Some(page) = &mut self.keys_page {
                    *page = KeysPage { waiting: Some(a), ..Default::default() };
                }
            }
            Action::Preset(azerty) => {
                self.keys = Keys::preset(azerty, keys::WEB);
                self.keys_page = Some(KeysPage::default());
                self.save_keys();
            }
            Action::Volume(dir) => {
                (self.sound.volume, self.sound.muted) = ((self.sound.volume as i32 + 10 * dir).clamp(0, 100) as u32, false);
                self.save_sound();
            }
            Action::Mute => {
                self.sound.muted = !self.sound.muted;
                self.save_sound();
            }
            Action::Turn(i, dir) => {
                self.next = None;
                ui::turn(&mut self.game.tune, i, dir);
                self.game.apply_tuning();
            }
            Action::ResetTuning => {
                self.next = None;
                self.game.tune = Default::default();
                self.game.apply_tuning();
            }
            Action::Ability(a) => {
                if let Some(Sel::Special(i)) = self.selected {
                    let r = self.run(Cmd::Ability(i, a));
                    self.say(r);
                }
            }
            Action::Pursue(i) => {
                let _ = self.run(Cmd::Pursue(i));
            }
            Action::SwitchMap => {
                if self.game.phase != Phase::Battle && !self.custom_map {
                    self.open_cities();
                }
            }
        }
    }

    fn open_cities(&mut self) {
        let stages = MAPS.map(|m| stages_of(m.0));
        (self.cities, self.panel, self.keys_page, self.loadout) = (Some(city_ui::CityPage { stages, confirm: false }), None, None, false);
    }

    /// The `MAPS` name of the city being played.
    fn city_id(&self) -> Option<&'static str> {
        built_in(&self.map.name).filter(|_| !self.custom_map)
    }

    fn city_act(&mut self, mut page: city_ui::CityPage, act: Option<city_ui::CityAct>) {
        use city_ui::CityAct;
        let confirmed = std::mem::take(&mut page.confirm);
        self.cities = Some(page);
        if act.is_some() {
            self.sound.click();
        }
        match act {
            // Built next frame, so that "Loading" is on the screen meanwhile.
            Some(CityAct::Play(i, stage)) => self.loading = Some((i, stage)),
            Some(CityAct::Mode(m)) => {
                if m.wipes() && !self.hardcore_open() {
                    self.say(Err("Clear every stage of one city first"));
                } else {
                    self.rules.mode = m;
                }
            }
            Some(CityAct::Mutator(m)) => self.rules.toggle(m),
            Some(CityAct::UnlockAll) => {
                self.progress.unlock_all = !self.progress.unlock_all;
                self.drop_locked();
                let r = self.progress.save();
                self.say(r);
            }
            Some(CityAct::Reset) if confirmed => {
                self.progress.reset();
                self.drop_locked();
                let r = self.progress.save();
                self.say(r);
            }
            Some(CityAct::Reset) => self.cities = Some(city_ui::CityPage { confirm: true, ..page }),
            Some(CityAct::Back) => self.cities = None,
            Some(CityAct::TwoPlayers) => {
                self.cities = None;
                self.versus_act(VAct::Open);
            }
            None => {}
        }
    }

    fn play_city(&mut self, i: usize, stage: usize) {
        let (_, text, elev) = MAPS[i];
        let mut map = Map::parse(text).expect("embedded map");
        map.add_elev(elev).expect("embedded elevation");
        let (mouse, tune) = (self.mouse, self.game.tune.clone());
        let (keys, progress) = (self.keys.clone(), self.progress.clone());
        let (quality, auto) = (self.cam.quality, self.auto);
        let mut rules = Rules { veteran: self.progress.veteran(), ..self.rules };
        if rules.mode.wipes() && !self.hardcore_open() {
            rules.mode = Mode::Normal;
        }
        let streak = self.progress.streak(MAPS[i].0);
        // The loaded clips come along, or the new city is silent.
        let sound = std::mem::replace(&mut self.sound, sound::Sounds::new());
        *self = App::new(map.clone(), false);
        self.sound = sound;
        (self.cam.quality, self.auto) = (quality, auto);
        (self.keys, self.progress) = (keys, progress);
        self.mouse = mouse;
        self.game.tune = tune;
        self.rules = rules;
        // A Hardcore run starts at the beginning.
        let stage = if rules.mode.wipes() { 1 } else { stage };
        self.restore(Game::opened(map.clone(), sim::civ_base(&map), SEED, stage, Rules { streak, ..rules }));
        self.open_city();
    }

    pub fn hardcore_open(&self) -> bool {
        self.progress.unlock_all || MAPS.iter().any(|m| (1..=stages_of(m.0)).all(|s| self.progress.best(m.0, s).is_some()))
    }

    fn streak(&self) -> i32 {
        self.city_id().map_or(0, |c| self.progress.streak(c))
    }

    /// First look at a city.
    fn open_city(&mut self) {
        self.growth = Some(growth::Growth::opening(view::Reveal::new(None, &self.game), self.cam));
        self.grow(0.0);
    }

    /// Make one missing part of the next stage; false once all are there.
    fn prepare_next(&mut self) -> bool {
        let streak = self.streak();
        match &mut self.next {
            None => {
                self.game.rules.streak = streak;
                self.game.rules.veteran = self.progress.veteran();
                let Some(game) = self.game.next_stage() else { return false };
                self.next = Some(Next { game, raster: None, reveal: None });
            }
            Some(n) if n.raster.is_none() => n.raster = Some(view::prepare(&n.game)),
            Some(n) if n.reveal.is_none() => n.reveal = Some(view::Reveal::new(Some(&self.game), &n.game)),
            Some(_) => return false,
        }
        true
    }

    /// Call after drawing: starts and ends the growth of the city, with the picture just drawn fading out.
    fn turn_page(&mut self, dt: f32) {
        if std::mem::take(&mut self.leaving) {
            self.fade = Some((view::snapshot(), 0.0));
            while self.prepare_next() {}
            let Some(Next { game, raster, reveal: Some(reveal) }) = self.next.take() else { return };
            let mut from = self.cam;
            from.center = p(from.center.x + self.game.map.origin.x - game.map.origin.x, from.center.y + self.game.map.origin.y - game.map.origin.y);
            self.snapshot = None;
            self.restore_as(game, raster);
            self.growth = Some(growth::Growth::new(reveal, from, self.cam));
            self.grow(0.0);
            self.sound.rise();
        } else if let Some(g) = self.growth.take_if(|g| g.over) {
            self.fade = Some((view::snapshot(), 0.0));
            self.cam = g.to;
        } else if self.game.phase == Phase::Won && self.growth.is_none() && self.versus.is_none() {
            // Not in the frame of the win itself, so the result shows at once.
            if self.shown_result {
                self.prepare_next();
            }
            self.shown_result = true;
        } else {
            self.shown_result = false;
        }
        if let Some((_, age)) = &mut self.fade {
            *age += dt.min(0.05);
        }
        self.fade.take_if(|f| f.1 >= FADE);
    }

    /// Move the growth on by `dt`.
    fn grow(&mut self, dt: f32) {
        if let Some(g) = &mut self.growth {
            g.reveal.glow = (self.cam.quality > 0) as u8 as f32;
            match g.step(dt) {
                Some(cam) => self.cam = Cam { screen: self.cam.screen, ..cam },
                None => g.over = true,
            }
        }
    }

    /// Whether the player has earned `item`. Two-player rounds have everything.
    pub fn open(&self, item: sim::Item) -> bool {
        self.versus.is_some() || self.progress.unlocked(item, stages_of)
    }

    /// Everything open right now, over all three rows.
    fn open_items(&self) -> Vec<sim::Item> {
        (0..3).flat_map(sim::Item::all).filter(|&i| self.open(i)).collect()
    }

    /// Put the saved choices into a game with no card bought yet, minus what is not earned.
    fn apply_slots(&mut self) {
        if let Some(slots) = self.slots.filter(|_| self.versus.is_none() && self.game.loadout.iter().all(|&n| n == 0)) {
            self.game.equipped = slots;
        }
        self.drop_locked();
    }

    /// Empty the slots holding something not earned, after a reset or switching "everything" off.
    fn drop_locked(&mut self) {
        for row in 0..3 {
            for i in 0..sim::ROWS[row] {
                if self.game.equipped[row][i].is_some_and(|item| !self.open(item)) {
                    // A bought card is sold back first; outside planning the next restore does it.
                    while self.game.equipped[row][i].is_some() && self.game.unequip(row, i).is_ok() {}
                }
            }
        }
    }

    fn record_result(&mut self) {
        let Some(city) = self.city_id().filter(|_| matches!(self.game.phase, Phase::Won | Phase::Lost)) else { return };
        let (won, adaptive) = (self.game.phase == Phase::Won, self.game.rules.mode == Mode::Adaptive);
        let longest = self.longest.entry((self.game.map.name.clone(), self.game.stage)).or_insert(0.0);
        self.best_time = Some(*longest).filter(|&t| t > 0.0 && !won);
        if !won {
            *longest = longest.max(self.game.time);
        }
        if adaptive {
            self.progress.settle(city, won);
        }
        let (before, veteran) = (self.open_items(), self.progress.veteran());
        let new = won && self.progress.record_as(city, self.game.stage, self.game.rules.tag(), self.game.saved_percent());
        self.news = self.open_items().into_iter().filter(|i| !before.contains(i)).map(|i| i.name()).collect();
        self.news.extend(progress::VETERAN[veteran as usize..self.progress.veteran() as usize].iter().map(|v| v.1));
        if new || adaptive {
            let r = self.progress.save();
            self.say(r);
        }
    }

    fn restore(&mut self, g: Game) {
        self.restore_as(g, None);
    }

    /// With `raster` the city is already drawn.
    fn restore_as(&mut self, mut g: Game, raster: Option<view::Raster>) {
        (self.next, self.growth) = (None, None);
        self.news.clear();
        g.thaw();
        // The control panel's values survive retry, new plan and the next stage.
        g.tune = self.game.tune.clone();
        g.apply_tuning();
        g.randomize_outbreaks(fresh_seed());
        let new_stage = g.stage != self.game.stage;
        g.dirty = true;
        g.fx.clear();
        // Fallen bridges stand again: redraw the city from the restored terrain.
        let redraw = new_stage || down_count(&g) != self.bridges_down;
        self.game = g;
        if let Some(r) = raster {
            self.city = view::install(r);
            self.bridges_down = down_count(&self.game);
        } else if redraw {
            self.bridges_down = usize::MAX;
        }
        self.effects.clear();
        self.trail = Trail::default();
        self.tool = Tool::None;
        self.points.clear();
        self.speed = 1.0;
        self.drag = None;
        self.aiming = None;
        self.corner = None;
        self.selected = None;
        self.paused = false;
        self.panel = None;
        self.keys_page = None;
        self.loadout = false;
        (self.picker, self.grab) = (None, None);
        self.vehicle = None;
        self.cities = None;
        self.apply_slots();
        self.sync();
        if new_stage {
            self.bridge_lines = view::bridge_lines(&self.game);
            self.cam = Cam { quality: self.cam.quality, ..start_cam(&self.game, self.cam.screen) };
        }
    }

    /// Refresh cached drawing data after the game changed.
    fn sync(&mut self) {
        if !self.game.dirty {
            return;
        }
        self.game.dirty = false;
        if down_count(&self.game) != self.bridges_down {
            self.bridges_down = down_count(&self.game);
            self.city = view::raster(&self.game);
        }
        if self.game.phase == Phase::Planning {
            self.walls = view::wall_cells(&self.game);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn redraw_city(&mut self) {
        self.city = view::raster(&self.game);
    }

    /// Advance the battle and effects by `dt` real seconds; returns the sim steps taken.
    pub fn update(&mut self, dt: f32) -> u32 {
        let (mut steps, vehicles) = (0, self.game.vehicles.len());
        self.sim_time = 0.0;
        if self.versus.is_some() {
            steps = self.versus_steps(dt);
        } else if self.game.phase == Phase::Battle && !self.paused {
            self.due = (self.due + take_steps(&mut self.accum, dt.min(0.1) * self.speed)).min(MAX_STEPS);
            let start = macroquad::miniquad::date::now();
            // A big battle's step is longer than a frame should be, so it is done a part at a time.
            while self.due > 0 || self.game.mid_step() {
                let began = !self.game.mid_step();
                if began {
                    self.due -= 1;
                    mark(&mut self.trail, &self.game);
                }
                let done = self.game.step_part();
                steps += done as u32;
                // A step seen over several frames shows everyone where they are now, or they would jump back.
                self.spread = !done || self.spread && !began;
                if macroquad::miniquad::date::now() - start > STEP_BUDGET {
                    // The rest is dropped, or a slow machine would fall ever further behind.
                    self.due = self.due.min(1);
                    break;
                }
            }
            self.sim_time = macroquad::miniquad::date::now() - start;
            self.trail.alpha = if self.spread { 1.0 } else { self.accum / DT };
            self.record_result();
        }
        // One left for good (downed, or drove off): the numbers after it moved up, so ours may be another's.
        if self.game.vehicles.len() < vehicles {
            self.vehicle = None;
        }
        if !self.paused {
            self.effects.retain_mut(|e| {
                e.ttl -= dt;
                e.ttl > 0.0
            });
        }
        self.sound.frame(&self.game, &self.cam, self.paused, dt);
        for fx in self.game.fx.drain(..) {
            let ttl = match fx {
                sim::Fx::Shot(..) if self.effects.len() > 1500 => continue,
                sim::Fx::Shot(..) => 0.08,
                sim::Fx::Boom(..) => 0.4,
                sim::Fx::Launch(..) => continue,
            };
            self.effects.push(Effect { fx, ttl });
        }
        self.sync();
        steps
    }

    /// Remember where everyone is, to draw them between steps.
    fn trail_mark(&mut self) {
        mark(&mut self.trail, &self.game);
    }

    /// The corner list closes when clicking the first one again.
    fn finish_shape(&mut self) {
        let closed = self.tool == Tool::Zone;
        let r = self.run(Cmd::Wall(closed, self.points.clone()));
        if r.is_ok() {
            self.points.clear(); // kept on failure so the player can fix it
        } else if !closed {
            self.points.truncate(1); // keep the start, click another end
        }
        self.say(r);
    }

    fn press(&mut self) {
        let at = self.cam.to_world(self.mouse);
        match self.tool {
            // A vehicle wins the click; else whatever else is there; else the selected vehicle goes there.
            Tool::None => {
                let hit = self.corners().find(|c| c.2.distance(self.mouse) < 10.0).map(|c| (c.0, c.1));
                self.corner = hit;
                if self.corner.is_some() {
                    return;
                }
                let hit = self.game.vehicle_at(at, (12.0f32).max(24.0 / self.cam.zoom));
                self.selected = if hit.is_some() { None } else { ui::pick_at(self, self.mouse) };
                if let (Some(Sel::Unit(i)), Phase::Planning, true) = (self.selected, self.game.phase, matches!(self.selected, Some(Sel::Unit(i)) if self.game.units[i].kind.cone().is_some())) {
                    self.aiming = Some((i, self.mouse));
                }
                match (hit, self.vehicle) {
                    (Some(i), _) => self.vehicle = Some(i),
                    (None, Some(i)) if self.selected.is_none() => {
                        let _ = self.run(Cmd::Vehicle(i, at));
                    }
                    _ => self.vehicle = None,
                }
            }
            Tool::Ship => {
                let r = self.run(Cmd::Ship(at));
                self.say(r);
            }
            Tool::Place(k) => {
                let r = self.run(Cmd::Place(k, at));
                if k.cone().is_some() && r.is_ok() {
                    self.aiming = Some((self.game.units.len() - 1, self.mouse));
                }
                self.say(r);
                if paints(k) {
                    self.drag = Some(at);
                }
            }
            Tool::Zone | Tool::Wall => {
                let at = self.game.into_stage(at);
                let near_first = self.points.first().is_some_and(|&q| self.cam.to_screen(q).distance(self.cam.to_screen(at)) < 10.0);
                if near_first && self.points.len() >= 3 {
                    self.finish_shape();
                } else {
                    self.points.push(at);
                    // A standalone wall is just its two ends.
                    if self.tool == Tool::Wall && self.points.len() == 2 {
                        self.finish_shape();
                    }
                }
            }
            Tool::Gate => {
                let r = self.run(Cmd::Gate(at));
                self.say(r);
            }
            Tool::Upgrade => {
                self.drag = Some(at);
                self.painted = self.game.unit_near(at).into_iter().collect();
                let r = self.run(Cmd::Upgrade(at));
                self.say(r);
            }
            Tool::Refund => {
                self.drag = Some(at);
                let r = self.run(Cmd::Refund(at));
                self.say(r);
            }
            Tool::Corridor | Tool::Hold | Tool::Card(Card::Airstrike | Card::Paratroopers | Card::Demolition) => self.drag = Some(at),
            Tool::Card(card) => self.card(card, at, at),
        }
    }

    fn card(&mut self, card: Card, at: P, to: P) {
        let r = self.run(Cmd::Card(card.index(), at, to));
        if r.is_ok() && self.game.uses_left(card) == 0 {
            self.tool = Tool::None;
        }
        self.say(r);
        let left = self.game.lock_left(card);
        if r.is_err() && left > 0.0 {
            self.message = Some((format!("Not ready yet: {:.0} s", left.ceil()).into(), get_time()));
        }
    }

    /// The corners that can be dragged now, with their screen places.
    fn corners(&self) -> impl Iterator<Item = (usize, usize, Vec2)> + '_ {
        let on = self.tool == Tool::None && self.game.phase == Phase::Planning;
        self.game.zones.iter().enumerate().filter(move |_| on).flat_map(move |(z, zone)| zone.poly.iter().enumerate().map(move |(i, &q)| (z, i, self.cam.to_screen(q))))
    }

    fn draw_corners(&self) {
        for (z, i, s) in self.corners() {
            draw_circle(s.x, s.y, 5.0, WHITE);
            if self.corner == Some((z, i)) {
                let zone = &self.game.zones[z];
                let n = zone.poly.len();
                for j in [(i + n - 1) % n, (i + 1) % n] {
                    if zone.closed || j.abs_diff(i) == 1 {
                        let o = self.cam.to_screen(zone.poly[j]);
                        let m = self.cam.to_screen(self.game.into_stage(self.cam.to_world(self.mouse)));
                        draw_line(o.x, o.y, m.x, m.y, 2.0, YELLOW);
                    }
                }
            }
        }
    }

    fn release(&mut self) {
        if let Some((z, i)) = self.corner.take() {
            let moved = self.game.zones.get(z).and_then(|z| z.poly.get(i)).is_some_and(|&q| self.cam.to_screen(q).distance(self.mouse) > 6.0);
            if moved {
                let r = self.run(Cmd::Corner(z, i, self.cam.to_world(self.mouse)));
                self.say(r);
            }
            return;
        }
        let Some(from) = self.drag.take() else { return };
        let to = self.cam.to_world(self.mouse);
        match self.tool {
            Tool::Corridor => {
                let r = self.run(Cmd::Goal(false, from, to, self.corridor_width));
                self.say(r);
            }
            Tool::Hold => {
                let r = self.run(Cmd::Goal(true, from, to, sim::CORRIDOR_WIDTH));
                self.say(r);
            }
            Tool::Card(card) => self.card(card, from, to),
            _ => {}
        }
    }

    fn input(&mut self, dt: f32) {
        let last_mouse = self.mouse;
        self.mouse = mouse_position().into();
        // Resize or fullscreen: keep the same slice of city across the width.
        let screen = (screen_width(), screen_height());
        if screen.0 != self.cam.screen.0 && screen.0 > 0.0 && self.cam.screen.0 > 0.0 {
            self.cam.zoom *= screen.0 / self.cam.screen.0;
        }
        self.cam.screen = screen;
        if self.growth.is_some() {
            while get_char_pressed().is_some() {}
            let click = [MouseButton::Left, MouseButton::Right, MouseButton::Middle].into_iter().any(is_mouse_button_pressed);
            if let Some(g) = self.growth.as_mut().filter(|_| click || !get_keys_pressed().is_empty()) {
                g.over = true;
            }
            self.grow(dt);
            return;
        }
        // What the player does lands between two steps, never inside one.
        let mouse = [MouseButton::Left, MouseButton::Right, MouseButton::Middle].into_iter().any(|b| is_mouse_button_pressed(b) || is_mouse_button_released(b));
        if self.game.mid_step() && (mouse || !get_keys_pressed().is_empty()) {
            self.game.step();
            self.record_result();
        }
        let planning = self.game.phase == Phase::Planning;
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        // Drained every frame, or typed characters pile up.
        let chars: Vec<char> = std::iter::from_fn(get_char_pressed).collect();
        self.pressed = self.keys.pressed(get_keys_pressed().into_iter().collect(), &chars);
        let down = |a: Act| self.keys.get(a).into_iter().any(is_key_down) as i32 as f32;
        let pan = if self.keys_page.is_some() || self.cities.is_some() { 0.0 } else { 700.0 * dt / self.cam.zoom };
        self.cam.center.x += (down(Act::Right) - down(Act::Left)) * pan;
        self.cam.center.y += (down(Act::Down) - down(Act::Up)) * pan;
        let dragging = is_mouse_button_down(MouseButton::Middle) || is_mouse_button_down(MouseButton::Right) && !shift;
        let just = is_mouse_button_pressed(MouseButton::Middle) || is_mouse_button_pressed(MouseButton::Right);
        if dragging && !just {
            let d = (self.mouse - last_mouse) / self.cam.zoom;
            self.cam.center = p(self.cam.center.x - d.x, self.cam.center.y - d.y);
        }
        let wheel = mouse_wheel().1;
        if wheel != 0.0 && self.tool == Tool::Corridor && self.drag.is_some() {
            self.corridor_width = (self.corridor_width + 25.0 * wheel.signum()).clamp(50.0, 400.0);
        } else if wheel != 0.0 {
            self.cam.zoom_at(self.mouse, if wheel > 0.0 { 1.2 } else { 1.0 / 1.2 });
        }
        // Pan, zoom and resize all end here.
        self.cam.clamp(self.game.map.w, self.game.map.h);

        if self.versus_takes_over() {
            return self.versus_input();
        }

        // Right click puts a battle card away.
        if !shift && is_mouse_button_pressed(MouseButton::Right) && matches!(self.tool, Tool::Card(_)) {
            (self.tool, self.drag) = (Tool::None, None);
        }

        // Shift + right mouse: aim the sniper nearest to where the press started.
        if shift && is_mouse_button_pressed(MouseButton::Right) {
            let at = self.cam.to_world(self.mouse);
            let units = &self.game.units;
            // No press point: it turns at once.
            self.aiming = (0..units.len())
                .filter(|&i| units[i].kind.cone().is_some() && !units[i].dead)
                .min_by(|&a, &b| units[a].pos.dist(at).total_cmp(&units[b].pos.dist(at)))
                .map(|i| (i, vec2(f32::MAX, f32::MAX)));
        }
        if !is_mouse_button_down(MouseButton::Right) && !is_mouse_button_down(MouseButton::Left) {
            self.aiming = None;
        }
        let at = self.cam.to_world(self.mouse);
        if let Some((i, from)) = self.aiming {
            // A plain click (mouse not moved) keeps the direction.
            if let Some(u) = self.game.units.get(i).filter(|u| self.mouse.distance(from) > 6.0 && u.pos.dist(at) > 1.0) {
                let angle = (at.y - u.pos.y).atan2(at.x - u.pos.x);
                if u.aim != angle {
                    let _ = self.run(Cmd::Aim(i, angle));
                }
                // Once dragging, coming back over the press point still aims.
                self.aiming = Some((i, vec2(f32::MAX, f32::MAX)));
            }
        }

        if let Some(page) = self.cities {
            city_ui::input(self, page);
            return;
        }
        if let Some(act) = self.keys_page.as_ref().and_then(|p| p.waiting) {
            self.capture(act);
        } else {
            if self.hit(Act::Loadout) && self.panel.is_none() {
                self.act(Action::Loadout);
            }
            if self.loadout {
                loadout_ui::input(self);
                return;
            }
            if self.hit(Act::Panel) || self.panel.is_some() && self.hit(Act::Cancel) {
                self.act(Action::Panel);
                return;
            }
        }
        if self.panel.is_some() {
            if is_mouse_button_pressed(MouseButton::Left) {
                if let Some(b) = ui::buttons(self).into_iter().find(|b| b.rect.contains(self.mouse)) {
                    self.act(b.action);
                }
            }
            return;
        }
        let battle = self.game.phase == Phase::Battle;
        // Slot keys: what they pick depends on the loadout and the phase.
        for (i, a) in [Act::Slot1, Act::Slot2, Act::Slot3, Act::Slot4, Act::Slot5, Act::Slot6, Act::Slot7].into_iter().enumerate() {
            if !self.hit(a) {
                continue;
            }
            match self.game.equipped[battle as usize][i] {
                Some(Item::Card(c)) => self.pick(Tool::Card(c)),
                Some(Item::Deploy(Deploy::Unit(kind))) => self.pick(Tool::Place(kind)),
                Some(Item::Deploy(Deploy::Ship)) => self.pick(Tool::Ship),
                _ => {}
            }
        }
        if shift && self.hit(Act::Corridor) {
            let _ = self.run(Cmd::Stance(self.vehicle));
            if self.vehicle.is_none() {
                self.message = Some((if self.game.pursue { "Paratroopers: PURSUE" } else { "Paratroopers: GUARD" }.into(), get_time()));
            }
        }
        let tools = [(Act::Zone, Tool::Zone), (Act::Wall, Tool::Wall), (Act::Gate, Tool::Gate), (Act::Corridor, Tool::Corridor), (Act::Hold, Tool::Hold), (Act::Upgrade, Tool::Upgrade), (Act::Refund, Tool::Refund)];
        for (a, t) in tools {
            if self.hit(a) && !(shift && a == Act::Corridor) {
                self.pick(t);
            }
        }
        for (a, s) in [(Act::Speed1, 0.5), (Act::Speed2, 1.0), (Act::Speed3, 2.0), (Act::Speed4, 4.0), (Act::Speed5, 8.0)] {
            if self.hit(a) {
                self.speed = s;
            }
        }
        if self.hit(Act::View) {
            self.act(Action::View((self.view + 1) % 3));
        }
        if self.hit(Act::Classes) {
            self.act(Action::Classes);
        }
        if self.hit(Act::Ready) {
            // In the first second of game time it is a second press of Ready, late on a slow stage.
            if planning || self.game.time >= 1.0 || self.paused {
                self.act(if planning { Action::Ready } else { Action::Pause });
            }
        }
        if self.hit(Act::Detonate) && self.game.phase == Phase::Battle {
            self.act(Action::Detonate);
        }
        if self.hit(Act::Retry) && !planning {
            self.act(Action::Retry);
        }
        if self.hit(Act::NewPlan) && matches!(self.game.phase, Phase::Won | Phase::Lost) {
            self.act(Action::NewPlan);
        }
        if self.hit(Act::SwitchMap) {
            self.act(Action::SwitchMap);
        }
        if self.hit(Act::Cancel) {
            self.selected = None;
            self.vehicle = None;
            self.pick(Tool::None);
        }
        if self.hit(Act::Undo) {
            self.points.pop();
        }
        if self.hit(Act::Confirm) {
            if self.game.phase == Phase::Won {
                self.act(Action::NextStage);
            } else if !self.points.is_empty() {
                self.finish_shape();
            }
        }

        if is_mouse_button_pressed(MouseButton::Left) {
            if let Some(b) = versus::buttons(self).into_iter().find(|b| b.rect.contains(self.mouse)) {
                self.act(b.action);
            } else if loadout_ui::hint(self).is_some_and(|h| h.1.contains(self.mouse)) {
                self.hint_closed = true;
            } else if let Some(b) = ui::buttons(self).into_iter().find(|b| b.rect.contains(self.mouse)) {
                self.sound.click();
                self.act(b.action);
            } else if !ui::covers(self, self.mouse) {
                self.press();
            }
        } else if let (true, tool @ (Tool::Place(_) | Tool::Upgrade | Tool::Refund), Some(a)) = (is_mouse_button_down(MouseButton::Left), self.tool, self.drag) {
            // Paint along the drag; occupied or blocked cells are skipped silently.
            let b = self.cam.to_world(self.mouse);
            let n = (a.dist(b) / 1.5).ceil() as usize;
            for i in 1..=n {
                let t = i as f32 / n as f32;
                let q = p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
                let r = match tool {
                    Tool::Place(k) if paints(k) => self.run(Cmd::PaintPlace(k, q)),
                    // Once per unit per sweep.
                    Tool::Upgrade => match self.game.unit_near(q).filter(|i| !self.painted.contains(i)) {
                        Some(i) => {
                            self.painted.push(i);
                            self.run(Cmd::Upgrade(q))
                        }
                        None => Ok(()),
                    },
                    Tool::Refund => self.run(Cmd::PaintRefund(q)),
                    _ => Ok(()),
                };
                if let Err(e @ "Not enough cash") = r {
                    self.say(Err(e));
                }
            }
            self.drag = Some(b);
        }
        if is_mouse_button_released(MouseButton::Left) {
            self.release();
        }
    }

    /// Why the hovered placement would fail, or what it costs.
    pub fn quote(&self, kind: Kind, at: P) -> Result<i32, &'static str> {
        let (_, cost, _, _) = self.game.quote_unit(kind, at)?;
        if cost > self.game.cash {
            return Err("Not enough cash");
        }
        Ok(cost)
    }

    pub fn gate_quote(&self, at: P) -> Result<i32, &'static str> {
        let g = &self.game;
        g.gate_spot(g.gate_snap(at))?;
        if g.cash < GATE_COST {
            Err("Not enough cash")
        } else {
            Ok(GATE_COST)
        }
    }

    pub fn draw(&self) {
        clear_background(view::BACKGROUND);
        let ranges = self.ranges || matches!(self.tool, Tool::Place(_) | Tool::Ship);
        // Roofs lie flat while the city grows, whatever the zoom.
        let cam = if self.growth.is_some() { Cam { quality: 0, ..self.cam } } else { self.cam };
        view::world(&cam, &self.game, &self.fleet, &self.city, self.view, ranges, &self.walls, &self.trail, &self.effects, get_time() as f32, self.growth.as_ref().map(|g| &g.reveal));
        if self.view > 0 {
            view::legend(&self.cam, &self.game, self.view);
        }
        if self.classes {
            view::classes(&self.cam, &self.game);
        }
        let time = self.game.time + if self.game.phase == Phase::Planning { get_time() as f32 } else { 0.0 };
        vehicle_view::draw(&self.fleet, &self.cam, &self.game, self.vehicle, time);
        if let Some(g) = &self.growth {
            g.title(self);
            self.draw_fade();
            return;
        }
        self.draw_corners();
        if !self.versus_takes_over() {
            ui::draw(self);
        } else {
            ui::message(self);
        }
        self.versus_draw();
        for b in versus::buttons(self) {
            ui::draw_button(self, &b);
        }
        if let Some(page) = &self.cities {
            city_ui::screen(self, page);
        }
        if self.loading.is_some() {
            city_ui::loading();
        }
        self.draw_fade();
    }

    fn draw_fade(&self) {
        if let Some((old, age)) = &self.fade {
            let alpha = 1.0 - (age / FADE).min(1.0);
            draw_texture_ex(old, 0.0, 0.0, Color::new(1.0, 1.0, 1.0, alpha), DrawTextureParams { dest_size: Some(vec2(screen_width(), screen_height())), flip_y: true, ..Default::default() });
        }
    }
}

/// Held down and swept, these go on everything they pass; cone guns drag to aim instead.
fn paints(k: Kind) -> bool {
    k.cone().is_none()
}

/// Saved like the key bindings.
const SLOTS_FILE: &str = "loadout";

/// Built-in maps by `--map` name; [M] cycles through them.
const MAPS: [(&str, &str, &str); 3] = [("paris", PARIS, PARIS_ELEV), ("helsinki", HELSINKI, HELSINKI_ELEV), ("kotka", KOTKA, KOTKA_ELEV)];

fn load_map(arg: &str) -> Result<(Map, bool), String> {
    let (text, elev, custom) = match MAPS.iter().find(|m| m.0 == arg) {
        Some(m) => (m.1.to_string(), Some(m.2.to_string()), false),
        #[cfg(not(target_arch = "wasm32"))]
        // A .elev file beside a custom map is optional.
        None => (std::fs::read_to_string(arg).map_err(|e| format!("cannot read map '{arg}': {e}"))?, std::fs::read_to_string(std::path::Path::new(arg).with_extension("elev")).ok(), true),
        #[cfg(target_arch = "wasm32")]
        None => return Err(format!("unknown map '{arg}'")),
    };
    let with_ground = |mut m: Map| elev.map_or(Ok(()), |e| m.add_elev(&e)).map(|()| (m, custom));
    Map::parse(&text).and_then(with_ground).map_err(|e| format!("cannot load map '{arg}': {e}"))
}

fn parse_args() -> Result<((Map, bool), Option<String>, Option<String>, Option<String>), String> {
    let mut args = std::env::args().skip(1);
    let (mut map, mut shots, mut models, mut growth) = ("paris".to_string(), None, None, None);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--map" => map = args.next().ok_or("--map needs a name or a path")?,
            "--shots" => shots = Some(args.next().ok_or("--shots needs a directory")?),
            "--models" => models = Some(args.next().ok_or("--models needs a directory")?),
            "--growth" => growth = Some(args.next().ok_or("--growth needs a directory")?),
            _ => return Err(format!("unknown argument '{a}' (use --map helsinki|kotka|paris|FILE, --shots DIR, --models DIR, --growth DIR)")),
        }
    }
    Ok((load_map(&map)?, shots, models, growth))
}

fn fail() {
    #[cfg(not(target_arch = "wasm32"))]
    std::process::exit(1);
}

fn main() {
    let ((map, custom), shots, models, growth) = match parse_args() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("zombiedefense: {e}");
            return fail();
        }
    };
    let chose_map = std::env::args().any(|a| a == "--map");
    let mut window = macroquad::miniquad::conf::Conf { window_title: "Last Block".into(), window_width: 1600, window_height: 900, ..Default::default() };
    if shots.is_some() || models.is_some() || growth.is_some() {
        window.platform.swap_interval = Some(0);
    }
    // Bigger batches: thousands of dots in a handful of draw calls.
    let conf = macroquad::conf::Conf { draw_call_vertex_capacity: 40_000, draw_call_index_capacity: 60_000, update_on: None, ..window.into() };
    macroquad::Window::from_config(conf, async move {
        let mut app = App::new(map, custom);
        // Scripted runs neither read nor write the player's progress.
        if shots.is_some() || models.is_some() || growth.is_some() {
            app.progress.locked = true;
            app.progress.unlock_all = true;
            app.slots = None;
        } else {
            // Before the city screen: closing it plays the game already behind it.
            app.apply_slots();
            if !chose_map {
                app.open_cities();
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(dir) = shots {
            if let Err(e) = shots::run(&mut app, &dir).await {
                eprintln!("zombiedefense: {e}");
                fail();
            }
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(dir) = models {
            if let Err(e) = model_shots::run(&mut app, &dir).await {
                eprintln!("zombiedefense: {e}");
                fail();
            }
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(dir) = growth {
            if let Err(e) = shots::growth(&mut app, &dir).await {
                eprintln!("zombiedefense: {e}");
                fail();
            }
            return;
        }
        #[cfg(target_arch = "wasm32")]
        let _ = (shots, models, growth);
        app.sound.load().await;
        if app.cities.is_none() {
            app.open_city();
        }
        loop {
            let dt = get_frame_time().min(0.1);
            app.versus_pump();
            if let Some((i, stage)) = app.loading.take() {
                app.play_city(i, stage);
            }
            app.input(dt);
            // The last frame's length included its sim steps: what is left was drawing.
            let draw = get_frame_time() - app.sim_time as f32;
            app.update(dt);
            // The first seconds load textures, a won stage prepares the next: no measure.
            if get_time() > 2.0 && app.cities.is_none() && app.growth.is_none() && app.game.phase != Phase::Won {
                let quality = app.auto.judge(app.cam.quality, get_frame_time(), draw);
                if quality < app.cam.quality {
                    app.message = Some((["Slow frames: graphics now Low", "Slow frames: graphics now Medium"][quality as usize].into(), get_time()));
                }
                app.cam.quality = quality;
            }
            app.draw();
            app.turn_page(dt);
            next_frame().await;
        }
    });
}

#[cfg(test)]
mod app_tests {
    use super::*;

    #[test]
    fn steps_are_fixed_and_capped() {
        let mut acc = 0.0;
        let total: u32 = (0..600).map(|_| take_steps(&mut acc, 1.0 / 60.0)).sum();
        assert!((199..=200).contains(&total), "10 s of frames is 200 steps, got {total}");
        assert_eq!(take_steps(&mut acc, 100.0), MAX_STEPS);
        assert_eq!(take_steps(&mut acc, 0.0), 0, "backlog dropped");
    }

    #[test]
    fn only_lasting_slow_drawing_drops_quality_and_calm_restores_it() {
        let mut auto = AutoQuality::default();
        // A hitch now and then, or long frames that were all simulation, never add up.
        assert!((0..2000).all(|i| auto.judge(2, 0.1, if i % 10 == 0 { 0.1 } else { 0.016 }) == 2));
        let frames = (1..).find(|_| auto.judge(2, 0.05, 0.05) == 1).unwrap();
        assert!((60..=62).contains(&frames), "{frames}");
        let calm = (1..).find(|_| auto.judge(1, 0.016, 0.016) == 2).unwrap();
        assert!((1240..=1260).contains(&calm), "20 s after one drop, {calm}");
        assert!((0..5000).all(|_| auto.judge(2, 0.016, 0.016) == 2), "never above where it was");
    }

    #[test]
    fn start_view_leaves_no_margins() {
        for center in [p(0.0, 0.0), p(2900.0, 1600.0)] {
            let cam = Cam::cover(2930.0, 1648.0, (1600.0, 900.0), center, 0.0);
            let (a, b) = (cam.to_world(vec2(0.0, 0.0)), cam.to_world(vec2(1600.0, 900.0)));
            assert!(a.x > -1.0 && a.y > -1.0 && b.x < 2931.0 && b.y < 1649.0);
        }
    }

    #[test]
    fn the_whole_map_can_be_seen_on_any_screen() {
        for screen in [(1600.0, 900.0), (3440.0, 1440.0), (1024.0, 768.0)] {
            let start = Cam::cover(2930.0, 1648.0, screen, p(2900.0, 0.0), 0.0);
            let mut cam = start;
            cam.clamp(2930.0, 1648.0);
            assert!(cam.center.dist(start.center) < 0.01 && cam.zoom == start.zoom, "the start view is left alone");
            for _ in 0..20 {
                cam.zoom_at(vec2(50.0, 200.0), 1.0 / 1.2);
                cam.clamp(2930.0, 1648.0);
            }
            let (a, b) = (cam.to_screen(p(0.0, 0.0)), cam.to_screen(p(2930.0, 1648.0)));
            assert!(a.x > 0.0 && a.y > view::TOP && b.x < screen.0 && b.y < screen.1 - view::BOTTOM);
        }
    }

    #[test]
    fn zoom_keeps_the_cursor_point() {
        let mut cam = Cam::cover(1000.0, 1600.0, (1600.0, 900.0), p(500.0, 800.0), 0.0);
        let s = vec2(900.0, 300.0);
        let before = cam.to_world(s);
        cam.zoom_at(s, 3.0);
        assert!(cam.to_world(s).dist(before) < 0.01);
    }
}
