//! FILTH (FL2): filth sources (`specs/FILTH.md` 3): tracking, animals, bleeding, deaths, blasts, digging, rot, breakage.

use super::body::Rng;
use super::camp::Camp;
use super::filth::{Kind, NEAR, Pending};
use super::jobs::JobKey;
use super::{BlockView, ColonistId, Pos, Vec3, World, corpses, short};
use std::collections::{BTreeMap, HashMap};
use std::sync::RwLock;

/// A colonist's feet are looked at this often at most, each on its own tick.
pub const SAMPLE_EVERY: u64 = 10;
/// Most pick-ups a colonist carries.
pub const LOAD_MAX: u8 = 8;
/// Chance a loaded colonist drops a level on a built floor.
pub const DROP_P: f32 = 0.08;
/// Tracked drops per camp and tick.
pub const DROPS_PER_TICK: u32 = 2;
/// Open ground stays wet this long after rain.
pub const RAIN_MEMORY: u64 = 6000;
pub const ANIMALS_EVERY: u64 = 200;
pub const ANIMALS_PER_PASS: usize = 16;
/// Ticks between the drops of a bleeding colonist.
pub const DRIP_EVERY: u64 = 40;
pub const BILE_EVERY: u64 = 1000;
pub const BILE_P: f32 = 0.08;
/// Chance a dug rock, and a block a builder removes, leaves rubble.
pub const DIG_P: f32 = 0.2;
pub const CLEAR_P: f32 = 0.25;
/// An infection this bad makes its bearer vomit about once a day.
pub const INFECTION_VOMIT_AT: f32 = 0.5;

/// The runtime side of the sources (not saved).
#[derive(Clone, Debug, Default)]
pub struct Sources {
    rng: Option<Rng>,
    /// Each colonist's last sampled cell and what its feet carry.
    pub walkers: HashMap<ColonistId, Walk>,
    /// When it last rained at the camp.
    pub rained: Option<u64>,
    pub animals_at: Option<u64>,
    animal_next: usize,
    pub bile_at: Option<u64>,
    drip_at: u64,
    /// Colonists whose tool or garment just broke.
    pub broken: Vec<ColonistId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Walk {
    pub cell: Pos,
    pub load: Option<(Kind, u8)>,
}

/// What walking over the floor `id` picks up: the soil and the chance.
pub fn pickup(id: &str) -> Option<(Kind, f32)> {
    match id.strip_prefix("minecraft:")? {
        "grass_block" | "dirt" | "coarse_dirt" | "rooted_dirt" | "podzol" | "mycelium" | "moss_block" | "farmland" | "dirt_path" | "gravel" | "clay" => Some((Kind::Dirt, 0.25)),
        "mud" => Some((Kind::Dirt, 0.5)),
        "sand" | "red_sand" => Some((Kind::Sand, 0.25)),
        "snow_block" => Some((Kind::Dirt, 0.12)),
        _ => None,
    }
}

/// Ground nobody laid: animals leave nothing to clean there.
fn natural(id: &str) -> bool {
    pickup(id).is_some() || matches!(id.strip_prefix("minecraft:"), Some("stone" | "granite" | "diorite" | "andesite" | "deepslate" | "tuff" | "netherrack" | "sandstone" | "snow"))
}

/// What a mod's kind leaves where it bleeds and in a pen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ModSpecies {
    pub blood: Option<Kind>,
    pub pen_rate: f32,
}

/// The traits of a mod's kind that decide its [`ModSpecies`].
#[derive(Clone, Copy, Debug)]
pub struct SpeciesTraits<'a> {
    /// The health body plan id.
    pub body: &'a str,
    /// Monster, creature or axolotl spawn group.
    pub flesh_group: bool,
    pub skeleton: bool,
    pub arthropod: bool,
    pub mechanical: bool,
    pub pen: bool,
    pub body_size: f32,
}

pub fn mod_species(t: SpeciesTraits) -> ModSpecies {
    let pen_rate = match t.body_size {
        _ if !t.pen => 0.0,
        s if s >= 2.0 => 8.0,
        s if s >= 0.5 => 5.0,
        _ => 2.0,
    };
    let blood = match t.body {
        _ if !t.flesh_group || t.skeleton || t.mechanical => None,
        super::health::GOLEM | super::health::FISH => None,
        super::health::SLIME => Some(Kind::Slime),
        super::health::INSECT => Some(Kind::InsectBlood),
        _ if t.arthropod => Some(Kind::InsectBlood),
        _ => Some(Kind::Blood),
    };
    ModSpecies { blood, pen_rate }
}

/// Filled by the engine from the loaded kinds' traits; vanilla kinds are never in it.
static MOD_SPECIES: RwLock<BTreeMap<String, ModSpecies>> = RwLock::new(BTreeMap::new());

pub fn note_species(kind: &str, species: ModSpecies) {
    MOD_SPECIES.write().unwrap_or_else(|e| e.into_inner()).insert(kind.to_owned(), species);
}

pub fn forget_species() {
    MOD_SPECIES.write().unwrap_or_else(|e| e.into_inner()).clear();
}

fn species(kind: &str) -> Option<ModSpecies> {
    MOD_SPECIES.read().unwrap_or_else(|e| e.into_inner()).get(kind).copied()
}

/// Levels of filth a farm animal of `kind` leaves in a day on a built floor.
pub fn animal_rate(kind: &str) -> f32 {
    if let Some(mod_kind) = species(kind) {
        return mod_kind.pen_rate;
    }
    match short(kind) {
        "cow" | "mooshroom" | "horse" | "donkey" | "mule" => 8.0,
        "pig" | "sheep" | "goat" => 5.0,
        "chicken" | "rabbit" => 2.0,
        _ => 0.0,
    }
}

/// Whether a Minecraft damage type causes bleeding splatter (excludes fire, drowning, magic, starvation, etc.).
pub fn bleeding_damage_type(damage_type: &str) -> bool {
    !matches!(
        short(damage_type),
        "in_fire"
            | "on_fire"
            | "lava"
            | "hot_floor"
            | "campfire"
            | "drown"
            | "starve"
            | "freeze"
            | "magic"
            | "indirect_magic"
            | "wither"
            | "in_wall"
            | "cramming"
            | "dry_out"
            | "out_of_world"
            | "generic_kill"
            | "outside_border"
            | "sonic_boom"
    )
}

/// Blood splatter rolled for a combat hit: `(levels, base_chance, splash_neighbor)`.
pub fn combat_hit_blood(damage_type: &str, amount: f32) -> Option<(u8, f32, bool)> {
    if !amount.is_finite() || amount <= 0.0 || !bleeding_damage_type(damage_type) {
        return None;
    }
    if amount >= 8.0 {
        Some((2, 0.85, true))
    } else if amount >= 2.0 {
        Some((1, 0.50, false))
    } else {
        Some((1, 0.25, false))
    }
}

/// Whether an entity kind bleeds red blood on combat hits (colonists, players, animals and humanoid mobs).
pub fn combat_bleeds(kind: &str) -> bool {
    matches!(kind, "minecraft:player" | "foundry_settlements:colonist") || matches!(death_filth(kind), Some((Kind::Blood, _)))
}

/// What a death of a `kind` leaves. Colonists and raiders have their own rules; skeletons and creepers none.
pub fn death_filth(kind: &str) -> Option<(Kind, u8)> {
    let Some(vanilla) = kind.strip_prefix("minecraft:") else { return species(kind)?.blood.map(|filth| (filth, 2)) };
    let filth = match vanilla {
        "spider" | "cave_spider" | "silverfish" | "endermite" | "bee" => Kind::InsectBlood,
        "slime" | "magma_cube" => Kind::Slime,
        "zombie" | "husk" | "drowned" | "zombie_villager" | "zombified_piglin" | "zoglin" | "giant" | "piglin" | "piglin_brute" | "pillager" | "vindicator" | "evoker" | "illusioner" | "witch" => Kind::Blood,
        "cow" | "mooshroom" | "pig" | "sheep" | "goat" | "chicken" | "rabbit" | "horse" | "donkey" | "mule" | "llama" | "trader_llama" | "camel" | "wolf" | "cat" | "fox" | "ocelot" | "polar_bear" | "panda" | "hoglin" | "ravager" => Kind::Blood,
        _ => return None,
    };
    Some((filth, 2))
}

/// Rock a miner's pick breaks into rubble.
pub fn is_rock(id: &str) -> bool {
    let s = short(id);
    matches!(s, "stone" | "cobblestone" | "granite" | "diorite" | "andesite" | "deepslate" | "cobbled_deepslate" | "tuff" | "calcite" | "basalt" | "blackstone" | "netherrack" | "end_stone" | "sandstone" | "red_sandstone" | "dripstone_block")
        || s.ends_with("_ore")
        || super::ores::is_ore_path(s)
}

/// The cell a body at `v` stands in; a hair up, so a path's lower top still reads the cell above it.
pub fn feet_cell(v: Vec3) -> Pos {
    [v[0].floor() as i32, (v[1] + 0.1).floor() as i32, v[2].floor() as i32]
}

/// The id of the floor under `cell`, if it can carry filth.
fn floor_under(w: &dyn World, cell: Pos) -> Option<String> {
    let below = [cell[0], cell[1] - 1, cell[2]];
    match w.block(below) {
        BlockView::Block { id, .. } if w.sturdy_top(below) => Some(id),
        _ => None,
    }
}

impl Camp {
    /// A roll of the sources' own generator, so they never shift a colonist's body rolls.
    pub(crate) fn filth_roll(&mut self, p: f32) -> bool {
        let seed = self.owner as u64 ^ 0xF117_F117;
        self.rt.filth.sources.rng.get_or_insert_with(|| Rng::new(seed)).chance(p)
    }

    /// The tick's sources.
    pub(crate) fn filth_sources_tick(&mut self, w: &mut dyn World, now: u64) {
        let sky = w.weather(self.center);
        if sky.raining && sky.precipitation {
            self.rt.filth.sources.rained = Some(now);
        }
        for id in std::mem::take(&mut self.rt.filth.sources.broken) {
            if let Some(v) = w.colonist_pos(id) {
                self.add_filth(w, feet_cell(v), Kind::Trash, 1);
            }
        }
        self.track_soil(w, now);
        self.animal_filth(w, now);
        self.corpse_bile(w, now);
    }

    /// Colonists carry soil in from outside and drop it on built floors.
    fn track_soil(&mut self, w: &mut dyn World, now: u64) {
        let percent = self.rt.filth.settings.tracking_percent.max(0) as f32 / 100.0;
        if self.rt.filth.settings.off || percent == 0.0 {
            return;
        }
        let wet_ground = self.rt.filth.sources.rained.is_some_and(|t| now >= t && now - t <= RAIN_MEMORY);
        let mut drops = 0;
        for i in 0..self.colonists.len() {
            let id = self.colonists[i].id;
            if (now + u64::from(id.0)) % SAMPLE_EVERY != 0 {
                continue;
            }
            let Some(cell) = w.colonist_pos(id).map(feet_cell) else { continue };
            let walk = self.rt.filth.sources.walkers.get(&id).copied();
            if walk.is_some_and(|s| s.cell == cell) {
                continue;
            }
            let mut load = walk.and_then(|s| s.load);
            let floor = floor_under(w, cell);
            let snow = w.block_id(cell).as_deref() == Some("minecraft:snow");
            let soil = if snow { Some((Kind::Dirt, 0.12)) } else { floor.as_deref().and_then(pickup) };
            if let Some((kind, p)) = soil {
                let wet = kind == Kind::Dirt && (w.rain_on(cell).is_some() || wet_ground && w.open_sky(cell));
                if self.filth_roll(p * if wet { 2.0 } else { 1.0 } * percent) {
                    let n = load.map_or(0, |l| l.1);
                    load = Some((kind, (n + 1).min(LOAD_MAX)));
                }
            } else if let (Some((kind, n)), Some(floor), true) = (load, floor, drops < DROPS_PER_TICK) {
                let sheltered = if w.open_sky(cell) { 0.3 } else { 1.0 };
                let sterile = if short(&floor) == "sterile_tile" { 0.5 } else { 1.0 };
                if self.filth_roll(DROP_P * sheltered * sterile * percent) && self.track_filth(w, cell, kind) {
                    drops += 1;
                    load = (n > 1).then(|| (kind, n - 1));
                }
            }
            self.rt.filth.sources.walkers.insert(id, Walk { cell, load });
        }
    }

    /// One level carried on feet or hooves: never onto the ground it is picked up from.
    fn track_filth(&mut self, w: &mut dyn World, at: Pos, kind: Kind) -> bool {
        self.queue_filth(w, Pending { at, kind, n: 1, drip: false, tracked: true })
    }

    /// The rancher's animals dirty built floors, a few of them each pass.
    fn animal_filth(&mut self, w: &mut dyn World, now: u64) {
        if self.rt.filth.sources.animals_at.is_some_and(|t| now >= t && now < t + ANIMALS_EVERY) {
            return;
        }
        self.rt.filth.sources.animals_at = Some(now);
        let percent = self.rt.filth.settings.tracking_percent.max(0) as f32 / 100.0;
        let herd: Vec<(Pos, f32)> = self.rt.animals.iter().map(|(_, a)| (feet_cell(a.pos), animal_rate(&a.kind))).filter(|(p, rate)| *rate > 0.0 && self.filth_claim(*p)).collect();
        if herd.is_empty() || percent == 0.0 {
            return;
        }
        let start = self.rt.filth.sources.animal_next % herd.len();
        let sampled = herd.len().min(ANIMALS_PER_PASS);
        self.rt.filth.sources.animal_next = (start + sampled) % herd.len();
        for k in 0..sampled {
            let (cell, rate) = herd[(start + k) % herd.len()];
            if floor_under(w, cell).is_some_and(|f| !natural(&f)) && self.filth_roll(rate * ANIMALS_EVERY as f32 / super::perish::DAY * percent) {
                self.track_filth(w, cell, Kind::AnimalFilth);
            }
        }
    }

    /// A rotting body seeps onto one fixed cell beside it.
    fn corpse_bile(&mut self, w: &mut dyn World, now: u64) {
        let Some(last) = self.rt.filth.sources.bile_at.filter(|t| now >= *t) else {
            self.rt.filth.sources.bile_at = Some(now);
            return;
        };
        if now < last + BILE_EVERY {
            return;
        }
        self.rt.filth.sources.bile_at = Some(now);
        let rotting: Vec<(u32, Pos)> = self.corpses.iter().filter(|c| c.placed && c.stage() == corpses::Stage::Rotting && !self.rt.carried_corpse.contains_key(&c.id)).map(|c| (c.id, c.pos)).collect();
        for (id, pos) in rotting {
            if self.filth_roll(BILE_P) {
                let d = NEAR[1 + id as usize % (NEAR.len() - 1)];
                self.add_filth(w, [pos[0] + d[0], pos[1], pos[2] + d[1]], Kind::Bile, 1);
            }
        }
    }

    /// GORE / B-corpses / NEW-BLOOD1: bleeding colonists drip at a rate scaled by blood loss and `filth_blood_percent`;
    /// clotted/tended wounds stop. Heavy/arterial bleeding (>= 100%/day) drops thicker stains that can spill into a pool.
    pub(crate) fn drip_blood(&mut self, w: &mut dyn World, now: u64) {
        let last = self.rt.filth.sources.drip_at;
        if now >= last && now < last + DRIP_EVERY {
            return;
        }
        self.rt.filth.sources.drip_at = now;
        let scale = self.rt.filth.settings.blood_scale();
        if self.rt.filth.settings.off || scale <= 0.0 {
            return;
        }
        for i in 0..self.colonists.len() {
            // Percent of all blood lost per day, as the body sheet shows it.
            let percent = self.colonists[i].body.bleed_rate() * 2400.0;
            if percent <= 0.0 || !self.filth_roll(((percent / 50.0).clamp(0.1, 1.0) * scale).min(1.0)) {
                continue;
            }
            if let Some(v) = w.colonist_pos(self.colonists[i].id) {
                let cell = feet_cell(v);
                if percent >= 100.0 {
                    self.add_filth(w, cell, Kind::Blood, 2);
                } else {
                    self.add_drip(w, cell);
                }
            }
        }
    }

    /// NEW-BLOOD1: combat hit blood splatter at `at`, scaled by `filth_blood_percent`.
    /// Heavy/critical hits drop thicker stains and may splash an adjacent floor cell.
    pub fn combat_blood(&mut self, w: &mut dyn World, at: Pos, damage_type: &str, amount: f32) -> bool {
        let scale = self.rt.filth.settings.blood_scale();
        if self.rt.filth.settings.off || scale <= 0.0 || !self.filth_claim(at) {
            return false;
        }
        let Some((levels, base_p, splash)) = combat_hit_blood(damage_type, amount) else {
            return false;
        };
        if !self.filth_roll((base_p * scale).min(1.0)) {
            return false;
        }
        let placed = self.add_filth(w, at, Kind::Blood, levels);
        if placed && splash && self.filth_roll((0.4 * scale).min(1.0)) {
            let idx = 1 + ((at[0].wrapping_mul(31) ^ at[2].wrapping_mul(17) ^ (amount.to_bits() as i32)) as usize % (NEAR.len() - 1));
            let d = NEAR[idx];
            self.add_filth(w, [at[0] + d[0], at[1], at[2] + d[1]], Kind::Blood, 1);
        }
        placed
    }

    /// NEW-BLOOD1: surgery cuts and amputations drop blood under/beside the hospital bed.
    pub fn surgery_blood(&mut self, w: &mut dyn World, at: Pos, amputation: bool, failed: bool) -> bool {
        if self.rt.filth.settings.off || self.rt.filth.settings.blood_suppressed() {
            return false;
        }
        let levels = if amputation || failed { 2 } else { 1 };
        self.add_filth(w, at, Kind::Blood, levels)
    }

    /// NEW-BLOOD1: combat hits queued by `living_damage_post` inside claims (colonists, prisoners, players, animals).
    pub fn filth_combat_hits(&mut self, w: &mut dyn World, hits: &[(String, Pos, String, f32)]) {
        for (entity_kind, at, damage_type, amount) in hits {
            if combat_bleeds(entity_kind) {
                self.combat_blood(w, *at, damage_type, *amount);
            }
        }
    }

    /// What a colonist's job leaves of the block `id` it just broke at `pos`.
    pub(crate) fn rubble_of(&mut self, w: &mut dyn World, job: &JobKey, pos: Pos, id: &str) {
        let (kind, p) = match job {
            JobKey::Dig { .. } if is_rock(id) => (Kind::RockRubble, DIG_P),
            JobKey::Clear { .. } if super::construction::leaves_rubble(id) => (Kind::Rubble, CLEAR_P),
            _ => return,
        };
        if self.filth_roll(p) {
            self.add_filth(w, pos, kind, 1);
        }
    }

    /// Deaths and explosions the hooks queued; each camp takes what lies on its land.
    pub fn filth_events(&mut self, w: &mut dyn World, deaths: &[(String, Pos)], explosions: &[Vec<Pos>]) {
        for (kind, at) in deaths {
            if let Some((filth, n)) = death_filth(kind) {
                self.add_filth(w, *at, filth, n);
            }
        }
        for cell in explosions.iter().flatten() {
            self.add_filth(w, *cell, Kind::Rubble, 2);
        }
    }
}
