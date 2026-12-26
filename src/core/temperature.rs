//! TS1-temperature: outdoor temperature, per-room temperature, heaters and coolers (pure, no World).
//!
//! Numbers marked [wiki] come from the colony-sim wiki's Temperature page (2026-12-06); the rest are the
//! research proposal / speccer choices (lead decision D4) and tunable here.

use super::rooms::{Room, RoomBook};
use super::{ColonistId, Pos};
use std::collections::HashSet;

/// Equalisation strength per pass (speccer choice, not on the wiki).
pub const COND: f32 = 0.027;
/// Ticks between thermal passes of one room [wiki: every 120 ticks].
pub const PASS_TICKS: u64 = 120;
/// Largest change from losses in one pass.
pub const DT_MAX: f32 = 5.0;
/// Rooms stepped per [`RoomBook::update_thermal`] call.
pub const PASS_BUDGET: usize = 4;
/// Campfire / furnaces stop adding heat above this [wiki: campfire max 30 C].
pub const FIRE_MAX_C: f32 = 30.0;
/// The fireplace thermostat [wiki: heater default 21 C].
pub const FIREPLACE_TARGET_C: f32 = 21.0;
pub const HIVE_TARGET_C: f32 = super::infest::hive::HEAT_TARGET_C;
/// Body heat stops warming a room at this temperature [wiki: up to 40 C].
pub const BODY_MAX_C: f32 = 40.0;
/// Heat per colonist per pass: 1.25 heat/s x 6 s [wiki body heat 1.25].
pub const BODY_HEAT: f32 = 1.25 * 6.0;
/// A thick roof / the ground exchange with this temperature [wiki: thick roof 15 C].
pub const GROUND_C: f32 = 15.0;
/// Roof blocks stacked above a room for the roof to count as thick.
pub const THICK_ROOF: u32 = 4;

/// Debug (`/foundry debug temp`): the temperature a colonist, or everyone within [`OVERRIDE_RADIUS`] of a
/// position, reads instead of the real one, until `until` (game time; None: until cleared).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TempOverride {
    pub who: TempWho,
    pub c: f32,
    pub until: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TempWho {
    Colonist(ColonistId),
    Area(Pos),
}

/// Blocks around a position an area override reaches.
pub const OVERRIDE_RADIUS: i32 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dim {
    Overworld,
    Nether,
    End,
}

/// What the climate reader returns for a position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Climate {
    pub biome_t: f32,
    pub frozen: bool,
    pub raining: bool,
    pub day_time: u64,
    pub dim: Dim,
    pub y: i32,
    /// The season's share of the temperature.
    pub season_c: f32,
}

/// Outdoor base temperature by Minecraft biome temperature (piecewise linear, clamped).
pub fn base_c(t: f32) -> f32 {
    const PTS: [(f32, f32); 4] = [(-0.5, -25.0), (0.0, -10.0), (0.8, 17.0), (2.0, 40.0)];
    if t <= PTS[0].0 {
        return PTS[0].1;
    }
    for w in PTS.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if t <= x1 {
            return y0 + (t - x0) / (x1 - x0) * (y1 - y0);
        }
    }
    PTS[3].1
}

/// How far the warmest and the coolest hour are from the day's mean.
pub const DAY_SWING_C: f32 = 6.0;

/// The day swing: +6 at tick 8000, -6 at 20000.
pub fn swing(day_time: u64) -> f32 {
    let t = (day_time % 24000) as f32 - 2000.0;
    DAY_SWING_C * (std::f32::consts::TAU * t / 24000.0).sin()
}

pub fn outdoor_c(c: &Climate) -> f32 {
    match c.dim {
        Dim::Nether => return 45.0,
        Dim::End => return -20.0,
        Dim::Overworld => {}
    }
    base_c(c.biome_t) + c.season_c + swing(c.day_time) + if c.frozen { -8.0 } else { 0.0 } + if c.raining { -4.0 } else { 0.0 } - 0.065 * (c.y - 80).max(0) as f32
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Outdoor,
    /// Exchanges only while the room is warmer than 15 C (thick roof).
    Cool15,
    /// The ground: exchanges both ways with 15 C.
    Ground15,
    /// The temperature of the room holding this cell (outdoor where none does).
    Room(Pos),
    /// A door at this cell to the outdoors: weight `w` while closed, [`OPEN_DOOR_W`] while open
    /// (`on(pos, Source::Door)` is "open").
    Door(Pos),
}

/// An open door conducts like this [wiki: open door 290, closed 27].
pub const OPEN_DOOR_W: f32 = 290.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sink {
    pub w: f32,
    pub target: Target,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Campfire,
    Furnace,
    Fireplace,
    Hive,
    Ice,
    PackedIce,
    BlueIce,
    /// Not a heater: `on(pos, Source::Door)` asks whether the door at `pos` is open.
    Door,
}

impl Source {
    /// Cell-degrees per pass: positive heats, negative cools.
    pub fn heat(self) -> f32 {
        match self {
            Source::Campfire => 60.0,
            Source::Furnace => 24.0,
            Source::Fireplace => 126.0,
            Source::Hive => 126.0,
            Source::Ice => -5.0,
            Source::PackedIce => -10.0,
            Source::BlueIce => -20.0,
            Source::Door => 0.0,
        }
    }

    /// The coldest a cooler makes a room.
    pub fn floor_c(self) -> f32 {
        match self {
            Source::Ice => -5.0,
            Source::PackedIce => -2.0,
            Source::BlueIce => -8.0,
            _ => f32::MIN,
        }
    }

    pub fn is_cooler(self) -> bool {
        self.heat() < 0.0
    }

    pub fn of_block(id: &str) -> Option<Source> {
        if id == super::infest::HIVE_BLOCK {
            return Some(Source::Hive);
        }
        match id.rsplit(':').next().unwrap_or(id) {
            "campfire" | "soul_campfire" => Some(Source::Campfire),
            "furnace" | "smoker" | "blast_furnace" => Some(Source::Furnace),
            "fireplace" => Some(Source::Fireplace),
            "ice" => Some(Source::Ice),
            "packed_ice" => Some(Source::PackedIce),
            "blue_ice" => Some(Source::BlueIce),
            _ => None,
        }
    }
}

/// How a room exchanges heat; built by the scan.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thermal {
    pub sinks: Vec<Sink>,
    pub volume: u32,
    pub sources: Vec<(Pos, Source)>,
    /// Tick of the room's last pass.
    pub last: u64,
}

/// One thermal pass: the room's new temperature.
pub fn step(t: f32, th: &Thermal, outdoor: f32, others: &dyn Fn(Pos) -> Option<f32>, on: &dyn Fn(Pos, Source) -> bool, people: u32) -> f32 {
    let vol = th.volume.max(1) as f32;
    let mut sum = 0.0;
    for s in &th.sinks {
        let mut w = s.w;
        let target = match s.target {
            Target::Outdoor => outdoor,
            Target::Door(p) => {
                if on(p, Source::Door) {
                    w = OPEN_DOOR_W;
                }
                outdoor
            }
            Target::Cool15 => {
                if t <= GROUND_C {
                    continue;
                }
                GROUND_C
            }
            Target::Ground15 => GROUND_C,
            Target::Room(p) => others(p).unwrap_or(outdoor),
        };
        sum += w * (target - t);
    }
    let loss = (COND * sum / vol).clamp(-DT_MAX, DT_MAX);
    let mut gain = 0.0;
    for &(pos, src) in &th.sources {
        if !on(pos, src) {
            continue;
        }
        let h = src.heat();
        gain += match src {
            Source::Campfire | Source::Furnace if t >= FIRE_MAX_C => 0.0,
            Source::Fireplace if t >= FIREPLACE_TARGET_C => 0.0,
            Source::Hive if t >= HIVE_TARGET_C => 0.0,
            Source::Campfire | Source::Furnace | Source::Fireplace | Source::Hive => h / vol,
            _ if t > src.floor_c() => -(-h / vol).min(t - src.floor_c()),
            _ => 0.0,
        };
    }
    if t < BODY_MAX_C {
        gain += people as f32 * BODY_HEAT / vol;
    }
    t + loss + gain
}

/// What one probed block is to the thermal scan.
#[derive(Clone, Debug)]
pub struct Probe {
    /// A solid wall/roof block.
    pub solid: bool,
    pub id: Option<String>,
}

/// Wall material multiplier (research proposal).
pub fn material(id: &str) -> f32 {
    let s = id.rsplit(':').next().unwrap_or(id);
    const STONE: [&str; 9] = ["stone", "brick", "deepslate", "concrete", "cobble", "andesite", "diorite", "granite", "sandstone"];
    if s.contains("wool") {
        0.5
    } else if s.contains("glass") {
        1.5
    } else if s.contains("planks") || s.contains("log") || s.contains("wood") {
        0.9
    } else if STONE.iter().any(|k| s.contains(k)) || s.contains("iron") || s.contains("copper") {
        0.6
    } else {
        1.0
    }
}

fn natural(id: &str) -> bool {
    let s = id.rsplit(':').next().unwrap_or(id);
    matches!(s, "dirt" | "grass_block" | "stone" | "deepslate" | "sand" | "gravel" | "clay" | "podzol" | "coarse_dirt" | "andesite" | "diorite" | "granite" | "sandstone" | "snow_block" | "mud" | "tuff")
}

const DIRS: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];

/// Builds a room's [`Thermal`] from its cells and doors with block probes (the scan cache: at most
/// 3 extra queries per roof column and 1 per wall face). `Err` when a probe was unloaded.
pub fn collect(cells: &HashSet<Pos>, doors: &[Pos], probe: &mut dyn FnMut(Pos) -> Result<Probe, ()>) -> Result<Thermal, ()> {
    let mut sorted: Vec<Pos> = cells.iter().copied().collect();
    sorted.sort_unstable();
    let mut th = Thermal { volume: cells.len() as u32, ..Default::default() };
    // Roof: the first non-open cell above each column's top cell.
    let (mut thick_cols, mut cols) = (0u32, 0u32);
    let mut roof = Vec::new();
    for &p in &sorted {
        if let Ok(pr) = probe(p) {
            if let Some(src) = pr.id.as_deref().and_then(Source::of_block) {
                th.sources.push((p, src));
            }
        }
        if cells.contains(&[p[0], p[1] + 1, p[2]]) {
            continue;
        }
        let mut n = 0;
        for k in 1..=THICK_ROOF as i32 {
            if probe([p[0], p[1] + k, p[2]])?.solid {
                n += 1;
            } else {
                break;
            }
        }
        cols += 1;
        let thick = n >= THICK_ROOF;
        if thick {
            thick_cols += 1;
        }
        roof.push(if thick { Target::Cool15 } else { Target::Outdoor });
    }
    th.sinks.extend(roof.into_iter().map(|target| Sink { w: 1.0, target }));
    let thick_roof = cols > 0 && thick_cols * 2 > cols;
    for &p in &sorted {
        for d in DIRS {
            let q = [p[0] + d[0], p[1], p[2] + d[1]];
            if cells.contains(&q) {
                continue;
            }
            let wall = probe(q)?;
            if !wall.solid {
                continue;
            }
            let wid = wall.id.as_deref().unwrap_or("");
            // A fireplace or ice is a block, so a wall to the scan, and still the room's heat or cold. Ice only
            // when it stands inside (two sides open to the room): in the wall it is building material.
            if let Some(src) = Source::of_block(wid) {
                let inside = !src.is_cooler() || DIRS.iter().filter(|e| cells.contains(&[q[0] + e[0], q[1], q[2] + e[1]])).count() >= 2;
                if inside && !th.sources.iter().any(|(at, _)| *at == q) {
                    th.sources.push((q, src));
                }
            }
            let beyond = [p[0] + 2 * d[0], p[1], p[2] + 2 * d[1]];
            let b = probe(beyond)?;
            let double = b.solid;
            let sink = if double && thick_roof && natural(wid) && b.id.as_deref().is_some_and(natural) {
                Sink { w: 1.7, target: Target::Ground15 }
            } else {
                Sink { w: if double { 1.7 } else { 3.4 } * material(wid), target: Target::Room(beyond) }
            };
            th.sinks.push(sink);
        }
    }
    th.sinks.extend(doors.iter().map(|d| Sink { w: 27.0, target: Target::Door(*d) }));
    Ok(th)
}

impl RoomBook {
    /// Runs the due thermal passes (at most `budget` rooms, oldest first). `outdoor(room)` is the
    /// outdoor temperature at its centre, `people(room)` its colonists, `on` whether a source burns.
    /// A room without a temperature starts at the outdoor one. Returns the rooms stepped.
    pub fn update_thermal(&mut self, now: u64, budget: usize, outdoor: &dyn Fn(&Room) -> Option<f32>, people: &dyn Fn(&Room) -> u32, on: &dyn Fn(Pos, Source) -> bool) -> usize {
        let mut due: Vec<usize> = (0..self.rooms.len()).filter(|&i| now >= self.rooms[i].thermal.last + PASS_TICKS || now < self.rooms[i].thermal.last).collect();
        due.sort_by_key(|&i| (self.rooms[i].thermal.last, i));
        due.truncate(budget);
        let mut out = Vec::new();
        for &i in &due {
            let r = &self.rooms[i];
            let Some(o) = outdoor(r) else { continue };
            let t = match r.t_c {
                None => o,
                Some(t) => step(t, &r.thermal, o, &|p| self.room_at(p).and_then(|x| x.t_c), on, people(r)),
            };
            out.push((i, t));
        }
        let n = out.len();
        for (i, t) in out {
            self.rooms[i].t_c = Some(t);
            self.rooms[i].thermal.last = now;
        }
        n
    }
}

impl super::camp::Camp {
    /// The temperature at `pos`: its room's, else the outdoor one (`None` where the world has no climate).
    /// Debug: the temperature a test forced for colonist `id` standing at `pos` (the colonist's own override wins
    /// over an area's); expired overrides are skipped (and dropped at the next set).
    pub fn forced_area_temp(&self, pos: Pos, now: u64) -> Option<f32> {
        let near = |a: Pos| (a[0] - pos[0]).abs() <= OVERRIDE_RADIUS && (a[1] - pos[1]).abs() <= OVERRIDE_RADIUS && (a[2] - pos[2]).abs() <= OVERRIDE_RADIUS;
        self.rt.temp_override.iter().filter(|o| o.until.is_none_or(|t| now < t)).find(|o| matches!(o.who, TempWho::Area(a) if near(a))).map(|o| o.c)
    }

    pub fn forced_temp(&self, id: ColonistId, pos: Pos, now: u64) -> Option<f32> {
        self.rt
            .temp_override
            .iter()
            .filter(|o| o.until.is_none_or(|t| now < t))
            .find(|o| o.who == TempWho::Colonist(id))
            .map(|o| o.c)
            .or_else(|| self.forced_area_temp(pos, now))
    }

    /// Debug: forces the temperature (see [`TempOverride`]) for `seconds` of game time (None: until cleared).
    pub fn set_temp_override(&mut self, who: TempWho, c: f32, seconds: Option<u32>, now: u64) {
        self.rt.temp_override.retain(|o| o.who != who && o.until.is_none_or(|t| now < t));
        self.rt.temp_override.push(TempOverride { who, c, until: seconds.map(|s| now + u64::from(s) * 20) });
    }

    /// Debug: drops every forced temperature.
    pub fn clear_temp_override(&mut self) {
        self.rt.temp_override.clear();
    }

    pub fn temp_at(&self, w: &dyn super::World, pos: Pos) -> Option<f32> {
        if let Some(t) = self.forced_area_temp(pos, w.time()) {
            return Some(t);
        }
        if let Some(t) = self.rt.rooms.room_at(pos).and_then(|r| r.t_c) {
            return Some(t);
        }
        self.outdoor_at(w, pos)
    }

    /// Outdoor temperature at `pos`, active events included.
    pub fn outdoor_at(&self, w: &dyn super::World, pos: Pos) -> Option<f32> {
        let offset = self.event_temp_offset(w.time());
        w.climate_at(pos).map(|c| outdoor_c(&c) + offset)
    }

    /// The thermal pass: call from the rooms' update tick.
    pub fn update_thermal(&mut self, w: &dyn super::World) {
        let now = w.time();
        let spots: Vec<Pos> = self.colonists.iter().filter_map(|c| w.colonist_pos(c.id)).map(|v| [v[0].floor() as i32, v[1].floor() as i32, v[2].floor() as i32]).collect();
        let heating = &self.heating;
        // S1/S2: a campfire's or furnace's `lit` and a door's `open` are read from the block; where the
        // world doesn't say, campfires are assumed lit, furnaces by their last job, doors closed.
        let on = |pos: Pos, src: Source| match src {
            Source::Door => w.property(pos, "open").is_some_and(|v| v == "true"),
            Source::Campfire | Source::Furnace => match w.property(pos, "lit").as_deref() {
                Some("true") => true,
                Some("false") => false,
                _ => heating.is_on(pos, src, now),
            },
            _ => heating.is_on(pos, src, now),
        };
        let event_offset = self.event_temp_offset(now);
        self.rt.rooms.update_thermal(
            now,
            PASS_BUDGET,
            &|r| w.climate_at(r.centre()).map(|c| outdoor_c(&c) + event_offset),
            &|r| spots.iter().filter(|p| r.contains(**p)).count() as u32,
            &on,
        );
        let seen: Vec<(Pos, Source)> = self.rt.rooms.rooms.iter().flat_map(|r| r.thermal.sources.iter().copied()).filter(|(_, s)| s.is_cooler()).collect();
        for (p, s) in seen {
            self.heating.see_cooler(p, s, now);
        }
        // Placed ice that is gone (broken by a player) is forgotten: no room lists it any more, and it either
        // stood in a room's air or the block there is no ice now.
        let listed = |p: Pos| self.rt.rooms.rooms.iter().any(|r| r.thermal.sources.iter().any(|(q, _)| *q == p));
        let broken = |p: Pos| !matches!(w.block(p), super::BlockView::Unloaded) && !w.block(p).id().and_then(Source::of_block).is_some_and(Source::is_cooler);
        let gone: Vec<Pos> = self.heating.coolers.iter().map(|c| c.0).filter(|&p| !listed(p) && (self.rt.rooms.room_at(p).is_some() || broken(p))).collect();
        for p in gone {
            self.heating.forget_cooler(p);
        }
        self.heating.expire_coolers(now);
        let fires: Vec<(Pos, f32)> = self.rt.rooms.rooms.iter().filter(|r| r.thermal.last == now).filter_map(|r| r.t_c.map(|t| (r, t))).flat_map(|(r, t)| r.thermal.sources.iter().filter(|(_, s)| *s == Source::Fireplace).map(move |(p, _)| (*p, t))).collect();
        for (p, t) in fires {
            self.heating.burn(p, t, PASS_TICKS);
        }
    }
}

#[cfg(test)]
#[path = "tests/temperature_tests.rs"]
mod tests;
