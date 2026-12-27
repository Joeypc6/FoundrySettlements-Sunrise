//! FIRE-F1: the fire model (FIRE.md sections 1.1, 3, 4, 11). Each fire is a record on the burning
//! fuel block (size, fuel HP, cause); a vanilla fire block beside it is only the picture. One **pass**
//! every [`PASS_TICKS`] grows it, burns its fuel and throws a spark.
//!
//! A [`FireBook`] and a [`Footprint`] make a fire area: a camp is one kind, a faction site another.
//! The camp's glue (and the seams slices F2 to F7 fill) is the `impl Camp` at the end.
//!
//! Constants marked [game] are the colony sim's `Fire.cs` **as recalled, not re-read from a source**: treat
//! them as tunable. [chosen] are Foundry's own.
//!
//! No world scans: the records are the index, and a pass reads only blocks beside its own fire.

use super::body::Rng;
use super::camp::Camp;
use super::claims::Claim;
use super::fire_aftermath::Loss;
use super::fire_fighting::{chebyshev, natural};
use super::fire_materials::{self as materials, Material, offset};
use super::fire_weather::{self as weather, Wind};
use super::rules::Rules;
use super::{BlockView, ColonistId, Pos, World};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One fire step: the colony sim's 150 ticks are 60 Foundry ticks (3 s).
pub const PASS_TICKS: u64 = 60;
pub const MIN_SIZE: f32 = 0.1;
pub const MAX_SIZE: f32 = 1.75; // [game]
/// From this size a fire throws sparks. [game]
pub const SPREAD_SIZE: f32 = 1.0;
/// Growth per pass, times the fuel's flammability: 0.00055 x 150. [game]
pub const GROWTH: f32 = 0.0825;
/// Blocks past a claim (or a faction site's pieces) that are still managed. [chosen]
pub const RIM: i32 = 8;
/// A new fire this close to a burning one belongs to its incident. [chosen]
pub const INCIDENT_GAP: i32 = 8;
/// Records per camp and per world; at the cap sparks are dropped.
pub const AREA_CAP: usize = 128;
pub const WORLD_CAP: usize = 256;
pub const PASSES_PER_TICK: usize = 8;
/// Block writes (visuals, burnt blocks, outward sparks) per tick per world; the rest wait.
pub const WRITES_PER_TICK: u32 = 8;
/// Reach of a Quench Popper and how long its ground won't light (F7). [chosen]
pub const FOAM_RADIUS: i32 = 6;
pub const FOAM_TICKS: u64 = 24_000;
/// How often the camp looks at the sky, so it knows the ground is still damp.
const RAIN_LOOK: u64 = 200;
/// FIRE-F2: how often the camp adopts the fires its scan saw.
pub const ADOPT_LOOK: u64 = 100;
/// FIRE-F2: fire on these never goes out in vanilla and gets no record.
pub const INFINIBURN: &str = "minecraft:infiniburn_overworld";
/// Soul fire on soul sand/soil burns on purpose and gets no record.
pub const SOUL_FIRE_BASE: &str = "minecraft:soul_fire_base_blocks";

/// Whether a fire block at `at` sits on an intentional base (netherrack, soul sand/soil, fireplace, etc.).
pub fn is_intentional_fire(w: &dyn World, at: Pos) -> bool {
    let below = [at[0], at[1] - 1, at[2]];
    w.block_in_tag(below, INFINIBURN)
        || w.block_in_tag(below, SOUL_FIRE_BASE)
        || w.block_id(below).is_some_and(|id| materials::is_intentional_fire_base(&id) || materials::is_safe_heat_or_light(&id))
}
/// Undrained events kept for the engine.
const EVENTS_KEPT: usize = 256;

/// Burning projectiles (F6): an arrow on fire or a small fireball lights a block with `0.5 x flam`.
pub const PROJECTILE_SIZE: f32 = MIN_SIZE;
pub fn projectile_chance(flam: f32) -> f32 {
    (0.5 * flam).clamp(0.0, 1.0)
}

/// Raider fire numbers (FIRE.md section 4). RAIDS owns the raiders (`core/raid_fire.rs`) and calls
/// [`Camp::ignite_at`] with [`Cause::Raider`] or the projectile row. [chosen]
pub mod raider {
    /// One raider in this many carries a torch, from this raid size on.
    pub const TORCH_ONE_IN: u32 = 5;
    pub const TORCH_RAID_SIZE: u32 = 8;
    /// Ticks at a flammable wall per attempt, its chance, and the fire it starts.
    pub const TORCH_TICKS: u32 = 40;
    pub const TORCH_CHANCE: f32 = 0.35;
    pub const TORCH_SIZE: f32 = 0.2;
}

/// What started a fire.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cause {
    /// A Foundry spark.
    #[default]
    Spark,
    /// Vanilla fire spreading in from outside the managed area.
    Spread,
    /// A vanilla fire found with no record (a player's flint and steel, a fire charge, another mod).
    Adopted,
    Lightning,
    Lava,
    Hearth,
    Cooking,
    Projectile,
    Arson,
    Raider,
    Debug,
    /// Another colony's raiders: the `pvp_allow_arson` rule decides, not `arson`.
    Rival,
}

impl Cause {
    /// Somebody set it on purpose: off with the `arson` rule.
    pub fn is_arson(self) -> bool {
        matches!(self, Cause::Arson | Cause::Raider)
    }
}

/// One burning block.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fire {
    /// The fuel block.
    pub at: Pos,
    /// Its id when it caught: a different block there puts the fire out.
    pub block: String,
    pub size: f32,
    /// Fuel left.
    pub hp: f32,
    pub flam: f32,
    pub cause: Cause,
    /// When the next pass is due.
    pub next: u64,
    /// The vanilla fire block showing it.
    pub visual: Option<Pos>,
    #[serde(default)]
    pub incident: u32,
}

/// Fire on a colonist (F3 runs it).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Attached {
    pub size: f32,
    pub next: u64,
}

/// One cluster of fires, from its first record to its last one gone.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Incident {
    pub id: u32,
    pub started: u64,
    /// Blocks and stored items lost (F5 counts the items).
    pub blocks: u32,
    pub items: u32,
    /// A record of it stood inside the claim.
    pub claimed: bool,
    /// Every record of it is lava, lightning or adopted fire on natural growth away from home.
    pub wild: bool,
    /// It took something of the colony's: a building's block or a container.
    pub owned: bool,
}

impl Incident {
    /// Whether the colony hears of it.
    pub fn reported(&self) -> bool {
        self.claimed && (self.owned || !self.wild)
    }
}

/// Why a fire is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doused {
    /// The fuel block was removed or changed.
    FuelGone,
    /// Water beside it: the hiss.
    Water,
    Rain,
    Beaten,
    Foam,
}

/// What the model tells the rest of the mod.
#[derive(Clone, Debug, PartialEq)]
pub enum FireEvent {
    Out { pos: Pos, why: Doused },
    /// The fuel is used up: the block is to be removed.
    BurntOut { pos: Pos, block: String, cause: Cause, incident: u32 },
    /// FIRE-F5: a pass burnt into the fuel at `pos` without using it up (what it holds suffers).
    Scorched(Pos),
    /// F3 raises these two.
    ColonistCaught(ColonistId),
    ColonistBurnt { who: ColonistId, points: f32 },
    IncidentStarted { at: Pos },
    IncidentEnded(Incident),
}

/// The ground whose fires Foundry runs: rectangles of (min x, min z, max x, max z), rim included.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Footprint {
    pub heart: Pos,
    pub rects: Vec<[i32; 4]>,
}

impl Footprint {
    /// A colony's claim (`radius` chunks around the heart's chunk) plus the rim.
    pub fn claim(heart: Pos, radius: i32) -> Footprint {
        let [cx, cz] = super::claims::chunk(heart);
        let rect = [(cx - radius) * 16 - RIM, (cz - radius) * 16 - RIM, (cx + radius) * 16 + 15 + RIM, (cz + radius) * 16 + 15 + RIM];
        Footprint { heart, rects: vec![rect] }
    }

    /// A faction site's built pieces (corner pairs) plus the rim.
    pub fn pieces(heart: Pos, boxes: &[[Pos; 2]]) -> Footprint {
        let rects = boxes
            .iter()
            .map(|[a, b]| [a[0].min(b[0]) - RIM, a[2].min(b[2]) - RIM, a[0].max(b[0]) + RIM, a[2].max(b[2]) + RIM])
            .collect();
        Footprint { heart, rects }
    }

    pub fn contains(&self, p: Pos) -> bool {
        self.rects.iter().any(|r| p[0] >= r[0] && p[2] >= r[1] && p[0] <= r[2] && p[2] <= r[3])
    }
}

/// Which of `areas` owns the fire at `p`: of those holding it, the one with the nearest heart.
pub fn owner_of(areas: &[Footprint], p: Pos) -> Option<usize> {
    let far = |h: Pos| i64::from(h[0] - p[0]).pow(2) + i64::from(h[2] - p[2]).pow(2);
    areas.iter().enumerate().filter(|(_, a)| a.contains(p)).min_by_key(|(_, a)| far(a.heart)).map(|(i, _)| i)
}

/// What a fire area tells the model besides its records.
pub struct Area<'a> {
    pub footprint: &'a Footprint,
    /// Whether a cell is claimed land (the footprint adds a rim).
    pub claimed: &'a dyn Fn(Pos) -> bool,
    /// Whether a cell is by a building or a stockpile.
    pub near_home: &'a dyn Fn(Pos) -> bool,
    /// The temperature (degrees C) of a cell, where known.
    pub temp: &'a dyn Fn(&dyn World, Pos) -> Option<f32>,
    /// A class the block id doesn't tell (a sculpture's material).
    pub special: &'a dyn Fn(Pos, &str) -> Option<Option<Material>>,
    /// Flammability factor of a block (fireproofing, F7); 1 as built.
    pub scale: &'a dyn Fn(Pos) -> f32,
}

impl Area<'_> {
    /// What the block at `p` is to a fire here; `None` when it can't catch.
    pub fn material(&self, w: &dyn World, p: Pos) -> Option<Material> {
        let mut m = materials::at(w, p, self.special)?;
        m.flam *= (self.scale)(p);
        (m.flam > 0.0).then_some(m)
    }
}

/// The world's fire rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub spread: bool,
    pub percent: i32,
    pub arson: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { spread: true, percent: 100, arson: true }
    }
}

impl Settings {
    pub fn of(r: &Rules) -> Settings {
        Settings { spread: r.fire_spread, percent: r.fire_spread_percent, arson: r.arson }
    }
}

/// One call's limits.
#[derive(Clone, Copy, Debug)]
pub struct Ctx {
    pub settings: Settings,
    pub wind: Wind,
    /// Records in the world's other areas (for [`WORLD_CAP`]).
    pub others: usize,
    /// Block writes still allowed this tick.
    pub writes: u32,
}

impl Ctx {
    fn write(&mut self) -> bool {
        let ok = self.writes > 0;
        self.writes = self.writes.saturating_sub(1);
        ok
    }
}

/// An area's fires, saved with it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FireBook {
    pub fires: Vec<Fire>,
    /// Foam: its centre and when it wears off (F7).
    pub foamed: Vec<(Pos, u64)>,
    /// Burnt blueprint blocks by workplace id, for the repair order (F5).
    pub burned: BTreeMap<u32, u32>,
    pub incidents: Vec<Incident>,
    /// Body points of burns each colonist took while the camp burned (F3 fills, F3 and F4 read).
    pub burns: BTreeMap<u32, f32>,
    /// Visual fire blocks still to take away.
    pub clears: Vec<Pos>,
    /// When it last rained here.
    pub rained: Option<u64>,
    pub rng: u64,
}

impl FireBook {
    /// Nothing worth saving.
    pub fn is_empty(&self) -> bool {
        self.fires.is_empty() && self.foamed.is_empty() && self.burned.is_empty() && self.incidents.is_empty() && self.burns.is_empty() && self.clears.is_empty()
    }

    pub fn at(&self, p: Pos) -> Option<&Fire> {
        self.fires.iter().find(|f| f.at == p)
    }

    /// Whether foam keeps `p` from catching.
    pub fn foamed(&self, p: Pos, now: u64) -> bool {
        self.foamed.iter().any(|&(c, until)| now < until && in_foam(c, p))
    }

    /// Sets the block at `pos` (or the most flammable one beside it) alight. False when nothing there
    /// burns, it burns already, a rule, foam or a cap refuses, or it lies outside the area.
    pub fn ignite(&mut self, w: &mut dyn World, area: &Area, ctx: &mut Ctx, pos: Pos, size: f32, cause: Cause, events: &mut Vec<FireEvent>) -> bool {
        if (cause.is_arson() && !ctx.settings.arson) || (cause == Cause::Spread && !ctx.settings.spread) {
            return false;
        }
        let found = area.material(w, pos).map(|m| (pos, m)).or_else(|| {
            let beside = materials::FACES.iter().map(|&d| offset(pos, d)).filter_map(|p| area.material(w, p).map(|m| (p, m)));
            beside.reduce(|best, next| if next.1.flam > best.1.flam { next } else { best })
        });
        let Some((at, m)) = found else { return false };
        if !area.footprint.contains(at) || self.at(at).is_some() || self.foamed(at, w.time()) {
            return false;
        }
        if w.block_id(at).as_deref() == Some(materials::TNT_ID) {
            return ctx.write() && w.prime_tnt(at);
        }
        self.light(w, area, ctx, at, m, size, cause, events)
    }

    fn light(&mut self, w: &mut dyn World, area: &Area, ctx: &mut Ctx, at: Pos, m: Material, size: f32, cause: Cause, events: &mut Vec<FireEvent>) -> bool {
        if self.fires.len() >= AREA_CAP || self.fires.len() + ctx.others >= WORLD_CAP {
            return false;
        }
        let Some(block) = w.block_id(at) else { return false };
        let now = w.time();
        // Stagger passes by position: half a pass to one and a half before the first.
        let spread = (at[0] as u64).wrapping_mul(0x9E37_79B9) ^ (at[1] as u64).wrapping_mul(0x85EB_CA6B) ^ (at[2] as u64).wrapping_mul(0xC2B2_AE35);
        if self.rng == 0 {
            self.rng = spread ^ now ^ 0xF1AE;
        }
        let wild = matches!(cause, Cause::Lava | Cause::Lightning | Cause::Adopted) && natural(&*w, at, &block) && !(area.near_home)(at);
        let incident = self.join_incident(area, at, wild, now, events);
        let mut visual = None;
        if ctx.writes > 0 {
            visual = w.ignite_visual(at);
            ctx.writes -= u32::from(visual.is_some());
        }
        let next = now + PASS_TICKS / 2 + spread % PASS_TICKS;
        self.fires.push(Fire { at, block, size: size.clamp(MIN_SIZE, MAX_SIZE), hp: m.hp, flam: m.flam, cause, next, visual, incident });
        true
    }

    /// The oldest incident burning within [`INCIDENT_GAP`] of `at`, else a new one; its id.
    fn join_incident(&mut self, area: &Area, at: Pos, wild: bool, now: u64, events: &mut Vec<FireEvent>) -> u32 {
        let near = |i: &Incident| self.fires.iter().any(|f| f.incident == i.id && chebyshev(f.at, at) <= INCIDENT_GAP);
        let k = self.incidents.iter().position(near).unwrap_or_else(|| {
            let id = self.incidents.iter().map(|i| i.id).max().map_or(1, |n| n + 1);
            self.incidents.push(Incident { id, started: now, wild: true, ..Default::default() });
            events.push(FireEvent::IncidentStarted { at });
            self.incidents.len() - 1
        });
        let incident = &mut self.incidents[k];
        incident.claimed |= (area.claimed)(at);
        incident.wild &= wild;
        incident.id
    }

    /// Adds what a record of incident `id` took.
    pub(crate) fn tally(&mut self, id: u32, loss: Loss) {
        if let Some(incident) = self.incidents.iter_mut().find(|i| i.id == id) {
            incident.items += loss.items;
            incident.owned |= loss.owned;
        }
    }

    /// Takes the record at `at` out and marks its visual for removal.
    fn remove(&mut self, at: Pos) -> Option<Fire> {
        let i = self.fires.iter().position(|f| f.at == at)?;
        let f = self.fires.remove(i);
        if let Some(v) = f.visual {
            self.clears.push(v);
        }
        Some(f)
    }

    /// Puts the fire on `at` out.
    pub fn douse(&mut self, at: Pos, why: Doused, events: &mut Vec<FireEvent>) -> bool {
        let gone = self.remove(at).is_some();
        if gone {
            // FIRE-F4: a fire put out stays out: every flame beside its fuel goes too, not only its picture,
            // or the camp would adopt the one left over and light it again.
            if why != Doused::FuelGone {
                for cell in materials::FACES.iter().map(|&d| offset(at, d)) {
                    let others = self.fires.iter().any(|f| materials::FACES.iter().any(|&d| offset(cell, d) == f.at));
                    if !others && !self.clears.contains(&cell) {
                        self.clears.push(cell);
                    }
                }
            }
            events.push(FireEvent::Out { pos: at, why });
        }
        gone
    }

    /// A blow (or a splash) takes `amount` off the fire on `at`; true when that put it out.
    pub fn beat(&mut self, at: Pos, amount: f32, events: &mut Vec<FireEvent>) -> bool {
        let Some(f) = self.fires.iter_mut().find(|f| f.at == at) else { return false };
        f.size -= amount;
        f.size < MIN_SIZE && self.douse(at, Doused::Beaten, events)
    }

    /// Foam around `centre` (F7): every fire in reach goes out and nothing there lights for a day.
    pub fn foam(&mut self, centre: Pos, now: u64, events: &mut Vec<FireEvent>) {
        let reached: Vec<Pos> = self.fires.iter().map(|f| f.at).filter(|&p| in_foam(centre, p)).collect();
        for p in reached {
            self.douse(p, Doused::Foam, events);
        }
        self.foamed.push((centre, now + FOAM_TICKS));
    }

    /// Marks the flames foam around `centre` reaches that no record shows.
    pub fn smother(&mut self, w: &dyn World, centre: Pos) {
        let side = || -FOAM_RADIUS..=FOAM_RADIUS;
        let cells = side().flat_map(|x| side().flat_map(move |y| side().map(move |z| [x, y, z])));
        for d in cells {
            let p = offset(centre, d);
            if in_foam(centre, p) && !self.clears.contains(&p) && w.block_id(p).is_some_and(|id| materials::is_fire(&id)) {
                self.clears.push(p);
            }
        }
    }

    /// Ends every incident with no record left; `others_burning`: a colonist still burns.
    pub fn close_incidents(&mut self, others_burning: bool, events: &mut Vec<FireEvent>) {
        let fires = &self.fires;
        let (open, over): (Vec<_>, Vec<_>) = std::mem::take(&mut self.incidents).into_iter().partition(|i| fires.iter().any(|f| f.incident == i.id));
        self.incidents = open;
        events.extend(over.into_iter().map(FireEvent::IncidentEnded));
        if self.incidents.is_empty() && !others_burning {
            self.burns.clear();
        }
    }

    /// One tick: clears old visuals and runs the passes that are due, at most [`PASSES_PER_TICK`].
    /// Burnt blocks come back as [`FireEvent::BurntOut`]; the caller removes them.
    pub fn step(&mut self, w: &mut dyn World, area: &Area, ctx: &mut Ctx, events: &mut Vec<FireEvent>) {
        let now = w.time();
        self.foamed.retain(|&(_, until)| now < until);
        let mut due: Vec<(u64, Pos)> = self.fires.iter().filter(|f| f.next <= now).map(|f| (f.next, f.at)).collect();
        due.sort_unstable();
        let mut gone = Vec::new();
        for (_, at) in due.into_iter().take(PASSES_PER_TICK) {
            self.pass(w, area, ctx, at, &mut gone, events);
        }
        self.flush_clears(w, ctx);
    }

    fn flush_clears(&mut self, w: &mut dyn World, ctx: &mut Ctx) {
        while let Some(&v) = self.clears.first() {
            // Another fire may be shown by the same block.
            // FIRE-F4: an intentional flame (netherrack, soul sand/soil, etc.) is not ours to put out.
            if !self.fires.iter().any(|f| f.visual == Some(v)) && w.block(v) != BlockView::Unloaded && w.block_id(v).is_some_and(|id| materials::is_fire(&id)) && !is_intentional_fire(w, v) {
                if !ctx.write() {
                    return;
                }
                w.clear_fire(v);
            }
            self.clears.remove(0);
        }
    }

    fn pass(&mut self, w: &mut dyn World, area: &Area, ctx: &mut Ctx, at: Pos, gone: &mut Vec<Pos>, events: &mut Vec<FireEvent>) {
        let now = w.time();
        let Some(i) = self.fires.iter().position(|f| f.at == at) else { return };
        // Frozen: unloaded, or no player within the game rule's radius.
        if w.block(at) == BlockView::Unloaded || !w.fire_ticking(at) {
            self.fires[i].next = now + PASS_TICKS;
            return;
        }
        if w.block_id(at).as_deref() != Some(self.fires[i].block.as_str()) {
            self.douse(at, Doused::FuelGone, events);
            return;
        }
        if materials::wet_through(w, at) {
            self.douse(at, Doused::Water, events);
            return;
        }
        let wet = weather::falling_on(w, at);
        if wet.is_some() {
            self.rained = Some(now);
        }
        let mut rng = Rng(self.rng);
        // A burnt-out fire waiting for a free block write neither grows nor burns on.
        if self.fires[i].hp > 0.0 {
            match wet {
                Some(p) => {
                    self.fires[i].size -= p.douse();
                    if self.fires[i].size < MIN_SIZE {
                        self.douse(at, Doused::Rain, events);
                        return;
                    }
                }
                None => {
                    let heat = (area.temp)(&*w, air_side(&self.fires[i])).map_or(1.0, weather::growth_factor);
                    let f = &mut self.fires[i];
                    f.size = (f.size + GROWTH * f.flam * heat).min(MAX_SIZE);
                }
            }
            let f = &mut self.fires[i];
            let burn = (0.0125 + 0.0036 * f.size).clamp(0.0125, 0.05) * 150.0; // [game]
            f.hp -= burn.floor() + f32::from(u8::from(rng.chance(burn.fract())));
        }
        self.rng = rng.0;
        if self.fires[i].hp <= 0.0 {
            if !ctx.write() {
                self.fires[i].next = now + 1;
                return;
            }
            if let Some(f) = self.remove(at) {
                if let Some(incident) = self.incidents.iter_mut().find(|i| i.id == f.incident) {
                    incident.blocks += 1;
                }
                gone.push(at);
                events.push(FireEvent::BurntOut { pos: at, block: f.block, cause: f.cause, incident: f.incident });
            }
            return;
        }
        events.push(FireEvent::Scorched(at)); // FIRE-F5
        if wet.is_none() && ctx.settings.spread && self.fires[i].size >= SPREAD_SIZE {
            self.spark(w, area, ctx, at, gone, events);
        }
        // Vanilla ages fire blocks out: put the picture back.
        let Some(i) = self.fires.iter().position(|f| f.at == at) else { return };
        self.fires[i].next = now + PASS_TICKS;
        let shown = self.fires[i].visual.is_some_and(|v| w.block_id(v).is_some_and(|id| materials::is_fire(&id)));
        if !shown && ctx.writes > 0 {
            self.fires[i].visual = w.ignite_visual(at);
            ctx.writes -= u32::from(self.fires[i].visual.is_some());
        }
    }

    /// One spark from the fire on `from`: near (one of the 26 neighbours, upward favoured) or a jump.
    pub fn spark(&mut self, w: &mut dyn World, area: &Area, ctx: &mut Ctx, from: Pos, gone: &[Pos], events: &mut Vec<FireEvent>) {
        let now = w.time();
        let open = weather::in_the_open(w, from);
        let wind = if open { ctx.wind } else { Wind::CALM };
        let mut rng = Rng(self.rng);
        let jump = rng.chance(wind.jump_chance());
        let step = if jump { jump_step(&mut rng, wind) } else { near_step(&mut rng) };
        let roll = rng.f32();
        self.rng = rng.0;
        let target = offset(from, step);
        if jump && !clear_line(w, from, step) {
            return;
        }
        if gone.contains(&target) || self.at(target).is_some() || self.foamed(target, now) {
            return;
        }
        let Some(m) = area.material(w, target) else { return };
        let temp = (area.temp)(&*w, [target[0], target[1] + 1, target[2]]).map_or(1.0, weather::temp_factor);
        let dry = weather::dry_factor(w.weather(target).precipitation, self.rained.map(|r| now.saturating_sub(r)));
        let mult = ctx.settings.percent as f32 / 100.0 * temp * dry * wind.factor(step[0], step[2]);
        if roll >= (m.flam * mult).clamp(0.0, 1.0) {
            return;
        }
        if w.block_id(target).as_deref() == Some(materials::TNT_ID) {
            if ctx.write() {
                w.prime_tnt(target);
            }
        } else if area.footprint.contains(target) {
            self.light(w, area, ctx, target, m, MIN_SIZE, Cause::Spark, events);
        } else if ctx.writes > 0 {
            // Out of the managed ground: a vanilla fire, and vanilla takes it from there.
            ctx.writes -= u32::from(w.ignite_visual(target).is_some());
        }
    }
}

fn in_foam(centre: Pos, p: Pos) -> bool {
    let d = |i: usize| i64::from(centre[i] - p[i]).pow(2);
    d(0) + d(1) + d(2) <= i64::from(FOAM_RADIUS).pow(2)
}

/// The cell whose air feeds a fire: its visual, else the one above.
fn air_side(f: &Fire) -> Pos {
    f.visual.unwrap_or([f.at[0], f.at[1] + 1, f.at[2]])
}

/// One of the 26 neighbours, up weighted 2, level 1, down 0.5 (flames climb). [chosen]
fn near_step(rng: &mut Rng) -> [i32; 3] {
    const LAYERS: [(i32, f32); 3] = [(1, 18.0), (0, 8.0), (-1, 4.5)];
    let mut roll = rng.f32() * 30.5;
    let mut dy = -1;
    for (layer, weight) in LAYERS {
        if roll < weight {
            dy = layer;
            break;
        }
        roll -= weight;
    }
    loop {
        let (dx, dz) = ((rng.next_u64() % 3) as i32 - 1, (rng.next_u64() % 3) as i32 - 1);
        if (dx, dy, dz) != (0, 0, 0) {
            return [dx, dy, dz];
        }
    }
}

/// The cells an ember can jump to: two away, level or up [wiki: embers travel up to two tiles]; three
/// only downwind in a strong wind. [chosen]
pub fn jump_steps(wind: Wind) -> Vec<[i32; 3]> {
    let mut out = Vec::new();
    for dy in 0..=2 {
        for dx in -3i32..=3 {
            for dz in -3i32..=3 {
                let far = dx.abs().max(dz.abs()).max(dy);
                if far == 2 || (far == 3 && wind.w >= weather::STRONG && wind.alignment(dx, dz) > 0.7) {
                    out.push([dx, dy, dz]);
                }
            }
        }
    }
    out
}

fn jump_step(rng: &mut Rng, wind: Wind) -> [i32; 3] {
    let steps = jump_steps(wind);
    steps[(rng.next_u64() % steps.len() as u64) as usize]
}

/// Whether an ember can fly from `from` by `step`: only air, plants, fire and open doors between.
fn clear_line(w: &dyn World, from: Pos, step: [i32; 3]) -> bool {
    let n = step[0].abs().max(step[1].abs()).max(step[2].abs());
    (1..n).all(|k| {
        let along = |i: usize| (step[i] as f32 * k as f32 / n as f32).round() as i32;
        let c = offset(from, [along(0), along(1), along(2)]);
        match w.block(c) {
            BlockView::Unloaded => false,
            BlockView::Air => !w.is_water(c),
            BlockView::Block { id, mature } => {
                materials::is_fire(&id) || w.property(c, "open").is_some_and(|v| v == "true") || materials::of(&id, mature, &|t| w.block_in_tag(c, t), &|| None) == materials::PLANT
            }
        }
    })
}

// ------------------------------------------------------------------------------------- the camp's fires

/// What a safety factor is asked for (research and orders, F7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Safety {
    /// Beating speed (F4).
    Beating,
    /// Hearth and cooking accidents (F6).
    HearthAccident,
    CookingAccident,
    /// The flammability of the block here (fireproofed buildings).
    Flammability(Pos),
}

/// The camp's fire-safety factor: 1 until F7.
pub fn safety_factor(_camp: &Camp, _kind: Safety) -> f32 {
    1.0
}

/// A fire target for a fighter (F4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeatTarget {
    Fire(Pos),
    Colonist(ColonistId),
}

/// The camp's fire state that is not saved.
#[derive(Clone, Debug, Default)]
pub struct FireRt {
    /// The world's rules and its other areas' records, set by the adapter.
    pub settings: Settings,
    pub others: usize,
    /// Block writes the adapter grants the next tick (else [`WRITES_PER_TICK`]), and what was left.
    pub allowance: Option<u32>,
    pub spare: Option<u32>,
    /// A forced wind (tests and debugging); else the day's.
    pub wind: Option<Wind>,
    /// Events for the adapter (sounds, chat) to drain.
    pub events: Vec<FireEvent>,
    /// FIRE-F5: ash and rubble waiting for a free block write.
    pub litter: Vec<(Pos, super::filth::Kind)>,
}

fn sculpture_fuel(camp: &Camp, p: Pos, id: &str, data: &super::materials::MaterialData) -> Option<Option<Material>> {
    if !matches!(id, "foundry_settlements:sculpture_small" | "foundry_settlements:sculpture_large" | "foundry_settlements:sculpture_grand") {
        return materials::built(id, data);
    }
    camp.studio.at(p).map(|s| {
        let material = super::sculpture_materials::resolve_or_category(s.material_id.as_deref(), s.material);
        materials::sculpture_with_data(&material, data)
    })
}

impl Camp {
    /// The ground whose fires this camp runs.
    pub fn fire_footprint(&self) -> Footprint {
        Footprint::claim(self.hall.unwrap_or(self.center), self.claim_radius)
    }

    /// Runs `f` on the camp's book with the camp as its area, then acts on what happened. The book is
    /// out of the camp meanwhile: the area's closures must not read `camp.fires`.
    fn with_fire_area<R>(&mut self, w: &mut dyn World, writes: u32, f: impl FnOnce(&mut FireBook, &mut dyn World, &Area, &mut Ctx, &mut Vec<FireEvent>) -> R) -> R {
        let mut book = std::mem::take(&mut self.fires);
        let mut events = Vec::new();
        let mut ctx = Ctx {
            settings: self.rt.blaze.settings,
            wind: self.rt.blaze.wind.unwrap_or_else(|| weather::wind(w.time() / super::thoughts::DAY)),
            others: self.rt.blaze.others,
            writes,
        };
        let footprint = self.fire_footprint();
        let claim = Claim::of(self);
        let material_data = w.material_data();
        let out = {
            let camp = &*self;
            let home = std::cell::OnceCell::new();
            let area = Area {
                footprint: &footprint,
                claimed: &|p| claim.holds(p),
                near_home: &|p| home.get_or_init(|| camp.home_area()).contains(p),
                temp: &|w, p| camp.temp_at(w, p),
                special: &|p, id| sculpture_fuel(camp, p, id, &material_data),
                scale: &|p| safety_factor(camp, Safety::Flammability(p)),
            };
            f(&mut book, w, &area, &mut ctx, &mut events)
        };
        self.fires = book;
        self.rt.blaze.spare = Some(ctx.writes);
        self.fire_events(w, events);
        out
    }

    /// Every ignition source calls this: the flammable block at or beside `pos` catches, if rules, foam,
    /// caps and the managed ground allow.
    pub fn ignite_at(&mut self, w: &mut dyn World, pos: Pos, size: f32, cause: Cause) -> bool {
        let writes = self.rt.blaze.spare.unwrap_or(WRITES_PER_TICK);
        self.with_fire_area(w, writes, |book, w, area, ctx, events| book.ignite(w, area, ctx, pos, size, cause, events))
    }

    // FIRE-F2 (begin)
    /// Adopts the vanilla fire block at `at`: when no record owns it, the most flammable block beside it gets
    /// one, with this block as its picture. A fire on an infiniburn block (netherrack) stays vanilla's.
    pub fn adopt_fire(&mut self, w: &mut dyn World, at: Pos, cause: Cause) -> bool {
        if !w.block_id(at).is_some_and(|id| materials::is_fire(&id)) || self.fires.clears.contains(&at) {
            return false;
        }
        let beside = |f: &Fire| materials::FACES.iter().any(|&d| offset(at, d) == f.at);
        if self.fires.fires.iter().any(|f| f.visual == Some(at) || beside(f)) || is_intentional_fire(w, at) {
            return false;
        }
        // Nothing in foam gets a record, so its flame goes here.
        if self.fires.foamed(at, w.time()) {
            self.fires.clears.push(at);
            return false;
        }
        self.ignite_at(w, at, MIN_SIZE, cause)
    }
    // FIRE-F2 (end)

    /// The flammability of the block at `pos` here; 0 when it can't catch.
    pub fn flam_at(&self, w: &dyn World, pos: Pos) -> f32 {
        let data = w.material_data();
        let special = |p: Pos, id: &str| sculpture_fuel(self, p, id, &data);
        materials::at(w, pos, &special).map_or(0.0, |m| m.flam * safety_factor(self, Safety::Flammability(pos)))
    }

    /// The camp tick's fire step.
    pub(crate) fn fire_tick(&mut self, w: &mut dyn World, now: u64) {
        if now % RAIN_LOOK == 0 {
            let sky = w.weather(self.center);
            if sky.raining && sky.precipitation {
                self.fires.rained = Some(now);
            }
        }
        let mut allowance = self.rt.blaze.allowance.take().unwrap_or(WRITES_PER_TICK);
        // FIRE-F5: ash that found no free write last tick.
        if !self.rt.blaze.litter.is_empty() {
            self.rt.blaze.spare = Some(allowance);
            self.fire_litter(w);
            allowance = self.rt.blaze.spare.unwrap_or(0);
        }
        // FIRE-F2: vanilla fires the camp scan saw that no record owns (FIRE.md section 1).
        if now % ADOPT_LOOK == 0 && !self.rt.fires.is_empty() {
            self.rt.blaze.spare = Some(allowance);
            for at in self.rt.fires.clone() {
                self.adopt_fire(w, at, Cause::Adopted);
            }
            allowance = self.rt.blaze.spare.unwrap_or(0);
        }
        self.burning_colonist_tick(w, now);
        if self.fires.fires.is_empty() && self.fires.clears.is_empty() && self.fires.incidents.is_empty() && self.fires.burns.is_empty() {
            self.rt.blaze.spare = Some(allowance);
            return;
        }
        self.with_fire_area(w, allowance, |book, w, area, ctx, events| book.step(w, area, ctx, events));
        // Only now: what the burnt blocks took is counted while their incident is still open.
        let burning = self.colonists.iter().any(|c| c.burning.is_some());
        let mut events = Vec::new();
        self.fires.close_incidents(burning, &mut events);
        self.fire_events(w, events);
    }

    /// BURN1: actively burning colonists take periodic `OnFire` burns (and extinguish in water).
    fn burning_colonist_tick(&mut self, w: &mut dyn World, now: u64) {
        let burn_settings = super::burns::Settings::of(&self.rt.rules);
        let mut events = Vec::new();
        for i in 0..self.colonists.len() {
            let Some(mut attached) = self.colonists[i].burning else { continue };
            let id = self.colonists[i].id;
            if w.colonist_pos(id).map(super::camp::block_of).is_some_and(|p| w.is_water(p)) {
                self.colonists[i].burning = None;
                continue;
            }
            if attached.next > now {
                continue;
            }
            attached.next = now + PASS_TICKS;
            self.colonists[i].burning = Some(attached);
            if !burn_settings.fire_burns {
                continue;
            }
            let armour = super::body_armour::dressed(w.armour(id), self.colonists[i].apparel.worn());
            let raw = 0.5 + attached.size;
            let outcome = {
                let c = &mut self.colonists[i];
                super::burns::apply_colonist_burn(&mut c.body, &mut c.body_rng, super::burns::BurnSource::OnFire, raw, armour.as_ref(), 1.0, burn_settings, false)
            };
            if outcome.burn_points > 0.0 {
                *self.fires.burns.entry(id.0).or_default() += outcome.burn_points;
                events.push(FireEvent::ColonistBurnt { who: id, points: outcome.burn_points });
            }
            self.wear_burned(w, id, &outcome.wear);
            self.sync_body(i, w, now);
        }
        if !events.is_empty() {
            self.fire_events(w, events);
        }
    }

    /// A blow or a splash on a fire or on a burning colonist; true when that put it out.
    pub fn beat(&mut self, w: &mut dyn World, target: BeatTarget, amount: f32) -> bool {
        match target {
            BeatTarget::Fire(at) => {
                let mut events = Vec::new();
                let out = self.fires.beat(at, amount, &mut events);
                self.fire_events(w, events);
                out
            }
            // FIRE-F3: the colonist half.
            BeatTarget::Colonist(id) => {
                let Some(i) = self.index(id) else { return false };
                let Some(fire) = &mut self.colonists[i].burning else { return false };
                fire.size -= amount;
                let out = fire.size < MIN_SIZE;
                if out {
                    self.colonists[i].burning = None;
                }
                out
            }
        }
    }

    /// What the camp does about its fire events; each slice adds its own arm.
    pub(crate) fn fire_events(&mut self, w: &mut dyn World, events: Vec<FireEvent>) {
        for event in events {
            match &event {
                // FIRE-F5: containers, ash, charcoal, bed claims and the repair count.
                FireEvent::BurntOut { pos, block, incident, .. } => {
                    let loss = self.burn_out(w, *pos, block);
                    self.fires.tally(*incident, loss);
                }
                // Nobody else wants the passes: they are not kept for the adapter.
                FireEvent::Scorched(pos) => {
                    let items = self.scorch_contents(w, *pos);
                    if let Some(incident) = self.fires.at(*pos).map(|f| f.incident) {
                        self.fires.tally(incident, Loss { items, owned: items > 0 });
                    }
                    continue;
                }
                FireEvent::IncidentEnded(incident) if incident.reported() => self.fire_report(incident, w.time()),
                // FIRE-F3: `ColonistCaught`, `ColonistBurnt` (thoughts).
                // FIRE-F4: `IncidentStarted` (the alarm).
                _ => {}
            }
            if self.rt.blaze.events.len() >= EVENTS_KEPT {
                self.rt.blaze.events.remove(0);
            }
            self.rt.blaze.events.push(event);
        }
    }
}

#[cfg(test)]
#[path = "tests/fire_tests.rs"]
mod tests;
